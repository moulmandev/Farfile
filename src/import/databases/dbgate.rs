//! DbGate: one JSON object per line of `~/.dbgate/connections.jsonl`, the
//! passwords as `crypt:` tokens (the `simple-encryptor` of Node) under a key
//! kept in `~/.dbgate/.key`, itself sealed with a key DbGate ships.

use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Tunnel, Url};
use crate::import::crypto;
use crate::profiles::Protocol;

/// What DbGate seals its `.key` file with.
const DEFAULT_KEY: &str = "mQAUaXhavRGJDxDTXSCg7Ej0xMmGCrx6OKA07DIMBiDcYYkvkaXjTAzPUEHEHEf9";

pub fn read(dir: &Path) -> Vec<Found> {
    let Some(text) = super::read_text(&dir.join("connections.jsonl")) else {
        return Vec::new();
    };
    let key = field_key(dir);
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|connection| one(&connection, key.as_deref()))
        .collect()
}

/// The key the fields are encrypted with, which the `.key` file holds.
fn field_key(dir: &Path) -> Option<String> {
    let token = super::read_text(&dir.join(".key"))?;
    let sealed = crypto::simple_encryptor(DEFAULT_KEY, &token)?;
    Some(sealed["encryptionKey"].as_str()?.to_owned())
}

fn reveal(value: &serde_json::Value, key: Option<&str>) -> Option<String> {
    let value = value.as_str()?;
    let password = match value.strip_prefix("crypt:") {
        Some(token) => crypto::simple_encryptor(key?, token)?.as_str()?.to_owned(),
        None => value.to_owned(),
    };
    (!password.is_empty()).then_some(password)
}

fn text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.trim().to_owned(),
        serde_json::Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn one(connection: &serde_json::Value, key: Option<&str>) -> Option<Found> {
    // Kept on their own, never saved by the user.
    if connection["unsaved"].as_bool() == Some(true) {
        return None;
    }
    let engine = connection["engine"].as_str()?;
    let protocol = match engine.split('@').next()? {
        "mysql" | "mariadb" => Protocol::MySql,
        // CockroachDB and Redshift speak PostgreSQL.
        "postgres" | "cockroach" | "redshift" => Protocol::Postgres,
        "mongo" | "mongo-legacy" => Protocol::Mongo,
        _ => return None,
    };
    let asked = matches!(connection["passwordMode"].as_str(), Some("askPassword" | "askUser"));
    let mut found = Found {
        name: text(&connection["displayName"]),
        group: text(&connection["parent"]),
        protocol,
        host: text(&connection["server"]),
        port: super::port(&text(&connection["port"])),
        user: text(&connection["user"]),
        password: if asked { None } else { reveal(&connection["password"], key) },
        // MongoDB's would be taken for the authentication database.
        database: if protocol == Protocol::Mongo { String::new() } else { text(&connection["defaultDatabase"]) },
        ..Found::default()
    };
    if connection["useDatabaseUrl"].as_bool() == Some(true) {
        let url = text(&connection["databaseUrl"]);
        if protocol == Protocol::Mongo {
            found.uri = url;
        } else if let Some(url) = Url::parse(&url) {
            (found.host, found.port) = url.host_port();
            found.user = url.user.clone();
            found.password = url.password.clone().or(found.password);
            found.database = url.path.clone();
        }
    }
    // Never the connection string itself, which may hold the password.
    if found.name.is_empty() {
        found.name = match Url::parse(&found.uri) {
            Some(url) if found.host.is_empty() => url.hosts.join(","),
            _ => found.host.clone(),
        };
    }
    if connection["useSsl"].as_bool() == Some(true) {
        found.tls = if connection["sslRejectUnauthorized"].as_bool() == Some(true) { Tls::Verify } else { Tls::Require };
    }
    if connection["useSshTunnel"].as_bool() == Some(true) {
        let by_key = connection["sshMode"].as_str() == Some("keyFile");
        found.tunnel = Some(Tunnel {
            host: text(&connection["sshHost"]),
            port: super::port(&text(&connection["sshPort"])),
            user: text(&connection["sshLogin"]),
            password: if by_key { None } else { reveal(&connection["sshPassword"], key) },
            key_path: if by_key { text(&connection["sshKeyfile"]) } else { String::new() },
        });
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_are_read() {
        // Sealed by Node's crypto as `simple-encryptor` does, with the key
        // `{"encryptionKey":"00112233…"}` in `.key`.
        let dir = std::env::temp_dir().join(format!("farfile-dbgate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".key"), KEY_FILE).unwrap();
        let lines = [
            format!(
                r#"{{"_id":"1","engine":"postgres@dbgate-plugin-postgres","displayName":"Shop","parent":"Prod","server":"db.example","port":"5433","user":"app","password":"crypt:{PASSWORD}","defaultDatabase":"shop","useSshTunnel":true,"sshMode":"keyFile","sshHost":"bastion.example","sshPort":"2222","sshLogin":"ops","sshKeyfile":"/home/me/.ssh/id"}}"#
            ),
            r#"{"_id":"2","engine":"mongo@dbgate-plugin-mongo","useDatabaseUrl":true,"databaseUrl":"mongodb://app:pw@m.example/","passwordMode":"saveRaw"}"#.to_owned(),
            r#"{"_id":"3","engine":"sqlite@dbgate-plugin-sqlite","databaseFile":"/tmp/a.db"}"#.to_owned(),
            r#"{"_id":"4","engine":"mysql@dbgate-plugin-mysql","server":"tmp.example","unsaved":true}"#.to_owned(),
        ];
        std::fs::write(dir.join("connections.jsonl"), lines.join("\n")).unwrap();
        let found = read(&dir);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(found.len(), 2);
        let shop = &found[0];
        assert_eq!((shop.name.as_str(), shop.group.as_str(), shop.port), ("Shop", "Prod", 5433));
        assert_eq!((shop.user.as_str(), shop.password.as_deref()), ("app", Some("db pass")));
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.port, tunnel.key_path.as_str()), (2222, "/home/me/.ssh/id"));
        assert_eq!((found[1].uri.as_str(), found[1].name.as_str()), ("mongodb://app:pw@m.example/", "m.example"));
    }

    const KEY_FILE: &str = "a618b84747b25beb8f34a1b315f8006555b57eea1b418406a17cfa5528bf24ec0f0e0d0c0b0a09080706050403020100/MsSosSnkFO5MPhaUJGDRHx+OdEQ7JMkHmGsP3feGEJd28TrBj+2yHvmRbE8xxCINv/GDwur8uW4OqimMKTaQA/fA7C05G4Y7oh4YPXIjC8JWdRDT3Ht8zDln9lqVX8W";
    const PASSWORD: &str = "2e77655123a9997086fa519dd629a2b49e52c57c4224a264a9eab58b1c65466f000102030405060708090a0b0c0d0e0f9hCuDxRGh3rY83Ae7YNzZQ==";
}
