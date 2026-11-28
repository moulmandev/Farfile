//! Alerts coming through ntfy. The Flutter side keeps the connection to
//! the server (in the background service on Android) and hands each line
//! of the stream here, where it is decrypted.

use anyhow::Result;
use farfile_core::push::{self, Alert};

use crate::local::{open, provider, USER_AGENT};

/// Where the alerts of a pairing come from.
pub struct PushTarget {
    pub server: String,
    pub topic: String,
    /// The topic's JSON stream, kept open while listening.
    pub stream_url: String,
    /// The same, for one request: add `&since=<last ntfy id>` (or
    /// `&since=12h`) to get what came while away.
    pub poll_url: String,
}

/// None when alerts are off in the pairing.
#[flutter_rust_bridge::frb(sync)]
pub fn push_target(code: String) -> Result<Option<PushTarget>> {
    let (pairing, key) = open(&code)?;
    let Some(push) = pairing.push else {
        return Ok(None);
    };
    let topic = push::topic(&key);
    let url = push::topic_url(&push.server, &topic);
    Ok(Some(PushTarget {
        server: push.server,
        topic,
        stream_url: format!("{url}/json"),
        poll_url: format!("{url}/json?poll=1"),
    }))
}

/// An alert, as the phone shows it.
pub struct AlertView {
    pub id: String,
    /// ntfy's id of the message, to ask for what came after it.
    pub ntfy_id: String,
    /// When it happened (ms since 1970).
    pub at: i64,
    pub server_id: String,
    pub server: String,
    /// `cpu`, `memory`, `swap`, `load`, `disk:<mount point>`, `offline`,
    /// `test`.
    pub metric: String,
    /// `warning`, `critical`, `ok` or `info`.
    pub level: String,
    pub title: String,
    pub body: String,
    pub value: Option<f32>,
    pub limit: Option<f32>,
    /// Who saw it: a device's name, or `server` for a collector.
    pub from: String,
}

/// Reads one line of the stream or of a poll: None for the lines that are
/// not alerts of this pairing (keepalives, someone else's messages).
#[flutter_rust_bridge::frb(sync)]
pub fn read_stream_line(code: String, line: String) -> Option<AlertView> {
    let (_, key) = open(&code).ok()?;
    let message = push::parse_ntfy_line(&line)?;
    let alert = push::open(&key, &message.message)?;
    Some(view(alert, message.id))
}

fn view(alert: Alert, ntfy_id: String) -> AlertView {
    AlertView {
        id: alert.id,
        ntfy_id,
        at: alert.at,
        server_id: alert.server_id,
        server: alert.server,
        metric: alert.metric,
        level: alert.level,
        title: alert.title,
        body: alert.body,
        value: alert.value,
        limit: alert.limit,
        from: alert.from,
    }
}

/// Sends a test alert to every paired device, this one included: what the
/// settings' "send a test" does. `title` and `body` come in the phone's
/// language.
pub fn send_test_alert(
    code: String,
    device_name: String,
    title: String,
    body: String,
) -> Result<()> {
    let (pairing, key) = open(&code)?;
    let Some(target) = pairing.push else {
        anyhow::bail!("alerts are off in this pairing");
    };
    let agent = farfile_core::http::agent(provider(), USER_AGENT);
    let alert = Alert {
        id: Alert::new_id(),
        at: farfile_core::now_ms(),
        metric: "test".to_owned(),
        level: "info".to_owned(),
        title,
        body,
        from: device_name,
        ..Alert::default()
    };
    push::publish(&agent, &target.server, &key, &alert)
}

#[cfg(test)]
mod tests {
    use farfile_core::crypto::SyncKey;
    use farfile_core::pairing::{Pairing, PushSpec};
    use farfile_core::store::StoreSpec;

    use super::*;

    fn code(key: &SyncKey) -> String {
        Pairing::new(
            "PC".to_owned(),
            StoreSpec::S3 {
                endpoint: "http://127.0.0.1:9000".to_owned(),
                region: String::new(),
                bucket: "b".to_owned(),
                prefix: String::new(),
                access_key: "a".to_owned(),
                secret_key: "s".to_owned(),
                path_style: true,
            },
            key,
            Some(PushSpec {
                server: "https://ntfy.sh".to_owned(),
            }),
        )
        .encode()
    }

