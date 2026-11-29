//! Robo 3T (formerly Robomongo): `~/.3T/robo-3t/<version>/robo3t.json`,
//! its passwords encrypted with a key of its own kept beside
//! (`~/.3T/robo-3t/robo3t.key`) since 1.3, in clear before.

use std::io::Read;
use std::path::{Path, PathBuf};

use farfile_core::db::Tls;

use super::{Found, Tunnel};
use crate::import::crypto;
use crate::profiles::Protocol;

pub fn read(home: &Path) -> Vec<Found> {
    let Some(file) = settings_file(home) else {
        return Vec::new();
    };
    let Some(json) = super::read_text(&file).and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return Vec::new();
    };
    let key = super::read_text(&home.join(".3T/robo-3t/robo3t.key")).and_then(|text| text.trim().parse::<i64>().ok());
    json["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|connection| one(connection, key))
        .collect()
}

/// The newest version's file: each version starts from a copy of the
/// previous one's.
fn settings_file(home: &Path) -> Option<PathBuf> {
    let newest = |dir: PathBuf, name: &str| -> Option<PathBuf> {
        let mut versions: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(&dir)
            .ok()?
            .flatten()
            .filter_map(|entry| {
                let file = entry.path().join(name);
                let version = entry.file_name().to_str()?.split(['.', '-']).map_while(|part| part.parse().ok()).collect();
                file.is_file().then_some((version, file))
            })
            .collect();
        versions.sort();
        versions.pop().map(|(_, file)| file)
    };
    newest(home.join(".3T/robo-3t"), "robo3t.json")
        .or_else(|| newest(home.join(".3T/robomongo"), "robomongo.json"))
        .or_else(|| newest(home.join(".config/robomongo"), "robomongo.json"))
        .or_else(|| Some(home.join(".config/robomongo/robomongo.json")).filter(|file| file.is_file()))
}

fn text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.trim().to_owned(),
        serde_json::Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

/// A password in clear (before 1.3) or encrypted.
fn secret(object: &serde_json::Value, clear: &str, encrypted: &str, key: Option<i64>) -> Option<String> {
    Some(text(&object[clear]))
        .filter(|password| !password.is_empty())
        .or_else(|| decrypt(object[encrypted].as_str()?, key?))
}

fn one(connection: &serde_json::Value, key: Option<i64>) -> Option<Found> {
    let credentials = connection["credentials"].as_array();
    let login = credentials
        .and_then(|list| list.iter().find(|credential| credential["enabled"].as_bool() == Some(true)))
        .unwrap_or(&serde_json::Value::Null);
    let user = text(&login["userName"]);
    let password = secret(login, "userPassword", "userPasswordEncrypted", key);
    let auth_database = text(&login["databaseName"]);

    let ssl = &connection["ssl"];
    let tls = if ssl["sslEnabled"].as_bool() == Some(true) || connection["sslEnabled"].as_bool() == Some(true) {
        if ssl["allowInvalidCertificates"].as_bool() == Some(true) || ssl["allowInvalidHostnames"].as_bool() == Some(true) {
            Tls::Require
        } else {
            Tls::Verify
        }
    } else {
        Tls::default()
    };

    let mut found = Found {
        name: text(&connection["connectionName"]),
        protocol: Protocol::Mongo,
        user,
        password,
        tls,
        ..Found::default()
    };
    let replica = &connection["replicaSet"];
    if connection["isReplicaSet"].as_bool() == Some(true) {
        // The members, as `host:port`, under "0", "1"…
        let members: Vec<String> = (0..)
            .map_while(|index| replica[index.to_string()].as_str().map(str::trim).map(str::to_owned))
            .filter(|member| !member.is_empty())
            .collect();
        if members.is_empty() {
            return None;
        }
        let mut options = Vec::new();
        let set = text(&replica["setNameUserEntered"]);
        if !set.is_empty() {
            options.push(format!("replicaSet={set}"));
        }
        if !auth_database.is_empty() {
            options.push(format!("authSource={auth_database}"));
        }
        if found.tls != Tls::default() {
            options.push("tls=true".to_owned());
        }
        found.uri = format!("mongodb://{}/?{}", members.join(","), options.join("&"));
    } else {
        found.host = text(&connection["serverHost"]);
        found.port = super::port(&text(&connection["serverPort"]));
        found.database = auth_database;
    }

    let ssh = &connection["ssh"];
    if ssh["enabled"].as_bool() == Some(true) && found.uri.is_empty() {
        let by_key = ssh["method"].as_str() != Some("password");
        found.tunnel = Some(Tunnel {
            host: text(&ssh["host"]),
            port: super::port(&text(&ssh["port"])),
            user: text(&ssh["userName"]),
            password: if by_key { None } else { secret(ssh, "userPassword", "userPasswordEncrypted", key) },
            key_path: if by_key { text(&ssh["privateKeyFile"]) } else { String::new() },
        });
    }
    if found.uri.is_empty() && found.host.is_empty() {
        return None;
    }
    Some(found)
}

