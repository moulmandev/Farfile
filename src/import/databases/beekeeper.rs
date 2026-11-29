//! Beekeeper Studio: the `saved_connection` table of its SQLite file
//! (`app.db`), its folders in `connection_folder`. Passwords and MongoDB's
//! connection strings are sealed with `simple-encryptor` under a key the
//! `.key` file beside holds, itself sealed with a key Beekeeper ships.

use std::collections::HashMap;
use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, SqliteCopy, Tunnel, Url};
use crate::hosts::HostColor;
use crate::import::crypto;
use crate::profiles::Protocol;

/// What Beekeeper seals its `.key` file with.
const DEFAULT_KEY: &str = "38782F413F442A472D4B6150645367566B59703373367639792442264529482B";

/// `dir` is Beekeeper's folder of application data.
pub fn read(dir: &Path) -> Vec<Found> {
    let Some(copy) = SqliteCopy::open(&dir.join("app.db")) else {
        return Vec::new();
    };
    let key = super::read_text(&dir.join(".key"))
        .and_then(|token| crypto::simple_encryptor(DEFAULT_KEY, &token))
        .and_then(|sealed| sealed["encryptionKey"].as_str().map(str::to_owned));
    let folders = folders(&copy);
    copy.rows("saved_connection")
        .iter()
        .filter_map(|row| connection(row, key.as_deref(), &folders))
        .collect()
}

/// Folder id → its path (folders nest since 2026).
fn folders(copy: &SqliteCopy) -> HashMap<String, String> {
    let rows = copy.rows("connection_folder");
    let parent_of: HashMap<&str, (&str, &str)> = rows
        .iter()
        .filter_map(|row| {
            let id = row.get("id")?.as_str();
            Some((id, (row.get("name").map_or("", String::as_str), row.get("parentId").map_or("", String::as_str))))
        })
        .collect();
    parent_of
        .keys()
        .map(|id| {
            let mut parts = Vec::new();
            let mut current = *id;
            // A loop guard: folders are never this deep.
            while let Some((name, parent)) = parent_of.get(current).filter(|_| parts.len() < 32) {
                parts.push(name.trim().replace('/', "-"));
                current = parent;
            }
            parts.reverse();
            ((*id).to_owned(), parts.join("/"))
        })
        .collect()
}

fn connection(row: &HashMap<String, String>, key: Option<&str>, folders: &HashMap<String, String>) -> Option<Found> {
    let get = |column: &str| row.get(column).map_or("", |value| value.trim());
    let on = |column: &str| get(column) == "1";
    let reveal = |column: &str| -> Option<String> {
        let sealed = get(column);
        if sealed.is_empty() {
            return None;
        }
        crypto::simple_encryptor(key?, sealed)?.as_str().map(str::to_owned).filter(|text| !text.is_empty())
    };
    // Copies of the connections of a workspace in the cloud.
    if !matches!(get("workspaceId"), "" | "-1") {
        return None;
    }
    let protocol = match get("connectionType") {
        "mysql" | "mariadb" | "tidb" => Protocol::MySql,
        "postgresql" | "postgres" | "psql" | "cockroachdb" | "redshift" | "greengage" => Protocol::Postgres,
        "mongodb" => Protocol::Mongo,
        _ => return None,
    };
    let mut found = Found {
        name: get("name").to_owned(),
        group: folders.get(get("connectionFolderId")).cloned().unwrap_or_default(),
        protocol,
        host: get("host").to_owned(),
        port: super::port(get("port")),
        user: get("username").to_owned(),
        password: reveal("password"),
        // MongoDB's would be taken for the authentication database.
        database: if protocol == Protocol::Mongo { String::new() } else { get("defaultDatabase").to_owned() },
        color: color(get("labelColor")),
        ..Found::default()
    };
    // MongoDB's form only takes a connection string; the others may have
    // one too (`uri` before 2025).
    let url = reveal("url").or_else(|| reveal("uri"));
    match url {
        Some(url) if protocol == Protocol::Mongo => found.uri = url,
        Some(url) if found.host.is_empty() => {
            if let Some(url) = Url::parse(&url) {
                (found.host, found.port) = url.host_port();
                found.user.clone_from(&url.user);
                found.password = url.password.clone().or(found.password);
                found.database.clone_from(&url.path);
            }
        }
        _ => {}
    }
    if found.uri.is_empty() && found.host.is_empty() {
        return None;
    }
    if on("ssl") {
        found.tls = if on("sslRejectUnauthorized") { Tls::Verify } else { Tls::Require };
    }
    if on("sshEnabled") {
        let mode = get("sshMode");
        found.tunnel = Some(Tunnel {
            host: get("sshHost").to_owned(),
            port: super::port(get("sshPort")),
            user: get("sshUsername").to_owned(),
            password: if mode == "userpass" { reveal("sshPassword") } else { None },
            key_path: if mode == "keyfile" { get("sshKeyfile").to_owned() } else { String::new() },
        });
    }
    Some(found)
}

