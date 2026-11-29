//! The SQLTools extension of VS Code (and of VSCodium, Cursor…): the
//! `sqltools.connections` setting of the user's `settings.json`. Passwords
//! are in the settings only when saved in clear; by default VS Code keeps
//! them.

use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Kept, Tunnel, Url};
use crate::profiles::Protocol;

pub fn read(path: &Path) -> Vec<Found> {
    let Some(text) = super::read_text(path) else {
        return Vec::new();
    };
    let Ok(settings) = serde_json::from_str::<serde_json::Value>(&crate::import::strip_jsonc(&text)) else {
        return Vec::new();
    };
    settings["sqltools.connections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(one)
        .collect()
}

fn text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.trim().to_owned(),
        serde_json::Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn one(connection: &serde_json::Value) -> Option<Found> {
    let protocol = match connection["driver"].as_str()? {
        "MySQL" | "MariaDB" | "TiDB" => Protocol::MySql,
        "PostgreSQL" | "CockroachDB" | "AWS Redshift" => Protocol::Postgres,
        "MongoDB" => Protocol::Mongo,
        _ => return None,
    };
    let mut found = Found {
        name: text(&connection["name"]),
        group: text(&connection["group"]).replace('/', "-"),
        protocol,
        host: text(&connection["server"]),
        port: super::port(&text(&connection["port"])),
        user: text(&connection["username"]),
        password: connection["password"].as_str().filter(|password| !password.is_empty()).map(str::to_owned),
        database: text(&connection["database"]),
        ..Found::default()
    };
    let address = text(&connection["connectString"]);
    if found.host.is_empty() && !address.is_empty() {
        if protocol == Protocol::Mongo {
            found.uri = address;
        } else if let Some(url) = Url::parse(&address) {
            (found.host, found.port) = url.host_port();
            found.user = url.user.clone();
            found.password = url.password.clone();
            found.database = url.path.clone();
        }
    }
    let asked = connection["askForPassword"].as_bool() == Some(true) || connection["useAwsIamAuth"].as_bool() == Some(true);
    if asked {
        found.password = None;
    } else if found.password.is_none() && connection.get("password").is_none() && !found.user.is_empty() {
        // Kept by VS Code for the extension.
        found.kept = Some(Kept::By("VS Code"));
    }
    let ssl = [&connection["pgOptions"]["ssl"], &connection["mysqlOptions"]["ssl"]];
    if ssl.iter().any(|ssl| ssl.as_bool() == Some(true) || ssl.is_object()) {
        found.tls = if ssl.iter().any(|ssl| ssl["rejectUnauthorized"].as_bool() == Some(false)) {
            Tls::Require
        } else {
            Tls::Verify
        };
    }
    if connection["ssh"].as_str() == Some("Enabled") {
        let ssh = &connection["sshOptions"];
        found.tunnel = Some(Tunnel {
            host: text(&ssh["host"]),
            port: super::port(&text(&ssh["port"])),
            user: text(&ssh["username"]),
            password: ssh["password"].as_str().filter(|password| !password.is_empty()).map(str::to_owned),
            key_path: text(&ssh["privateKeyPath"]),
        });
    }
    if found.name.is_empty() {
        found.name.clone_from(&found.host);
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_are_read() {
        let settings = r#"{
            // comments are allowed
            "editor.fontSize": 14,
            "sqltools.connections": [
                {"name": "Shop", "group": "Prod", "driver": "MySQL", "server": "db.example", "port": 3307,
                 "database": "shop", "username": "app", "password": "clear"},
                {"name": "Warehouse", "driver": "PostgreSQL", "server": "pg.example", "port": 5432,
                 "username": "analyst", "pgOptions": {"ssl": {"rejectUnauthorized": false}},
                 "ssh": "Enabled", "sshOptions": {"host": "bastion.example", "port": 22, "username": "ops", "privateKeyPath": "/k"}},
                {"name": "Asked", "driver": "MariaDB", "server": "m.example", "username": "me", "askForPassword": true},
                {"name": "Lite", "driver": "SQLite", "database": "/tmp/a.db"},
            ],
        }"#;
        let dir = std::env::temp_dir().join(format!("farfile-sqltools-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), settings).unwrap();
        let found = read(&dir.join("settings.json"));
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(found.len(), 3, "SQLite is left out");
        assert_eq!((found[0].group.as_str(), found[0].port, found[0].password.as_deref()), ("Prod", 3307, Some("clear")));
        let warehouse = &found[1];
        assert_eq!(warehouse.tls, Tls::Require);
        assert_eq!(warehouse.kept, Some(Kept::By("VS Code")));
        assert_eq!(warehouse.tunnel.as_ref().map(|tunnel| tunnel.key_path.as_str()), Some("/k"));
        assert!(found[2].password.is_none() && found[2].kept.is_none(), "asked for each time");
    }
}
