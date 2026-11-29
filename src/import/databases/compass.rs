//! MongoDB Compass: one JSON file per connection in `Connections/`, its
//! secrets sealed with Electron's `safeStorage` (see
//! [`crate::import::crypto::electron`]), its folders in `Folders/`.

use std::path::Path;

use super::{Found, Kept, Tunnel, Url, split_host_port};
use crate::hosts::HostColor;
use crate::import::crypto;
use crate::profiles::Protocol;

pub fn read(dir: &Path) -> Vec<Found> {
    let Ok(entries) = std::fs::read_dir(dir.join("Connections")) else {
        return Vec::new();
    };
    let local_state = super::read_text(&dir.join("Local State"));
    let folders = super::read_text(&dir.join("Folders").join("folder-organization.json"))
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .unwrap_or_default();

    let mut files: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")))
        .collect();
    files.sort();
    let mut found: Vec<(bool, Found)> = files
        .iter()
        .filter_map(|path| super::read_text(path))
        .filter_map(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .filter_map(|json| connection(&json, local_state.as_deref(), &folders))
        .collect();
    // The saved ones first, then the recent ones; by name within each.
    found.sort_by(|(a_favorite, a), (b_favorite, b)| {
        b_favorite.cmp(a_favorite).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found.into_iter().map(|(_, found)| found).collect()
}

/// One connection, and whether it is a saved one (not a recent one).
fn connection(json: &serde_json::Value, local_state: Option<&str>, folders: &serde_json::Value) -> Option<(bool, Found)> {
    let info = &json["connectionInfo"];
    let options = &info["connectionOptions"];
    let uri = drop_app_name(options["connectionString"].as_str()?.trim());
    let url = Url::parse(&uri)?;
    let favorite = &info["favorite"];
    let saved = match info["savedConnectionType"].as_str() {
        Some(kind) => kind == "favorite",
        None => favorite.is_object(),
    };

    let mut kept = None;
    let secrets = match json["connectionSecrets"].as_str() {
        Some(sealed) => {
            let opened = crypto::base64(sealed)
                .and_then(|blob| crypto::electron(local_state, &blob))
                .and_then(|plain| serde_json::from_slice::<serde_json::Value>(&plain).ok());
            if opened.is_none() {
                kept = Some(Kept::By("MongoDB Compass"));
            }
            opened.unwrap_or_default()
        }
        None => serde_json::Value::Null,
    };
    // The password is kept percent-encoded, as in the connection string.
    let password = secrets["password"]
        .as_str()
        .map(crate::database::percent_decode)
        .or_else(|| url.password.clone());

    let id = info["id"].as_str().or(json["_id"].as_str()).unwrap_or("");
    let group = folders["assignments"][id]
        .as_str()
        .and_then(|folder| {
            folders["folders"]
                .as_array()?
                .iter()
                .find(|candidate| candidate["id"].as_str() == Some(folder))?["name"]
                .as_str()
        })
        .unwrap_or("")
        .replace('/', "-");
    let name = match favorite["name"].as_str().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => url.hosts.join(","),
    };

    let ssh = &options["sshTunnel"];
    let tunnel = ssh["host"].as_str().map(str::trim).filter(|host| !host.is_empty()).map(|ssh_host| {
        let (ssh_host, port_in_host) = split_host_port(ssh_host);
        Tunnel {
            host: ssh_host,
            port: ssh["port"]
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .or_else(|| ssh["port"].as_str().map(super::port))
                .unwrap_or(port_in_host),
            user: ssh["username"].as_str().unwrap_or("").to_owned(),
            password: secrets["sshTunnelPassword"].as_str().map(str::to_owned),
            key_path: ssh["identityKeyFile"].as_str().unwrap_or("").to_owned(),
        }
    });
    let found = Found {
        name,
        group,
        protocol: Protocol::Mongo,
        user: url.user.clone(),
        password,
        uri,
        color: favorite["color"].as_str().and_then(color),
        tunnel,
        kept,
        ..Found::default()
    };
    Some((saved, found))
}

/// Compass names itself in the connection string it saves; it takes that
/// out again when connecting, and so do we.
fn drop_app_name(uri: &str) -> String {
    let Some((base, query)) = uri.split_once('?') else {
        return uri.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            !(key.eq_ignore_ascii_case("appName")
                && crate::database::percent_decode(&value.replace('+', " "))
                    .to_lowercase()
                    .starts_with("mongodb compass"))
        })
        .collect();
    if kept.is_empty() { base.to_owned() } else { format!("{base}?{}", kept.join("&")) }
}

/// Compass's colours, `color1` to `color9`.
fn color(code: &str) -> Option<HostColor> {
    match code.trim() {
        "color1" => Some(HostColor::Green),
        "color2" => Some(HostColor::Teal),
        "color3" => Some(HostColor::Blue),
        "color4" | "color5" => Some(HostColor::Purple),
        "color6" => Some(HostColor::Red),
        "color7" => Some(HostColor::Pink),
        "color8" => Some(HostColor::Orange),
        "color9" => Some(HostColor::Yellow),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_one(json: &str, folders: &str) -> (bool, Found) {
        let json: serde_json::Value = serde_json::from_str(json).unwrap();
        let folders: serde_json::Value = serde_json::from_str(folders).unwrap();
        connection(&json, None, &folders).unwrap()
    }

    #[test]
    fn connections_are_read() {
        let (saved, atlas) = read_one(
            r#"{"_id":"1","connectionInfo":{"id":"1","favorite":{"name":"Atlas","color":"color6"},
                "savedConnectionType":"favorite",
                "connectionOptions":{"connectionString":"mongodb+srv://app@cluster0.example.net/?retryWrites=true&appName=MongoDB+Compass"}},
                "version":1}"#,
            r#"{"folders":[{"id":"f","name":"Cloud"}],"assignments":{"1":"f"}}"#,
        );
        assert!(saved);
        assert_eq!((atlas.name.as_str(), atlas.group.as_str()), ("Atlas", "Cloud"));
        assert_eq!(atlas.uri, "mongodb+srv://app@cluster0.example.net/?retryWrites=true");
        assert_eq!((atlas.user.as_str(), atlas.color), ("app", Some(HostColor::Red)));
        assert!(atlas.kept.is_none() && atlas.password.is_none());

        let (saved, recent) = read_one(
            r#"{"connectionInfo":{"id":"2","savedConnectionType":"recent",
                "connectionOptions":{"connectionString":"mongodb://localhost:27017/?directConnection=true"}},
                "connectionSecrets":"bm90IGEgc2VhbGVkIGJsb2I="}"#,
            "{}",
        );
        assert!(!saved);
        assert_eq!(recent.name, "localhost:27017");
        assert_eq!(recent.kept, Some(Kept::By("MongoDB Compass")), "unreadable secrets");
    }

    #[test]
    fn tunnels_are_read() {
        let (_, tunnelled) = read_one(
            r#"{"connectionInfo":{"id":"3","favorite":{"name":"Prod"},
                "connectionOptions":{"connectionString":"mongodb://admin@10.0.0.4:27018/?authSource=admin&tls=true",
                "sshTunnel":{"host":"bastion.example","port":2222,"username":"ops","identityKeyFile":"/home/me/.ssh/id"}}}}"#,
            "{}",
        );
        assert_eq!(tunnelled.uri, "mongodb://admin@10.0.0.4:27018/?authSource=admin&tls=true");
        let tunnel = tunnelled.tunnel.unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.port, tunnel.user.as_str()), ("bastion.example", 2222, "ops"));
        assert_eq!(tunnel.key_path, "/home/me/.ssh/id");
        assert_eq!(drop_app_name("mongodb://h/?appName=mongodb%20compass%201.4"), "mongodb://h/");
        assert_eq!(drop_app_name("mongodb://h/?appName=mine&w=1"), "mongodb://h/?appName=mine&w=1");
    }
}
