//! HeidiSQL: its sessions in the registry on Windows
//! (`HKCU\Software\HeidiSQL\Servers`), in `settings.json` for its Linux and
//! macOS builds, or in `portable_settings.txt`. Sessions nest in folders,
//! which are keys holding a `Folder` value.

use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Tunnel, port};
use crate::hosts::HostColor;
use crate::import::registry::{self, Tree, Value};
use crate::profiles::Protocol;

pub fn registry() -> Vec<Found> {
    // A session's own keys (its query history, its filters) are not read.
    registry::read(r"Software\HeidiSQL\Servers", &|depth, key| depth == 0 || key.has("Folder"))
        .map(|servers| sessions(&servers))
        .unwrap_or_default()
}

pub fn file(path: &Path) -> Vec<Found> {
    let Some(text) = super::read_text(path) else {
        return Vec::new();
    };
    let tree = if text.trim_start().starts_with('{') {
        match serde_json::from_str(&text) {
            Ok(json) => Tree::from_json(&json),
            Err(_) => return Vec::new(),
        }
    } else {
        portable(&text)
    };
    tree.key("Servers").map(sessions).unwrap_or_default()
}

/// The lines of `portable_settings.txt` (and of HeidiSQL's export):
/// `Servers\Folder\Session\Host<|||>1<|||>value`, 1 for text, 3 for numbers.
fn portable(text: &str) -> Tree {
    let mut tree = Tree::default();
    for line in text.lines() {
        let parts: Vec<&str> = line.split("<|||>").collect();
        let [path, kind, value] = parts[..] else {
            continue;
        };
        let mut keys: Vec<&str> = path.split('\\').collect();
        let Some(name) = keys.pop() else {
            continue;
        };
        let value = match kind {
            "1" => Value::Text(value.replace("<{{{>", "\r").replace("<}}}>", "\n")),
            "3" => match value.trim().parse() {
                Ok(number) => Value::Number(number),
                Err(_) => continue,
            },
            _ => continue,
        };
        tree.make(&keys).set(name, value);
    }
    tree
}

fn sessions(servers: &Tree) -> Vec<Found> {
    let mut found = Vec::new();
    walk(servers, &mut Vec::new(), &mut found);
    found
}

fn walk(key: &Tree, folders: &mut Vec<String>, found: &mut Vec<Found>) {
    for (name, child) in &key.keys {
        if child.has("Folder") {
            folders.push(name.replace('/', "-"));
            walk(child, folders, found);
            folders.pop();
        } else {
            found.extend(session(name, child, &folders.join("/")));
        }
    }
}

fn session(name: &str, values: &Tree, group: &str) -> Option<Found> {
    let net_type = values.number("NetType").unwrap_or(0);
    let protocol = match net_type {
        // TCP, the SSH tunnel of old, ProxySQL's administration, MySQL on
        // RDS and ClickHouse's MySQL interface all speak MySQL.
        0 | 2 | 11 | 16 | 18 => Protocol::MySql,
        8 | 9 => Protocol::Postgres,
        // Named pipes, SQL Server, SQLite, Interbase, Firebird…
        _ => return None,
    };
    // The tunnel flag came later: without it, the type says.
    let ssh = values.flag("SSHtunnelActive").unwrap_or(matches!(net_type, 2 | 9 | 16))
        && (protocol == Protocol::Postgres || matches!(net_type, 2 | 16));
    let host = values.text("Host");
    let tunnel = ssh.then(|| Tunnel {
        host: match values.text("SSHtunnelHost") {
            ssh_host if ssh_host.is_empty() => host.clone(),
            ssh_host => ssh_host,
        },
        port: values.number("SSHtunnelHostPort").and_then(|port| u16::try_from(port).ok()).unwrap_or(0),
        user: values.text("SSHtunnelUser"),
        password: decrypt(&values.text("SSHtunnelPassword")),
        key_path: values.text("SSHtunnelPrivateKey"),
    });
    let databases = values.text("Databases");
    let database = match protocol {
        // PostgreSQL connects to the database it is given.
        Protocol::Postgres => databases.trim().to_owned(),
        // MySQL's are the ones shown in the tree: the first one to start in.
        _ => databases.split(';').map(str::trim).find(|name| !name.is_empty()).unwrap_or("").to_owned(),
    };
    let tls = if values.flag("SSL_Active").unwrap_or(false) {
        match values.number("SSL_Verification").unwrap_or(2) {
            0 => Tls::Require,
            _ => Tls::Verify,
        }
    } else {
        Tls::default()
    };
    // Asked for at each connection: nothing stored.
    let password = match values.flag("LoginPrompt") {
        Some(true) => None,
        _ => decrypt(&values.text("Password")),
    };
    Some(Found {
        name: name.to_owned(),
        group: group.to_owned(),
        protocol,
        host,
        port: port(&values.text("Port")),
        user: values.text("User"),
        password,
        database,
        tls,
        color: values.number("TreeBackground").and_then(color),
        tunnel,
        ..Found::default()
    })
}

