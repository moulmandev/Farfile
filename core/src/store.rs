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
    /// Reached with [`crate::ssh`] (feature `ssh`).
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
                host,
                port,
                user,
                path,
                ..
            } => {
                let host = match port {
                    0 | 22 => host.clone(),
                    port => format!("{host}:{port}"),
                };
                // A relative folder starts in the account's home.
                match path.trim().strip_prefix('/') {
                    Some(absolute) => format!("sftp://{user}@{host}/{absolute}"),
                    None => format!("sftp://{user}@{host}/~/{}", path.trim()),
                }
            }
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
    /// The SFTP connection, opened on first use and kept for the round.
    #[cfg(feature = "ssh")]
    session: std::sync::Mutex<Option<crate::ssh::Session>>,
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
        Ok(Self {
            spec,
            bucket,
            #[cfg(feature = "ssh")]
            session: std::sync::Mutex::new(None),
        })
    }

    /// The fingerprint of the SFTP server's key, once connected: what a
    /// pairing without one learns at its first round.
    pub fn sftp_host_key(&self) -> Option<String> {
        #[cfg(feature = "ssh")]
        {
            let session = self
                .session
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            session
                .as_ref()
                .map(|session| session.host_key().to_owned())
        }
        #[cfg(not(feature = "ssh"))]
        None
    }

    /// Runs `work` on the SFTP connection, opening it the first time.
    #[cfg(feature = "ssh")]
    fn with_sftp<R>(&self, work: impl FnOnce(&crate::ssh::Session) -> Result<R>) -> Result<R> {
        let StoreSpec::Sftp {
            host,
            port,
            user,
            password,
            private_key,
            host_key,
            ..
        } = &self.spec
        else {
            bail!("not an SFTP store");
        };
        let mut session = self
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if session.is_none() {
            let target = crate::ssh::Target {
                host: host.clone(),
                port: *port,
                user: user.clone(),
                password: if private_key.trim().is_empty() {
                    password.clone()
                } else {
                    String::new()
                },
                private_key: private_key.clone(),
                // With a key, the password field holds its passphrase.
                passphrase: if private_key.trim().is_empty() {
                    String::new()
                } else {
                    password.clone()
                },
                host_key: if host_key.trim().is_empty() {
                    crate::ssh::HostKey::Learn
                } else {
                    crate::ssh::HostKey::Expect(host_key.clone())
                },
            };
            *session = Some(crate::ssh::connect(
                &target,
                std::time::Duration::from_secs(20),
            )?);
        }
        work(session.as_ref().expect("opened above"))
    }

    pub fn spec(&self) -> &StoreSpec {
        &self.spec
    }

    pub fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match &self.bucket {
            Some(bucket) => bucket.get(&self.spec.object(name)),
            #[cfg(feature = "ssh")]
            None => self.with_sftp(|session| session.read_file(&self.sftp_path(name))),
            #[cfg(not(feature = "ssh"))]
            None => bail!("this build cannot reach an SFTP store"),
        }
    }

    pub fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        match &self.bucket {
            Some(bucket) => bucket.put(&self.spec.object(name), bytes),
            #[cfg(feature = "ssh")]
            None => self.with_sftp(|session| session.write_file(&self.sftp_path(name), bytes)),
            #[cfg(not(feature = "ssh"))]
            None => bail!("this build cannot reach an SFTP store"),
        }
    }

    /// The path of `name` on an SFTP server: in the folder of the spec,
    /// absolute or from the account's home.
    #[cfg(feature = "ssh")]
    fn sftp_path(&self, name: &str) -> String {
        match &self.spec {
            StoreSpec::Sftp { path, .. } if path.starts_with('/') => {
                format!("/{}", self.spec.object(name))
            }
            _ => self.spec.object(name),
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

    #[test]
    fn an_sftp_store_says_where_it_is_without_its_secrets() {
        let mut spec = StoreSpec::Sftp {
            host: "lords.example.com".to_owned(),
            port: 2222,
            user: "theo".to_owned(),
            password: "hunter2".to_owned(),
            private_key: String::new(),
            host_key: String::new(),
            path: "farfile".to_owned(),
        };
        assert_eq!(
            spec.describe(),
            "sftp://theo@lords.example.com:2222/~/farfile"
        );
        if let StoreSpec::Sftp { port, path, .. } = &mut spec {
            *port = 22;
            *path = "/srv/farfile".to_owned();
        }
        assert_eq!(spec.describe(), "sftp://theo@lords.example.com/srv/farfile");
        assert_eq!(spec.object(DOC_NAME), "srv/farfile/farfile-sync.bin");
    }

    /// The document in a folder of an SFTP server:
    /// `S3V_TEST_SFTP=user:password@host:port`.
    #[cfg(feature = "ssh")]
    #[test]
    #[ignore]
    fn a_live_sftp_store_keeps_the_document() {
        let spec = std::env::var("S3V_TEST_SFTP").expect("S3V_TEST_SFTP=user:password@host:port");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let store = Store::open(
            StoreSpec::Sftp {
                host: host.to_owned(),
                port: port.parse().unwrap(),
                user: user.to_owned(),
                password: password.to_owned(),
                private_key: String::new(),
                host_key: String::new(),
                path: format!("farfile-store-{}", crate::doc::new_device_id()),
            },
            std::sync::Arc::new(rustls::crypto::ring::default_provider()),
            "test",
        )
        .unwrap();
        let key = SyncKey::generate().unwrap();
        assert_eq!(store.read_doc(&key).unwrap(), None);
        let mut doc = crate::doc::Doc::new();
        doc.items.insert(
            "profile/p1".to_owned(),
            crate::doc::Entry {
                at: 1,
                by: "pc".to_owned(),
                value: Some(serde_json::json!({"name": "Lords"})),
            },
        );
        store.write_doc(&key, &doc).unwrap();
        assert_eq!(store.read_doc(&key).unwrap(), Some(doc));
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