    #[test]
    fn a_stream_line_becomes_an_alert() {
        let key = SyncKey::generate().unwrap();
        let code = code(&key);
        let target = push_target(code.clone()).unwrap().unwrap();
        assert!(target.stream_url.starts_with("https://ntfy.sh/ff"));
        assert!(target.stream_url.ends_with("/json"));

        let alert = Alert {
            id: "a1".to_owned(),
            server: "LordsHelper".to_owned(),
            level: "critical".to_owned(),
            ..Alert::default()
        };
        let text = push::seal(&key, &alert).unwrap();
        let line = serde_json::json!({"id": "n1", "time": 1, "event": "message", "topic": target.topic, "message": text});
        let view = read_stream_line(code.clone(), line.to_string()).unwrap();
        assert_eq!(
            (
                view.id.as_str(),
                view.ntfy_id.as_str(),
                view.server.as_str()
            ),
            ("a1", "n1", "LordsHelper")
        );

        let keepalive = r#"{"id":"k","time":2,"event":"keepalive","topic":"t"}"#;
        assert!(read_stream_line(code.clone(), keepalive.to_owned()).is_none());
        let stranger =
            serde_json::json!({"id": "n2", "time": 3, "event": "message", "message": "hi"});
        assert!(read_stream_line(code, stranger.to_string()).is_none());
    }

    /// For trying the app on an emulator without the desktop: fills a
    /// store with two connections and a watched server, and writes the
    /// pairing code to a file. `S3V_DEV_MOBILE` =
    /// `s3 from here,s3 from the phone,access,secret,bucket,ntfy from the phone,code file`
    /// (an emulator reaches this computer at 10.0.2.2).
    #[test]
    #[ignore]
    fn dev_seed_store() {
        use farfile_core::doc::{Doc, Entry};
        use farfile_core::store::Store;

        let spec = std::env::var("S3V_DEV_MOBILE").expect("S3V_DEV_MOBILE");
        let [here, phone, access, secret, bucket, ntfy, file] =
            spec.split(',').collect::<Vec<_>>()[..]
        else {
            panic!("seven fields expected");
        };
        let store = |endpoint: &str| StoreSpec::S3 {
            endpoint: endpoint.to_owned(),
            region: String::new(),
            bucket: bucket.to_owned(),
            prefix: "farfile".to_owned(),
            access_key: access.to_owned(),
            secret_key: secret.to_owned(),
            path_style: true,
        };
        let key = SyncKey::generate().unwrap();
        let mut doc = Doc::new();
        let now = farfile_core::now_ms();
        for (name, value) in [
            (
                "profile/p1",
                serde_json::json!({"id": "p1", "name": "LordsHelper", "protocol": "sftp",
                    "endpoint": "lords.example.com", "port": 2222, "access_key": "theo",
                    "folder": "Prod", "favorite": true, "color": "blue", "tags": ["web"]}),
            ),
            ("secret/p1", serde_json::json!("hunter2")),
            (
                "profile/p0",
                serde_json::json!({"id": "p0", "name": "Wasabi", "protocol": "s3",
                    "endpoint": "s3.eu-west-2.wasabisys.com", "access_key": "AKEXAMPLE", "path_style": true}),
            ),
            (
                "monitor",
                serde_json::json!({"watched": ["p1"], "rules": {}}),
            ),
        ] {
            doc.items.insert(
                name.to_owned(),
                Entry {
                    at: now,
                    by: "dev".to_owned(),
                    value: Some(value),
                },
            );
        }
        Store::open(store(here), crate::local::provider(), "test")
            .unwrap()
            .write_doc(&key, &doc)
            .unwrap();
        let code = Pairing::new(
            "DEV-PC".to_owned(),
            store(phone),
            &key,
            Some(PushSpec {
                server: ntfy.to_owned(),
            }),
        )
        .encode();
        std::fs::write(file, &code).unwrap();
    }

