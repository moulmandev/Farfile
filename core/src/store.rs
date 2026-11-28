//! Where the synchronised document lives: a place of the user's own.

use std::sync::Arc;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::crypto::SyncKey;
use crate::doc::{Doc, DocError};
use crate::s3::Bucket;

/// The name of the document in its folder.
pub const DOC_NAME: &str = "farfile-sync.bin";

/// Where the document is, and how to get there. It travels inside the
/// pairing code, credentials included.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum StoreSpec {
    S3 {
        #[serde(default)]
        endpoint: String,
        #[serde(default)]
        region: String,
        bucket: String,
        /// The folder inside the bucket, e.g. `farfile`; empty for its root.
        #[serde(default)]
        prefix: String,
        access_key: String,
        secret_key: String,
        #[serde(default)]
        path_style: bool,
    },
    /// Not read by this crate yet: the desktop and the phone reach it with
    /// their own SFTP code.
    Sftp {
        host: String,
        #[serde(default)]
        port: u16,
        user: String,
        #[serde(default)]
        password: String,
        /// The private key itself (OpenSSH format), not a path.
        #[serde(default)]
        private_key: String,
        /// The server's key, as the desktop trusted it (`SHA256:…`).
        #[serde(default)]
        host_key: String,
        /// The folder holding the document.
        path: String,
    },
}

impl StoreSpec {
    /// Where it is, for the settings: no credentials.
    pub fn describe(&self) -> String {
        match self {
            Self::S3 {
                endpoint,
                bucket,
                prefix,
                ..
            } => {
                let host = crate::s3::normalize_endpoint(endpoint)
                    .map(|url| url.split("://").last().unwrap_or_default().to_owned())
                    .unwrap_or_else(|| "AWS".to_owned());
                format!("s3://{bucket}/{} ({host})", prefix.trim_matches('/'))
            }
            Self::Sftp {
                host, user, path, ..
            } => format!("sftp://{user}@{host}{path}"),
        }
    }

    /// The path of `name` in the store's folder.
    pub fn object(&self, name: &str) -> String {
        let folder = match self {
            Self::S3 { prefix, .. } => prefix,
            Self::Sftp { path, .. } => path,
        }
        .trim_matches('/');
        if folder.is_empty() {
            name.to_owned()
        } else {
            format!("{folder}/{name}")
        }
    }
}

/// Why the document in the store cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Written by a newer Farfile: update this one.
    TooNew(u32),
    /// Sealed with another key: another set-up uses the same place, or this
    /// device was paired with an older one.
    OtherKey,
    /// Damaged, or not a document of Farfile.
    Unreadable,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooNew(format) => {
                write!(
                    f,
                    "the synchronised settings were written by a newer Farfile (format {format}): update this app"
                )
            }
            Self::OtherKey => {
                f.write_str("the synchronised settings there were sealed with another key")
            }
            Self::Unreadable => f.write_str("the synchronised settings there cannot be read"),
        }
    }
}

impl std::error::Error for Problem {}

/// An open store.
pub struct Store {
    spec: StoreSpec,
    bucket: Option<Bucket>,
}

impl Store {
    pub fn open(
        spec: StoreSpec,
        provider: Arc<rustls::crypto::CryptoProvider>,
        user_agent: &str,
    ) -> Result<Self> {
        let bucket = match &spec {
            StoreSpec::S3 {
                endpoint,
                region,
                bucket,
                access_key,
                secret_key,
                path_style,
                ..
            } => Some(Bucket::new(
                crate::http::agent(provider, user_agent),
                endpoint,
                region,
                bucket,
                access_key,
                secret_key,
                *path_style,
            )),
            StoreSpec::Sftp { .. } => None,
        };
        Ok(Self { spec, bucket })
    }

    pub fn spec(&self) -> &StoreSpec {
        &self.spec
    }

