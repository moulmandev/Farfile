//! TablePlus: `Connections.plist` and `ConnectionGroups.plist` on macOS and
//! Windows (in its `Data` folder), `connections.json` and
//! `connection_groups.json` on Linux. Its passwords stay in the Keychain or
//! its own store.

use std::collections::HashMap;
use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Kept, Tunnel};
use crate::hosts::HostColor;
use crate::import::plist::Plist;
use crate::profiles::Protocol;

/// `dir` is TablePlus's `Data` folder (`settings` on Linux).
pub fn read(dir: &Path) -> Vec<Found> {
    let (connections, groups) = match std::fs::read(dir.join("Connections.plist")) {
        Ok(bytes) => (
            Plist::parse(&bytes).unwrap_or(Plist::Other),
            std::fs::read(dir.join("ConnectionGroups.plist"))
                .ok()
                .and_then(|bytes| Plist::parse(&bytes))
                .unwrap_or(Plist::Other),
        ),
        Err(_) => (linux(&dir.join("connections.json"), CONNECTION_KEYS), linux(&dir.join("connection_groups.json"), GROUP_KEYS)),
    };
    let groups = group_paths(&groups);
    connections
        .items()
        .iter()
        .filter_map(|entry| connection(entry, &groups))
        .collect()
}

/// The keys of the Linux version, and those of the property lists.
const CONNECTION_KEYS: &[(&str, &str)] = &[
    ("id", "ID"),
    ("name", "ConnectionName"),
    ("db-driver", "Driver"),
    ("db-host", "DatabaseHost"),
    ("db-port", "DatabasePort"),
    ("db-user", "DatabaseUser"),
    ("db-name", "DatabaseName"),
    ("group-id", "GroupID"),
    ("use-ssh-tunnel", "isOverSSH"),
    ("ssh-host", "ServerAddress"),
    ("ssh-port", "ServerPort"),
    ("ssh-user", "ServerUser"),
    ("ssh-key-path", "ServerPrivateKeyName"),
];
const GROUP_KEYS: &[(&str, &str)] = &[("id", "ID"), ("name", "Name"), ("group-id", "GroupID")];

/// `{"objects": […]}` with the keys renamed as the property lists have them.
fn linux(path: &Path, keys: &[(&str, &str)]) -> Plist {
    let Some(json) = super::read_text(path).and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return Plist::Other;
    };
    let objects = json["objects"].as_array().into_iter().flatten().map(|object| {
        let entries = keys
            .iter()
            .filter_map(|(from, to)| {
                let value = match &object[*from] {
                    serde_json::Value::String(text) => Plist::Text(text.clone()),
                    serde_json::Value::Number(number) => Plist::Integer(number.as_i64()?),
                    serde_json::Value::Bool(flag) => Plist::Bool(*flag),
                    _ => return None,
                };
                Some(((*to).to_owned(), value))
            })
            .collect();
        Plist::Dict(entries)
    });
    Plist::Array(objects.collect())
}

/// Group id → its path; groups nest through their own `GroupID`.
fn group_paths(groups: &Plist) -> HashMap<String, String> {
    let parent_of: HashMap<String, (String, String)> = groups
        .items()
        .iter()
        .map(|group| (group.text("ID"), (group.text("Name").replace('/', "-"), group.text("GroupID"))))
        .collect();
    parent_of
        .keys()
        .map(|id| {
            let mut parts = Vec::new();
            let mut current = id.as_str();
            while let Some((name, parent)) = parent_of.get(current).filter(|_| parts.len() < 32) {
                parts.push(name.as_str());
                current = parent;
            }
            parts.reverse();
            (id.clone(), parts.join("/"))
        })
        .collect()
}