/// A Delphi colour (`$00BBGGRR`); the special ones (`clNone`…) are above.
fn color(value: u64) -> Option<HostColor> {
    if value > 0x00ff_ffff {
        return None;
    }
    let (red, green, blue) = (value & 0xff, (value >> 8) & 0xff, (value >> 16) & 0xff);
    HostColor::nearest(&format!("#{red:02x}{green:02x}{blue:02x}"))
}

/// HeidiSQL's encoding of passwords: each character plus a salt (the last
/// digit), as two hex digits, or four and a final `0` when one does not fit
/// in a byte.
fn decrypt(stored: &str) -> Option<String> {
    let stored = stored.trim();
    if !stored.is_ascii() {
        return None;
    }
    let salt = stored.chars().last()?.to_digit(10)?;
    let body = &stored[..stored.len() - 1];
    let text = if salt == 0 {
        let salt = body.chars().last()?.to_digit(10)?;
        let body = &body[..body.len() - 1];
        let units = (0..body.len() / 4)
            .map(|index| {
                let unit = u32::from_str_radix(&body[index * 4..index * 4 + 4], 16).ok()?;
                Some(((unit + 65536 - salt) % 65536) as u16)
            })
            .collect::<Option<Vec<u16>>>()?;
        String::from_utf16(&units).ok()?
    } else {
        let bytes = (0..body.len() / 2)
            .map(|index| {
                let byte = i32::from_str_radix(&body[index * 2..index * 2 + 2], 16).ok()? - salt as i32;
                Some(if byte < 0 { byte + 255 } else { byte } as u8)
            })
            .collect::<Option<Vec<u8>>>()?;
        // The Windows build encodes characters up to U+00FF; the others,
        // the bytes of UTF-8.
        String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&byte| char::from(byte)).collect())
    };
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HeidiSQL's `encrypt`, for the tests.
    fn encrypt(text: &str, salt: u32) -> String {
        if text.chars().any(|c| u32::from(c) > 255) {
            let units: String = text.encode_utf16().map(|unit| format!("{:04X}", (u32::from(unit) + salt) % 65536)).collect();
            return format!("{units}{salt}0");
        }
        let bytes: String = text
            .chars()
            .map(|c| {
                let value = u32::from(c) + salt;
                format!("{:02X}", if value > 255 { value - 255 } else { value })
            })
            .collect();
        format!("{bytes}{salt}")
    }

    #[test]
    fn passwords_are_decoded() {
        for (text, salt) in [("s3cret!", 4), ("pässwörd", 9), ("€uro ok", 3), ("ÿ", 1)] {
            let stored = encrypt(text, salt);
            let expected = if text == "ÿ" { "\0" } else { text };
            assert_eq!(decrypt(&stored).as_deref(), Some(expected), "{stored}");
        }
        assert_eq!(decrypt("7A7B7C3"), Some("wxy".into()));
        assert!(decrypt("5").is_none(), "an empty password");
        assert!(decrypt("").is_none() && decrypt("zz2").is_none());
    }

    const PORTABLE: &str = "FontName<|||>1<|||>Consolas\r\n\
        Servers\\Clients\\Folder<|||>3<|||>1\r\n\
        Servers\\Clients\\Acme\\Folder<|||>3<|||>1\r\n\
        Servers\\Clients\\Acme\\Shop\\Host<|||>1<|||>127.0.0.1\r\n\
        Servers\\Clients\\Acme\\Shop\\Port<|||>1<|||>3307\r\n\
        Servers\\Clients\\Acme\\Shop\\User<|||>1<|||>shop\r\n\
        Servers\\Clients\\Acme\\Shop\\Password<|||>1<|||>7A7B7C3\r\n\
        Servers\\Clients\\Acme\\Shop\\NetType<|||>3<|||>2\r\n\
        Servers\\Clients\\Acme\\Shop\\SSHtunnelHost<|||>1<|||>bastion.example\r\n\
        Servers\\Clients\\Acme\\Shop\\SSHtunnelHostPort<|||>3<|||>2200\r\n\
        Servers\\Clients\\Acme\\Shop\\SSHtunnelUser<|||>1<|||>ops\r\n\
        Servers\\Clients\\Acme\\Shop\\SSHtunnelPrivateKey<|||>1<|||>C:\\keys\\ops.ppk\r\n\
        Servers\\Clients\\Acme\\Shop\\Databases<|||>1<|||>shop;shop_test\r\n\
        Servers\\Clients\\Acme\\Shop\\Comment<|||>1<|||>two<{{{><}}}>lines\r\n\
        Servers\\Clients\\Acme\\Shop\\QueryHistory\\1<|||>1<|||>select 1\r\n\
        Servers\\Analytics\\Host<|||>1<|||>pg.example\r\n\
        Servers\\Analytics\\NetType<|||>3<|||>8\r\n\
        Servers\\Analytics\\Databases<|||>1<|||>warehouse\r\n\
        Servers\\Analytics\\SSL_Active<|||>3<|||>1\r\n\
        Servers\\Analytics\\SSL_Verification<|||>3<|||>0\r\n\
        Servers\\Analytics\\SSHtunnelActive<|||>3<|||>0\r\n\
        Servers\\Analytics\\LoginPrompt<|||>3<|||>1\r\n\
        Servers\\Analytics\\Password<|||>1<|||>7A7B7C3\r\n\
        Servers\\Analytics\\TreeBackground<|||>3<|||>255\r\n\
        Servers\\Local SQLite\\Host<|||>1<|||>C:\\data\\app.db\r\n\
        Servers\\Local SQLite\\NetType<|||>3<|||>10\r\n\
        Servers\\Pipe\\Host<|||>1<|||>MySQL\r\n\
        Servers\\Pipe\\NetType<|||>3<|||>1\r\n\
        broken line\r\n";

    #[test]
    fn sessions_and_folders_are_read() {
        let tree = portable(PORTABLE);
        let found = sessions(tree.key("Servers").unwrap());
        let names: Vec<&str> = found.iter().map(|found| found.name.as_str()).collect();
        assert_eq!(names, ["Shop", "Analytics"], "SQLite and named pipes are left out");

        let shop = &found[0];
        assert_eq!(shop.group, "Clients/Acme");
        assert_eq!((shop.protocol, shop.host.as_str(), shop.port), (Protocol::MySql, "127.0.0.1", 3307));
        assert_eq!((shop.user.as_str(), shop.password.as_deref()), ("shop", Some("wxy")));
        assert_eq!(shop.database, "shop");
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.port, tunnel.user.as_str()), ("bastion.example", 2200, "ops"));
        assert_eq!(tunnel.key_path, r"C:\keys\ops.ppk");

        let analytics = &found[1];
        assert_eq!((analytics.protocol, analytics.database.as_str()), (Protocol::Postgres, "warehouse"));
        assert_eq!(analytics.tls, Tls::Require);
        assert!(analytics.tunnel.is_none(), "turned off");
        assert!(analytics.password.is_none(), "asked at each connection");
        assert_eq!(analytics.color, Some(HostColor::Red));
    }

    #[test]
    fn the_json_of_the_lazarus_build_is_read() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{"Servers":{"Prod":{"Folder":true,"db1":{"Host":"10.0.0.5","Port":"3306","NetType":0,"User":"root","Password":"7A7B7C3"}}}}"#,
        )
        .unwrap();
        let found = sessions(Tree::from_json(&json).key("Servers").unwrap());
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].group.as_str(), found[0].host.as_str()), ("Prod", "10.0.0.5"));
    }
}