    pub fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match &self.bucket {
            Some(bucket) => bucket.get(&self.spec.object(name)),
            None => bail!("this app cannot reach an SFTP store yet"),
        }
    }

    pub fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        match &self.bucket {
            Some(bucket) => bucket.put(&self.spec.object(name), bytes),
            None => bail!("this app cannot reach an SFTP store yet"),
        }
    }

    /// The document, None when the store holds none yet. A document that
    /// cannot be used fails with a [`Problem`], for the apps to word.
    pub fn read_doc(&self, key: &SyncKey) -> Result<Option<Doc>> {
        let Some(sealed) = self.get(DOC_NAME)? else {
            return Ok(None);
        };
        match Doc::open(key, &sealed) {
            Ok(doc) => Ok(Some(doc)),
            Err(DocError::TooNew(format)) => Err(Problem::TooNew(format).into()),
            Err(DocError::Crypto(crate::crypto::Error::OtherKey)) => Err(Problem::OtherKey.into()),
            Err(_) => Err(Problem::Unreadable.into()),
        }
    }

    pub fn write_doc(&self, key: &SyncKey, doc: &Doc) -> Result<()> {
        let sealed = doc.seal(key)?;
        self.put(DOC_NAME, &sealed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_go_in_the_folder() {
        let spec = StoreSpec::S3 {
            endpoint: "s3.eu-west-2.wasabisys.com".to_owned(),
            region: String::new(),
            bucket: "mine".to_owned(),
            prefix: "/apps/farfile/".to_owned(),
            access_key: "AK".to_owned(),
            secret_key: "SK".to_owned(),
            path_style: true,
        };
        assert_eq!(spec.object(DOC_NAME), "apps/farfile/farfile-sync.bin");
        assert_eq!(
            spec.describe(),
            "s3://mine/apps/farfile (s3.eu-west-2.wasabisys.com)"
        );
        assert!(!spec.describe().contains("SK"));
        let json = serde_json::to_string(&spec).unwrap();
        assert!(json.starts_with(r#"{"kind":"s3""#));
        assert_eq!(serde_json::from_str::<StoreSpec>(&json).unwrap(), spec);
    }

    /// Two devices through a real bucket, then an alert through a real ntfy:
    /// `S3V_TEST_S3=endpoint,access,secret,bucket` and
    /// `S3V_TEST_NTFY=http://127.0.0.1:port` (throwaway containers: RustFS
    /// and binwiederhier/ntfy).
    #[test]
    #[ignore]
    fn a_live_store_and_ntfy_carry_everything() {
        use serde_json::json;

        use crate::doc::{self, Device, Items, State};
        use crate::push::{self, Alert};

        let s3 = std::env::var("S3V_TEST_S3").expect("S3V_TEST_S3=endpoint,access,secret,bucket");
        let parts: Vec<&str> = s3.split(',').collect();
        let spec = StoreSpec::S3 {
            endpoint: parts[0].to_owned(),
            region: String::new(),
            bucket: parts[3].to_owned(),
            prefix: format!("farfile-test-{}", doc::new_device_id()),
            access_key: parts[1].to_owned(),
            secret_key: parts[2].to_owned(),
            path_style: true,
        };
        let provider = || std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let store = Store::open(spec.clone(), provider(), "test").unwrap();
        let key = SyncKey::generate().unwrap();
        assert_eq!(store.read_doc(&key).unwrap(), None);

        // The computer writes its connection and its password.
        let pc = Device {
            name: "PC".to_owned(),
            platform: "windows".to_owned(),
            seen: 0,
        };
        let mut pc_items = Items::new();
        pc_items.insert(
            "profile/p1".to_owned(),
            json!({"name": "Lords", "endpoint": "lords.example.com"}),
        );
        pc_items.insert("secret/p1".to_owned(), json!("hunter2"));
        let round = doc::reconcile(&State::new("pc".to_owned()), &pc_items, None, &pc, 1_000);
        assert!(round.upload);
        store.write_doc(&key, &round.doc).unwrap();
        let pc_state = round.state;

        // The phone gets them, then deletes the connection.
        let phone = Device {
            name: "Phone".to_owned(),
            platform: "android".to_owned(),
            seen: 0,
        };
        let remote = store.read_doc(&key).unwrap().unwrap();
        let round = doc::reconcile(
            &State::new("phone".to_owned()),
            &Items::new(),
            Some(&remote),
            &phone,
            2_000,
        );
        assert_eq!(round.apply.len(), 2);
        store.write_doc(&key, &round.doc).unwrap();
        let mut phone_state = round.state;
        phone_state.observe(&Items::new(), 3_000);
        let mut phone_items: Items = round
            .apply
            .into_iter()
            .filter_map(|(k, v)| Some((k, v?)))
            .collect();
        phone_items.remove("profile/p1");
        let remote = store.read_doc(&key).unwrap().unwrap();
        let round = doc::reconcile(&phone_state, &phone_items, Some(&remote), &phone, 3_000);
        store.write_doc(&key, &round.doc).unwrap();

        // The computer sees the deletion; the file never holds clear text.
        let remote = store.read_doc(&key).unwrap().unwrap();
        let round = doc::reconcile(&pc_state, &pc_items, Some(&remote), &pc, 4_000);
        assert_eq!(round.apply, vec![("profile/p1".to_owned(), None)]);
        let sealed = store.get(DOC_NAME).unwrap().unwrap();
        assert!(!String::from_utf8_lossy(&sealed).contains("hunter2"));
        assert_eq!(round.doc.devices.len(), 2);

        // An alert goes through ntfy and reads back, sealed.
        let ntfy = std::env::var("S3V_TEST_NTFY").expect("S3V_TEST_NTFY=http://127.0.0.1:port");
        let agent = crate::http::agent(provider(), "test");
        let alert = Alert {
            id: Alert::new_id(),
            server: "Lords".to_owned(),
            level: "critical".to_owned(),
            ..Alert::default()
        };
        push::publish(&agent, &ntfy, &key, &alert).unwrap();
        let url = format!("{}/json?poll=1", push::topic_url(&ntfy, &push::topic(&key)));
        let text = agent
            .get(&url)
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        let messages: Vec<_> = text.lines().filter_map(push::parse_ntfy_line).collect();
        assert_eq!(messages.len(), 1);
        assert!(!messages[0].message.contains("Lords"));
        assert_eq!(push::open(&key, &messages[0].message), Some(alert));
    }
}