    /// Sends a critical alert about the seeded server: `S3V_DEV_ALERT` =
    /// `code file,ntfy from here,level`.
    #[test]
    #[ignore]
    fn dev_publish_alert() {
        let spec = std::env::var("S3V_DEV_ALERT").expect("S3V_DEV_ALERT");
        let [file, ntfy, level] = spec.split(',').collect::<Vec<_>>()[..] else {
            panic!("three fields expected");
        };
        let code = std::fs::read_to_string(file).unwrap();
        let key = Pairing::decode(&code).unwrap().key().unwrap();
        let alert = Alert {
            id: Alert::new_id(),
            at: farfile_core::now_ms(),
            server_id: "p1".to_owned(),
            server: "LordsHelper".to_owned(),
            metric: "disk:/".to_owned(),
            level: level.to_owned(),
            title: "LordsHelper : disque / à 96 %".to_owned(),
            body: "Seuil critique : 95 %".to_owned(),
            value: Some(96.0),
            limit: Some(95.0),
            from: "DEV-PC".to_owned(),
        };
        let agent = farfile_core::http::agent(crate::local::provider(), "test");
        push::publish(&agent, ntfy, &key, &alert).unwrap();
    }

    /// For trying the dashboard on an emulator: settings kept on an SSH
    /// server (an SFTP store), which is also the watched server, logged in
    /// to by password ("Mot de passe"), by key file ("Clé") and through a
    /// jump host ("Rebond", which the phone cannot do). `S3V_DEV_DASHBOARD` =
    /// `host from here,host from the phone,port,user,password,private key file,code file`.
    #[test]
    #[ignore]
    fn dev_seed_dashboard() {
        use farfile_core::doc::{Doc, Entry};
        use farfile_core::store::Store;

        let spec = std::env::var("S3V_DEV_DASHBOARD").expect("S3V_DEV_DASHBOARD");
        let [here, phone, port, user, password, key_file, file] =
            spec.split(',').collect::<Vec<_>>()[..]
        else {
            panic!("seven fields expected");
        };
        let port: u16 = port.parse().unwrap();
        let store = |host: &str| StoreSpec::Sftp {
            host: host.to_owned(),
            port,
            user: user.to_owned(),
            password: password.to_owned(),
            private_key: String::new(),
            host_key: String::new(),
            path: "farfile-dashboard".to_owned(),
        };
        let server = |name: &str, extra: serde_json::Value| {
            let mut profile = serde_json::json!({"name": name, "protocol": "sftp", "endpoint": phone,
                "port": port, "access_key": user, "folder": "Test"});
            for (field, value) in extra.as_object().unwrap() {
                profile[field] = value.clone();
            }
            profile
        };
        let key = SyncKey::generate().unwrap();
        let mut doc = Doc::new();
        for (name, value) in [
            (
                "profile/pw",
                server("Mot de passe", serde_json::json!({"id": "pw"})),
            ),
            ("secret/pw", serde_json::json!(password)),
            (
                "profile/key",
                server("Clé", serde_json::json!({"id": "key", "auth": "key"})),
            ),
            (
                "keyfile/key",
                serde_json::json!({"name": "id_ed25519", "content": std::fs::read_to_string(key_file).unwrap()}),
            ),
            (
                "profile/jump",
                server("Rebond", serde_json::json!({"id": "jump", "jump": "pw"})),
            ),
            (
                "monitor",
                serde_json::json!({"watched": ["pw", "key", "jump"],
                    "rules": {"disk": {"enabled": true, "warning": 50.0, "critical": 99.0}}}),
            ),
        ] {
            doc.items.insert(
                name.to_owned(),
                Entry {
                    at: farfile_core::now_ms(),
                    by: "dev".to_owned(),
                    value: Some(value),
                },
            );
        }
        Store::open(store(here), crate::local::provider(), "test")
            .unwrap()
            .write_doc(&key, &doc)
            .unwrap();
        let code = Pairing::new("DEV-PC".to_owned(), store(phone), &key, None).encode();
        std::fs::write(file, &code).unwrap();
    }
}