/// Qt's SimpleCrypt: a version byte (3), flags, then the bytes chained by
/// XOR with the key's eight bytes and the previous byte; the first one is
/// random, then a checksum or a hash, then maybe zlib.
fn decrypt(stored: &str, key: i64) -> Option<String> {
    let bytes = crypto::base64(stored.trim())?;
    if bytes.len() < 3 || bytes[0] != 3 {
        return None;
    }
    let flags = bytes[1];
    let parts = key.to_le_bytes();
    let mut previous = 0u8;
    let mut plain: Vec<u8> = bytes[2..]
        .iter()
        .enumerate()
        .map(|(index, &byte)| {
            let clear = byte ^ previous ^ parts[index % 8];
            previous = byte;
            clear
        })
        .collect();
    plain.remove(0);
    if flags & 0x02 != 0 {
        plain = plain.get(2..)?.to_vec();
    } else if flags & 0x04 != 0 {
        plain = plain.get(20..)?.to_vec();
    }
    if flags & 0x01 != 0 {
        // `qUncompress`: the length on four bytes, then zlib.
        let mut inflated = Vec::new();
        flate2::read::ZlibDecoder::new(plain.get(4..)?).read_to_end(&mut inflated).ok()?;
        plain = inflated;
    }
    crypto::password(plain).filter(|password| !password.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SimpleCrypt's encryption, with a checksum and without compression.
    fn encrypt(text: &str, key: i64) -> String {
        let parts = key.to_le_bytes();
        let mut bytes = vec![0x5a, 0x12, 0x34];
        bytes.extend_from_slice(text.as_bytes());
        let mut previous = 0u8;
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte ^= parts[index % 8] ^ previous;
            previous = *byte;
        }
        let mut sealed = vec![3, 0x02];
        sealed.extend(bytes);
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        sealed
            .chunks(3)
            .flat_map(|chunk| {
                let value = chunk.iter().fold(0u32, |value, byte| (value << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
                (0..=chunk.len()).map(move |index| ALPHABET[(value >> (18 - 6 * index) & 63) as usize] as char)
            })
            .collect()
    }

    #[test]
    fn connections_are_read() {
        let key = -4_312_809_774_365_092_215;
        let json: serde_json::Value = serde_json::from_str(&format!(
            r#"{{"connections": [
                {{"connectionName": "Local", "serverHost": "localhost", "serverPort": 27017,
                  "credentials": [{{"userName": "admin", "userPasswordEncrypted": "{}", "databaseName": "admin", "enabled": true}}],
                  "ssh": {{"enabled": true, "host": "bastion.example", "port": 22, "userName": "ops", "method": "password",
                           "userPasswordEncrypted": "{}"}},
                  "ssl": {{"sslEnabled": false}}}},
                {{"connectionName": "Cluster", "isReplicaSet": true,
                  "replicaSet": {{"setNameUserEntered": "rs0", "0": "m1.example:27017", "1": "m2.example:27017"}},
                  "credentials": [{{"userName": "app", "userPassword": "clear", "databaseName": "shop", "enabled": true}}],
                  "ssl": {{"sslEnabled": true}}}}
            ]}}"#,
            encrypt("mongo pass", key),
            encrypt("ssh pass", key),
        ))
        .unwrap();
        let found: Vec<Found> = json["connections"].as_array().unwrap().iter().filter_map(|c| one(c, Some(key))).collect();
        assert_eq!(found.len(), 2);

        let local = &found[0];
        assert_eq!((local.host.as_str(), local.port, local.database.as_str()), ("localhost", 27017, "admin"));
        assert_eq!((local.user.as_str(), local.password.as_deref()), ("admin", Some("mongo pass")));
        let tunnel = local.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.password.as_deref()), ("bastion.example", Some("ssh pass")));

        let cluster = &found[1];
        assert_eq!(cluster.uri, "mongodb://m1.example:27017,m2.example:27017/?replicaSet=rs0&authSource=shop&tls=true");
        assert_eq!(cluster.password.as_deref(), Some("clear"));
        assert!(decrypt(&encrypt("x", key), !key).is_none_or(|text| text != "x"), "another key");
    }

    #[test]
    fn the_newest_version_is_read() {
        let home = std::env::temp_dir().join(format!("farfile-robo-{}", std::process::id()));
        for version in ["1.3.1", "1.4.4", "1.4.10-beta"] {
            let dir = home.join(".3T/robo-3t").join(version);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("robo3t.json"), "{}").unwrap();
        }
        let file = settings_file(&home).unwrap();
        let _ = std::fs::remove_dir_all(&home);
        assert!(file.ends_with("1.4.10-beta/robo3t.json"), "{}", file.display());
    }
}
