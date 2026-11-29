//! pgAdmin 4: the `server` and `servergroup` tables of its SQLite file
//! (`pgadmin4.db`). Columns came and went over the years, so only those
//! present are read. Passwords are encrypted under a key kept in the
//! system's keyring or derived from the master password: not read.

use std::collections::HashMap;
use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Kept, SqliteCopy, Tunnel, libpq_tls};
use crate::hosts::HostColor;
use crate::profiles::Protocol;

pub fn read(path: &Path) -> Vec<Found> {
    let Some(copy) = SqliteCopy::open(path) else {
        return Vec::new();
    };
    let groups: HashMap<String, String> = copy
        .rows("servergroup")
        .into_iter()
        .filter_map(|mut row| Some((row.remove("id")?, row.remove("name")?)))
        .collect();
    copy.rows("server").iter().filter_map(|row| server(row, &groups)).collect()
}

fn server(row: &HashMap<String, String>, groups: &HashMap<String, String>) -> Option<Found> {
    let get = |column: &str| row.get(column).map_or("", |value| value.trim());
    let on = |column: &str| get(column) == "1";
    // Made on the fly from the Query Tool, never listed.
    if on("is_adhoc") {
        return None;
    }
    // A libpq service instead of an address: see `pg_service.conf`.
    let host = [get("host"), get("hostaddr")].into_iter().find(|host| !host.is_empty())?.to_owned();
    // Since pgAdmin 7, libpq's settings are one JSON; before, columns.
    let params: serde_json::Value = serde_json::from_str(get("connection_params")).unwrap_or_default();
    let sslmode = params["sslmode"].as_str().unwrap_or(get("ssl_mode"));
    let tunnel = on("use_ssh_tunnel").then(|| {
        let by_key = on("tunnel_authentication");
        Tunnel {
            host: get("tunnel_host").to_owned(),
            port: super::port(get("tunnel_port")),
            user: get("tunnel_username").to_owned(),
            password: None,
            key_path: if by_key { get("tunnel_identity_file").to_owned() } else { String::new() },
        }
    });
    Some(Found {
        name: get("name").to_owned(),
        // Every server is in a group; the first one, "Servers", means none.
        group: match groups.get(get("servergroup_id")).map_or("", |name| name.trim()) {
            "Servers" => String::new(),
            name => name.replace('/', "-"),
        },
        protocol: Protocol::Postgres,
        host,
        port: super::port(get("port")),
        user: get("username").to_owned(),
        database: get("maintenance_db").to_owned(),
        tls: libpq_tls(sslmode),
        color: HostColor::nearest(get("bgcolor")),
        kept: (on("save_password") && !get("password").is_empty()).then_some(Kept::By("pgAdmin")),
        tunnel,
        ..Found::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of each era: columns of pgAdmin 6, and of today.
    #[test]
    fn servers_are_read_from_either_schema() {
        let dir = std::env::temp_dir().join(format!("farfile-pgadmin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pgadmin4.db");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE servergroup (id INTEGER PRIMARY KEY, user_id INTEGER, name VARCHAR(128));
             INSERT INTO servergroup VALUES (1, 1, 'Servers'), (2, 1, 'Clients/EU');
             CREATE TABLE server (id INTEGER PRIMARY KEY, user_id INTEGER, servergroup_id INTEGER, name TEXT,
                 host TEXT, port INTEGER, maintenance_db TEXT, username TEXT, password TEXT, save_password INTEGER,
                 bgcolor TEXT, service TEXT, use_ssh_tunnel INTEGER, tunnel_host TEXT, tunnel_port TEXT,
                 tunnel_username TEXT, tunnel_authentication INTEGER, tunnel_identity_file TEXT,
                 connection_params TEXT, is_adhoc INTEGER);
             INSERT INTO server VALUES
                 (1, 1, 2, 'Shop', '10.0.0.5', 5433, 'shop', 'app', '3a2b', 1, '#ff2020', NULL,
                  1, 'bastion.example', '2222', 'ops', 1, '/home/me/.ssh/id', '{\"sslmode\":\"verify-full\",\"connect_timeout\":10}', 0),
                 (2, 1, 1, 'Ad hoc', 'x.example', 5432, 'postgres', 'me', NULL, 0, NULL, NULL, 0, NULL, '22', NULL, 0, NULL, '{}', 1),
                 (3, 1, 1, 'By service', NULL, NULL, NULL, NULL, NULL, 0, NULL, 'prod', 0, NULL, '22', NULL, 0, NULL, '{}', 0);",
        )
        .unwrap();
        drop(db);
        let found = read(&path);

        // pgAdmin 6: SSL in columns, no `connection_params` nor `is_adhoc`.
        let old = dir.join("old.db");
        let db = rusqlite::Connection::open(&old).unwrap();
        db.execute_batch(
            "CREATE TABLE servergroup (id INTEGER PRIMARY KEY, user_id INTEGER, name VARCHAR(128));
             CREATE TABLE server (id INTEGER PRIMARY KEY, servergroup_id INTEGER, name TEXT, host TEXT, port INTEGER,
                 maintenance_db TEXT, username TEXT, ssl_mode TEXT);
             INSERT INTO server VALUES (1, 1, 'Old', 'old.example', 5432, 'postgres', 'admin', 'require');",
        )
        .unwrap();
        drop(db);
        let old = read(&old);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(found.len(), 1, "neither the ad hoc one nor the service");
        let shop = &found[0];
        assert_eq!((shop.group.as_str(), shop.host.as_str(), shop.port), ("Clients-EU", "10.0.0.5", 5433));
        assert_eq!((shop.user.as_str(), shop.database.as_str()), ("app", "shop"));
        assert_eq!((shop.tls, shop.color, shop.kept), (Tls::Verify, Some(HostColor::Red), Some(Kept::By("pgAdmin"))));
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.port, tunnel.key_path.as_str()), ("bastion.example", 2222, "/home/me/.ssh/id"));

        assert_eq!(old.len(), 1);
        assert_eq!((old[0].name.as_str(), old[0].tls, old[0].group.as_str()), ("Old", Tls::Require, ""));
    }
}