fn connection(entry: &Plist, groups: &HashMap<String, String>) -> Option<Found> {
    let driver = entry.text("Driver").to_ascii_lowercase();
    let protocol = match driver.as_str() {
        "mysql" | "mariadb" => Protocol::MySql,
        "postgresql" | "cockroach" | "redshift" | "greenplum" => Protocol::Postgres,
        "mongo" | "mongodb" => Protocol::Mongo,
        _ => return None,
    };
    // A socket is not reached from here.
    if entry.flag("isUseSocket") || entry.flag("isSocket") {
        return None;
    }
    let user = entry.text("DatabaseUser");
    // 1 asks each time, 2 has none, 3 runs a command; else it is saved.
    let saved = matches!(entry.text("DatabasePasswordMode").as_str(), "" | "0");
    let tunnel = entry.flag("isOverSSH").then(|| {
        let key = entry.text("ServerPrivateKeyName");
        Tunnel {
            host: entry.text("ServerAddress"),
            port: super::port(&entry.text("ServerPort")),
            user: entry.text("ServerUser"),
            password: None,
            // A bare name is a file of ~/.ssh.
            key_path: match key.as_str() {
                "" => String::new(),
                name if !name.contains(['/', '\\']) => super::expand_home(&format!("~/.ssh/{name}")),
                path => super::expand_home(path),
            },
        }
    });
    Some(Found {
        name: entry.text("ConnectionName"),
        group: groups.get(&entry.text("GroupID")).cloned().unwrap_or_default(),
        protocol,
        host: entry.text("DatabaseHost"),
        port: super::port(&entry.text("DatabasePort")),
        kept: (saved && !user.is_empty()).then_some(Kept::By("TablePlus")),
        user,
        // MongoDB's would be taken for the authentication database.
        database: if protocol == Protocol::Mongo { String::new() } else { entry.text("DatabaseName") },
        tls: tls(&driver, &entry.text("tLSMode")),
        color: match entry.text("Enviroment").as_str() {
            "production" => Some(HostColor::Red),
            "staging" => Some(HostColor::Orange),
            "testing" => Some(HostColor::Blue),
            "development" => Some(HostColor::Green),
            _ => None,
        },
        tunnel,
        ..Found::default()
    })
}

/// `tLSMode` indexes each driver's menu of TLS settings. Only the choices
/// that require encryption are taken; the rest keep the default, which
/// encrypts when the server offers it.
fn tls(driver: &str, index: &str) -> Tls {
    let required: &[&str] = match driver {
        "mysql" => &["2", "3", "4"],
        "mariadb" => &["1", "2"],
        "mongo" | "mongodb" => &["1", "2"],
        _ => &["2", "4", "5"],
    };
    if required.contains(&index) { Tls::Require } else { Tls::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_and_groups_are_read() {
        let dir = std::env::temp_dir().join(format!("farfile-tableplus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Connections.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><array>
  <dict>
    <key>ID</key><string>A1</string><key>ConnectionName</key><string>Shop</string>
    <key>Driver</key><string>PostgreSQL</string><key>DatabaseHost</key><string>127.0.0.1</string>
    <key>DatabasePort</key><string>5433</string><key>DatabaseUser</key><string>app</string>
    <key>DatabaseName</key><string>shop</string><key>GroupID</key><string>G2</string>
    <key>isOverSSH</key><true/><key>ServerAddress</key><string>bastion.example</string>
    <key>ServerPort</key><string>22</string><key>ServerUser</key><string>ops</string>
    <key>isUsePrivateKey</key><true/><key>ServerPrivateKeyName</key><string>/keys/ops</string>
    <key>tLSMode</key><integer>2</integer><key>Enviroment</key><string>production</string>
  </dict>
  <dict>
    <key>ID</key><string>A2</string><key>ConnectionName</key><string>Docs</string>
    <key>Driver</key><string>Mongo</string><key>DatabaseHost</key><string>mongo.example</string>
    <key>DatabasePort</key><integer>27017</integer><key>DatabaseUser</key><string>me</string>
    <key>DatabasePasswordMode</key><integer>1</integer>
  </dict>
  <dict><key>ID</key><string>A3</string><key>Driver</key><string>SQLite</string></dict>
</array></plist>"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("ConnectionGroups.plist"),
            r#"<plist version="1.0"><array>
  <dict><key>ID</key><string>G1</string><key>Name</key><string>Clients</string><key>GroupID</key><string></string></dict>
  <dict><key>ID</key><string>G2</string><key>Name</key><string>Acme</string><key>GroupID</key><string>G1</string></dict>
</array></plist>"#,
        )
        .unwrap();
        let found = read(&dir);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(found.len(), 2, "SQLite is left out");
        let shop = &found[0];
        assert_eq!((shop.group.as_str(), shop.port, shop.database.as_str()), ("Clients/Acme", 5433, "shop"));
        assert_eq!((shop.tls, shop.color, shop.kept), (Tls::Require, Some(HostColor::Red), Some(Kept::By("TablePlus"))));
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.key_path.as_str()), ("bastion.example", "/keys/ops"));
        let docs = &found[1];
        assert_eq!((docs.protocol, docs.port, docs.kept), (Protocol::Mongo, 27017, None), "asked each time");
    }

    #[test]
    fn the_linux_version_is_read() {
        let dir = std::env::temp_dir().join(format!("farfile-tableplus-linux-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("connections.json"),
            r#"{"objects":[{"id":"1","name":"Blog","db-driver":"MySQL","db-host":"blog.example","db-port":"3306","db-user":"wp","db-name":"wp"}]}"#,
        )
        .unwrap();
        let found = read(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].host.as_str(), found[0].protocol), ("Blog", "blog.example", Protocol::MySql));
    }
}