fn color(label: &str) -> Option<HostColor> {
    match label {
        "red" => Some(HostColor::Red),
        "orange" => Some(HostColor::Orange),
        "yellow" => Some(HostColor::Yellow),
        "green" => Some(HostColor::Green),
        "blue" => Some(HostColor::Blue),
        "purple" => Some(HostColor::Purple),
        "pink" => Some(HostColor::Pink),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Sealed by Node's crypto as `simple-encryptor` does.
    const KEY_FILE: &str = "cae8298426d98953cea753599b300b50e6356a6e0a67c0fd699b5d0f9dd7c1350f0e0d0c0b0a09080706050403020100oq8cLXZq8DPRu1AjECuSBUbFLdQOKsu0FdD2mjzDwVPvoEwX3rokSdqpmymo1k5Cor8nkiyAUyJDZwXCo4E3xgoIHFxy/KwCcvI76DHjxNfEZ/PFIhhjBTzRq4lkEZsh";
    const PASSWORD: &str = "d05b74e4a88d4302de9106c8a78813d0c446225727ca59fd9044fe98dc3454aa000102030405060708090a0b0c0d0e0f4puhCutDIKOlq2n9SkkYeA==";
    const MONGO_URL: &str = "487f14b97852660df900a30a0d688e86bc4ca65e31d04568d5149e66104e5392101112131415161718191a1b1c1d1e1f7yWZrOyw3TiUvCL0TBobY20JLyy8VpnQxSdBUiB2yKAvBVSmkljKY2Z+n8V0fWNJXuv2dgZvIlUAh9xDpeT6+A==";

    #[test]
    fn saved_connections_are_read() {
        let dir = std::env::temp_dir().join(format!("farfile-beekeeper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".key"), KEY_FILE).unwrap();
        let db = rusqlite::Connection::open(dir.join("app.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE connection_folder (id INTEGER PRIMARY KEY, name TEXT, parentId INTEGER);
             INSERT INTO connection_folder VALUES (1, 'Clients', NULL), (2, 'Acme', 1);
             CREATE TABLE saved_connection (id INTEGER PRIMARY KEY, name TEXT, connectionType TEXT, host TEXT,
                 port INTEGER, username TEXT, password TEXT, defaultDatabase TEXT, url TEXT, labelColor TEXT,
                 ssl INTEGER, sslRejectUnauthorized INTEGER, sshEnabled INTEGER, sshMode TEXT, sshHost TEXT,
                 sshPort INTEGER, sshUsername TEXT, sshPassword TEXT, sshKeyfile TEXT, connectionFolderId INTEGER,
                 workspaceId INTEGER);",
        )
        .unwrap();
        db.execute(
            "INSERT INTO saved_connection VALUES
                 (1, 'Shop', 'postgresql', '10.0.0.5', 5433, 'app', ?1, 'shop', NULL, 'red', 1, 0,
                  1, 'keyfile', 'bastion.example', 22, 'ops', NULL, '/home/me/.ssh/id', 2, -1),
                 (2, 'Docs', 'mongodb', NULL, NULL, NULL, NULL, 'docs', ?2, 'default', 0, 0, 0, 'agent', NULL, NULL, NULL, NULL, NULL, NULL, -1),
                 (3, 'Cloud copy', 'mysql', 'cloud.example', 3306, 'x', NULL, NULL, NULL, NULL, 0, 0, 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 7),
                 (4, 'Local file', 'sqlite', NULL, NULL, NULL, NULL, '/tmp/a.db', NULL, NULL, 0, 0, 0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, -1)",
            [PASSWORD, MONGO_URL],
        )
        .unwrap();
        drop(db);
        let found = read(&dir);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(found.len(), 2, "neither the cloud's copy nor SQLite");
        let shop = &found[0];
        assert_eq!((shop.group.as_str(), shop.host.as_str(), shop.port), ("Clients/Acme", "10.0.0.5", 5433));
        assert_eq!((shop.password.as_deref(), shop.database.as_str()), (Some("pg secret"), "shop"));
        assert_eq!((shop.tls, shop.color), (Tls::Require, Some(HostColor::Red)));
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.key_path.as_str()), ("bastion.example", "/home/me/.ssh/id"));
        assert_eq!(found[1].uri, "mongodb://app:m%40ngo@mongo.example:27017/?authSource=admin");
    }
}
