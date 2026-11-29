//! DBeaver: `<project>/.dbeaver/data-sources*.json` in its workspace, and
//! the users and passwords of `credentials-config*.json` next to it,
//! encrypted with a key every DBeaver shares.

use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Kept, Tunnel, Url, libpq_tls};
use crate::import::crypto;
use crate::profiles::Protocol;

/// DBeaver's key for the credentials it keeps in a project.
const KEY: [u8; 16] = [
    0xba, 0xbb, 0x4a, 0x9f, 0x77, 0x4a, 0xb8, 0x53, 0xc9, 0x6c, 0x2d, 0x65, 0x3d, 0xfe, 0x54, 0x4a,
];

pub fn read(workspace: &Path) -> Vec<Found> {
    let Ok(entries) = std::fs::read_dir(workspace) else {
        return Vec::new();
    };
    let mut projects: Vec<_> = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    // The default project first.
    projects.sort_by_key(|path| (path.file_name().is_none_or(|name| name != "General"), path.clone()));
    let mut found = Vec::new();
    for project in projects {
        let config = project.join(".dbeaver");
        let Ok(files) = std::fs::read_dir(&config) else {
            continue;
        };
        let mut files: Vec<String> = files
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with("data-sources") && name.ends_with(".json"))
            .collect();
        files.sort();
        let project_name = project.file_name().and_then(|name| name.to_str()).unwrap_or("");
        for file in files {
            let Some(json) = super::read_text(&config.join(&file)).and_then(|text| serde_json::from_str(&text).ok()) else {
                continue;
            };
            // `data-sources-2.json` goes with `credentials-config-2.json`.
            let suffix = &file["data-sources".len()..file.len() - ".json".len()];
            let credentials = std::fs::read(config.join(format!("credentials-config{suffix}.json")))
                .ok()
                .and_then(|file| open(&file))
                .unwrap_or_default();
            found.extend(parse(&json, &credentials, if project_name == "General" { "" } else { project_name }));
        }
    }
    found
}

/// The credentials file: a random IV, then AES-128-CBC of JSON.
fn open(file: &[u8]) -> Option<serde_json::Value> {
    let (iv, sealed) = file.split_at_checked(16)?;
    serde_json::from_slice(&crypto::aes_cbc(&KEY, iv, sealed)?).ok()
}

fn parse(json: &serde_json::Value, credentials: &serde_json::Value, project: &str) -> Vec<Found> {
    let Some(connections) = json["connections"].as_object() else {
        return Vec::new();
    };
    connections
        .iter()
        .filter_map(|(id, connection)| one(connection, &credentials[id.as_str()], project))
        .collect()
}

