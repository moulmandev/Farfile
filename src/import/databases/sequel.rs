//! Sequel Ace and Sequel Pro (macOS): `Favorites.plist`, a tree of groups
//! and favourites. Their passwords are in the Keychain, not read here.

use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Kept, Source, Tunnel, expand_home};
use crate::hosts::HostColor;
use crate::import::plist::Plist;
use crate::profiles::Protocol;

pub fn read(path: &Path, source: Source) -> Vec<Found> {
    let Some(plist) = std::fs::read(path).ok().and_then(|bytes| Plist::parse(&bytes)) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if let Some(root) = plist.get("Favorites Root") {
        walk(root, &mut Vec::new(), source, &mut found);
    }
    found
}

fn walk(node: &Plist, groups: &mut Vec<String>, source: Source, found: &mut Vec<Found>) {
    let Some(children) = node.get("Children") else {
        return;
    };
    for child in children.items() {
        if child.get("Children").is_some() {
            groups.push(child.text("Name").replace('/', "-"));
            walk(child, groups, source, found);
            groups.pop();
        } else {
            found.extend(favorite(child, &groups.join("/"), source));
        }
    }
}

fn favorite(entry: &Plist, group: &str, source: Source) -> Option<Found> {
    // 0 TCP/IP, 2 SSH; sockets, AWS IAM and Vault are not for here.
    let kind = entry.text("type");
    if !matches!(kind.as_str(), "0" | "2" | "") {
        return None;
    }
    let host = entry.text("host");
    let user = entry.text("user");
    let tunnel = (kind == "2").then(|| Tunnel {
        host: entry.text("sshHost"),
        port: super::port(&entry.text("sshPort")),
        user: entry.text("sshUser"),
        password: None,
        key_path: if entry.flag("sshKeyLocationEnabled") {
            expand_home(&entry.text("sshKeyLocation"))
        } else {
            String::new()
        },
    });
    // Sequel Ace's colours; Sequel Pro's live in its preferences.
    let color = match (source, entry.text("colorIndex").as_str()) {
        (Source::SequelAce, "0") => Some(HostColor::Red),
        (Source::SequelAce, "1") => Some(HostColor::Orange),
        (Source::SequelAce, "2") => Some(HostColor::Yellow),
        (Source::SequelAce, "3") => Some(HostColor::Green),
        (Source::SequelAce, "4") => Some(HostColor::Blue),
        (Source::SequelAce, "5") => Some(HostColor::Purple),
        _ => None,
    };
    Some(Found {
        name: entry.text("name"),
        group: group.to_owned(),
        protocol: Protocol::MySql,
        host: if host.is_empty() { "127.0.0.1".to_owned() } else { host },
        port: super::port(&entry.text("port")),
        kept: (!user.is_empty()).then_some(Kept::Keychain),
        user,
        database: entry.text("database"),
        tls: if entry.flag("useSSL") { Tls::Require } else { Tls::default() },
        color,
        tunnel,
        ..Found::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAVORITES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Favorites Root</key>
	<dict>
		<key>Children</key>
		<array>
			<dict>
				<key>Children</key>
				<array>
					<dict>
						<key>colorIndex</key><integer>3</integer>
						<key>database</key><string>shop</string>
						<key>host</key><string>127.0.0.1</string>
						<key>id</key><integer>123</integer>
						<key>name</key><string>Shop</string>
						<key>port</key><string>3307</string>
						<key>sshHost</key><string>bastion.example</string>
						<key>sshKeyLocation</key><string>/Users/me/.ssh/id_ed25519</string>
						<key>sshKeyLocationEnabled</key><integer>1</integer>
						<key>sshPort</key><string></string>
						<key>sshUser</key><string>ops</string>
						<key>type</key><integer>2</integer>
						<key>useSSL</key><integer>0</integer>
						<key>user</key><string>app</string>
					</dict>
				</array>
				<key>IsExpanded</key><true/>
				<key>Name</key><string>Clients</string>
			</dict>
			<dict>
				<key>name</key><string>Socket</string>
				<key>socket</key><string>/tmp/mysql.sock</string>
				<key>type</key><integer>1</integer>
			</dict>
		</array>
		<key>IsExpanded</key><true/>
		<key>Name</key><string>FAVOURITES</string>
	</dict>
</dict>
</plist>"#;

    #[test]
    fn favourites_are_read() {
        let plist = Plist::parse(FAVORITES.as_bytes()).unwrap();
        let mut found = Vec::new();
        walk(plist.get("Favorites Root").unwrap(), &mut Vec::new(), Source::SequelAce, &mut found);
        assert_eq!(found.len(), 1, "sockets are left out");
        let shop = &found[0];
        assert_eq!((shop.group.as_str(), shop.name.as_str()), ("Clients", "Shop"));
        assert_eq!((shop.port, shop.database.as_str(), shop.color), (3307, "shop", Some(HostColor::Green)));
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.port, tunnel.user.as_str()), ("bastion.example", 0, "ops"));
        assert_eq!(tunnel.key_path, "/Users/me/.ssh/id_ed25519");
        assert_eq!(shop.kept, Some(Kept::Keychain), "the password is in the Keychain");
    }
}
