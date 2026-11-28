//! The names of the synchronised items, and what a phone reads of them.
//!
//! The values are the desktop's own JSON (a `Profile`, the
//! `MonitorSettings`…), passed through as they are: a phone reads the few
//! fields it shows ([`ProfileView`], [`MonitorView`]) and keeps the rest
//! untouched, so that nothing is lost on the way back.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::doc::Items;

/// A saved connection, by id: `profile/<id>`.
pub const PROFILE: &str = "profile/";
/// Its secret (S3 secret key, password or key passphrase).
pub const SECRET: &str = "secret/";
/// The private key file it names, as `{ "name", "content" }`.
pub const KEY_FILE: &str = "keyfile/";
/// An identity of the SSH keychain, and its secrets
/// (`{ "password", "passphrase" }`) and key file.
pub const IDENTITY: &str = "identity/";
pub const IDENTITY_SECRET: &str = "identity-secret/";
pub const IDENTITY_KEY_FILE: &str = "identity-keyfile/";
/// The key of a server as a computer trusts it, by `host:port`: the SHA-256
/// fingerprint (`SHA256:…`), which phones check before logging in.
pub const KNOWN_HOST: &str = "knownhost/";
/// The folders of the list of connections, empty ones included.
pub const FOLDERS: &str = "folders";
/// The watched servers, the thresholds of their alerts.
pub const MONITOR: &str = "monitor";

/// The id an item is about, when it is about one: `profile/abc` → `abc`.
pub fn id_of<'a>(key: &'a str, prefix: &str) -> Option<&'a str> {
    key.strip_prefix(prefix).filter(|id| !id.is_empty())
}

/// What a phone shows of a connection. Read leniently: a field of another
/// type is left at its default rather than losing the connection.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileView {
    pub id: String,
    pub name: String,
    /// `s3`, `sftp` or `ftp`.
    pub protocol: String,
    pub endpoint: String,
    pub port: u16,
    pub user: String,
    pub region: String,
    pub path_style: bool,
    pub initial_path: String,
    pub folder: String,
    pub favorite: bool,
    pub color: String,
    pub tags: Vec<String>,
    /// Whether its secret is synchronised too.
    pub has_secret: bool,
}

impl ProfileView {
    pub fn read(id: &str, value: &Value, items: &Items) -> Self {
        let text = |name: &str| {
            value
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let flag = |name: &str| value.get(name).and_then(Value::as_bool).unwrap_or_default();
        Self {
            id: id.to_owned(),
            name: text("name"),
            protocol: value
                .get("protocol")
                .and_then(Value::as_str)
                .unwrap_or("s3")
                .to_owned(),
            endpoint: text("endpoint"),
            port: value
                .get("port")
                .and_then(Value::as_u64)
                .and_then(|port| u16::try_from(port).ok())
                .unwrap_or(0),
            // Stored under the name of the first version (see the desktop's
            // `Profile::user`).
            user: value
                .get("access_key")
                .or_else(|| value.get("user"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            region: text("region"),
            path_style: flag("path_style"),
            initial_path: text("initial_path"),
            folder: text("folder"),
            favorite: flag("favorite"),
            color: text("color"),
            tags: value
                .get("tags")
                .and_then(Value::as_array)
                .map(|tags| {
                    tags.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            has_secret: items.contains_key(&format!("{SECRET}{id}")),
        }
    }

    /// The name shown: the given one, else where it goes.
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_owned();
        }
        match (self.user.is_empty(), self.endpoint.is_empty()) {
            (_, true) => "?".to_owned(),
            (true, false) => self.endpoint.clone(),
            (false, false) if self.protocol == "s3" => self.endpoint.clone(),
            (false, false) => format!("{}@{}", self.user, self.endpoint),
        }
    }
}

/// Every synchronised connection, sorted by folder then name.
pub fn profiles(items: &Items) -> Vec<ProfileView> {
    let mut views: Vec<ProfileView> = items
        .iter()
        .filter_map(|(key, value)| Some(ProfileView::read(id_of(key, PROFILE)?, value, items)))
        .collect();
    views.sort_by_cached_key(|view| (view.folder.to_lowercase(), view.title().to_lowercase()));
    views
}

/// What a phone shows of the monitoring settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MonitorView {
    /// The watched connections, by id, in their order.
    pub watched: Vec<String>,
    /// The thresholds of every server, as the desktop keeps them.
    pub rules: Value,
    /// The servers with their own thresholds.
    pub overrides: BTreeMap<String, Value>,
}

impl MonitorView {
    pub fn read(items: &Items) -> Self {
        let Some(value) = items.get(MONITOR) else {
            return Self::default();
        };
        Self {
            watched: value
                .get("watched")
                .and_then(Value::as_array)
                .map(|ids| {
                    ids.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            rules: value.get("rules").cloned().unwrap_or(Value::Null),
            overrides: value
                .get("overrides")
                .and_then(Value::as_object)
                .map(|map| {
                    map.iter()
                        .map(|(id, rules)| (id.clone(), rules.clone()))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_desktop_profile_reads_leniently() {
        let mut items = Items::new();
        items.insert(
            "profile/p1".to_owned(),
            json!({
                "id": "p1", "name": "", "protocol": "sftp", "endpoint": "lords.example.com",
                "port": 2222, "access_key": "theo", "folder": "Prod", "tags": ["web", 3],
                "color": "blue", "favorite": "yes", "bookmarks": [{"path": "/var/log"}]
            }),
        );
        items.insert("secret/p1".to_owned(), json!("pw"));
        items.insert(
            "profile/p0".to_owned(),
            json!({"name": "Wasabi", "endpoint": "s3.eu-west-2.wasabisys.com"}),
        );
        items.insert(FOLDERS.to_owned(), json!(["Prod"]));

        let views = profiles(&items);
        assert_eq!(views.len(), 2);
        assert_eq!(views[0].title(), "Wasabi");
        assert_eq!(views[0].protocol, "s3");
        assert!(!views[0].has_secret);
        let lords = &views[1];
        assert_eq!(lords.title(), "theo@lords.example.com");
        assert_eq!((lords.port, lords.user.as_str()), (2222, "theo"));
        assert_eq!(lords.tags, vec!["web".to_owned()]);
        assert!(!lords.favorite, "a value of another type is left out");
        assert!(lords.has_secret);
    }

    #[test]
    fn the_monitor_settings_read_leniently() {
        let mut items = Items::new();
        assert_eq!(MonitorView::read(&items).watched, Vec::<String>::new());
        items.insert(
            MONITOR.to_owned(),
            json!({"watched": ["p1", "p2"], "rules": {"disk": {"warning": 85.0}}, "overrides": {"p2": {}}}),
        );
        let view = MonitorView::read(&items);
        assert_eq!(view.watched, vec!["p1", "p2"]);
        assert_eq!(view.overrides.len(), 1);
        assert_eq!(view.rules["disk"]["warning"], json!(85.0));
    }
}