fn text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.trim().to_owned(),
        serde_json::Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn one(connection: &serde_json::Value, credentials: &serde_json::Value, project: &str) -> Option<Found> {
    let protocol = match connection["provider"].as_str()? {
        // MariaDB too, under the driver `mariaDB`.
        "mysql" => Protocol::MySql,
        "postgresql" => Protocol::Postgres,
        "mongodb" | "mongo" => Protocol::Mongo,
        _ => return None,
    };
    let configuration = &connection["configuration"];
    let mut host = text(&configuration["host"]);
    let mut port = super::port(&text(&configuration["port"]));
    let mut database = text(&configuration["database"]);
    let url = Url::parse(&text(&configuration["url"]));
    if host.is_empty()
        && let Some(url) = &url
    {
        (host, port) = url.host_port();
        if database.is_empty() {
            database = url.path.clone();
        }
    }

    let login = &credentials["#connection"];
    let user = Some(text(&login["user"]))
        .filter(|user| !user.is_empty())
        .unwrap_or_else(|| text(&configuration["user"]));
    let password = Some(text(&login["password"]))
        .filter(|password| !password.is_empty())
        .or_else(|| Some(text(&configuration["password"])).filter(|password| !password.is_empty()));
    // Saved, but in the secure storage of Eclipse or the system.
    let kept = (password.is_none() && connection["save-password"].as_bool() == Some(true) && !user.is_empty())
        .then_some(Kept::By("DBeaver"));

    let handlers = &configuration["handlers"];
    let ssh = &handlers["ssh_tunnel"];
    let tunnel = (ssh["enabled"].as_bool() == Some(true)).then(|| {
        let properties = &ssh["properties"];
        // Older versions keep the tunnel's login under `network/…`.
        let login = [&credentials["network/ssh_tunnel"], &credentials["ssh_tunnel"]];
        let pick = |key: &str| {
            login
                .iter()
                .map(|login| text(&login[key]))
                .chain([text(&properties[key]), text(&ssh[key])])
                .find(|value| !value.is_empty())
        };
        let by_key = properties["authType"].as_str() == Some("PUBLIC_KEY");
        Tunnel {
            host: text(&properties["host"]),
            port: super::port(&text(&properties["port"])),
            user: pick("user").unwrap_or_default(),
            password: if by_key { None } else { pick("password") },
            key_path: if by_key { text(&properties["keyPath"]) } else { String::new() },
        }
    });
    let tls = ["postgre_ssl", "mysql_ssl", "mongo_ssl"]
        .iter()
        .map(|name| &handlers[*name])
        .find(|handler| handler["enabled"].as_bool() == Some(true))
        .map_or(Tls::default(), |handler| match handler["properties"]["ssl.sslMode"].as_str() {
            Some(mode) => libpq_tls(mode),
            None => Tls::Require,
        });

    let folder = text(&connection["folder"]);
    let group = [project, folder.as_str()].iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join("/");
    Some(Found {
        name: text(&connection["name"]),
        group,
        protocol,
        host,
        port,
        user,
        password,
        database,
        tls,
        tunnel,
        kept,
        ..Found::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: &str = r#"{
        "folders": {"Prod": {}, "Prod/EU": {"parent": "Prod"}},
        "connections": {
            "postgres-jdbc-1": {
                "provider": "postgresql", "driver": "postgres-jdbc", "name": "Warehouse",
                "save-password": true, "folder": "Prod/EU",
                "configuration": {
                    "host": "10.0.0.8", "port": "5433", "database": "dw",
                    "url": "jdbc:postgresql://10.0.0.8:5433/dw", "auth-model": "native",
                    "handlers": {
                        "ssh_tunnel": {"type": "TUNNEL", "enabled": true, "save-password": true,
                            "properties": {"host": "bastion.example", "port": 22, "authType": "PASSWORD"}},
                        "postgre_ssl": {"type": "CONFIG", "enabled": true, "properties": {"ssl.sslMode": "verify-full"}}
                    }
                }
            },
            "mariaDB-2": {
                "provider": "mysql", "driver": "mariaDB", "name": "Blog", "save-password": true,
                "configuration": {"url": "jdbc:mariadb://blog.example:3307/wp", "user": "wp"}
            },
            "sqlite-3": {"provider": "generic", "driver": "sqlite_jdbc", "name": "Local file", "configuration": {}}
        }
    }"#;

    #[test]
    fn data_sources_and_credentials_are_read() {
        let json: serde_json::Value = serde_json::from_str(SOURCES).unwrap();
        let credentials: serde_json::Value = serde_json::from_str(
            r##"{"postgres-jdbc-1": {"#connection": {"user": "analyst", "password": "dw pass"},
                "network/ssh_tunnel": {"user": "ops", "password": "ssh pass"}}}"##,
        )
        .unwrap();
        let mut found = parse(&json, &credentials, "");
        found.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(found.len(), 2, "SQLite is left out");

        let blog = &found[0];
        assert_eq!((blog.host.as_str(), blog.port, blog.database.as_str()), ("blog.example", 3307, "wp"));
        assert_eq!(blog.user, "wp");
        assert_eq!(blog.kept, Some(Kept::By("DBeaver")), "saved, but not here");

        let warehouse = &found[1];
        assert_eq!((warehouse.group.as_str(), warehouse.protocol), ("Prod/EU", Protocol::Postgres));
        assert_eq!((warehouse.host.as_str(), warehouse.port), ("10.0.0.8", 5433));
        assert_eq!((warehouse.user.as_str(), warehouse.password.as_deref()), ("analyst", Some("dw pass")));
        assert_eq!(warehouse.tls, Tls::Verify);
        let tunnel = warehouse.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.user.as_str(), tunnel.password.as_deref()), ("bastion.example", "ops", Some("ssh pass")));
    }

    #[test]
    fn the_credentials_file_is_decrypted() {
        // Made with Python's `cryptography`, as DBeaver writes it.
        let file = crypto::hex(CREDENTIALS).unwrap();
        let credentials = open(&file).unwrap();
        assert_eq!(credentials["c1"]["#connection"]["password"], "pw");
        assert!(open(&file[..10]).is_none());
    }

    const CREDENTIALS: &str = "6465666768696a6b6c6d6e6f7071727393ba0dce2f8bd2768351a360b408f727219ff771162d2e6aa05175fdff8729b15ccc930a596eb01739a867bc9ec847f58be24baab3dab9b6188a133b39ed2249";
}
