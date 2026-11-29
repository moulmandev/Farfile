//! The files of the database tools themselves: PostgreSQL's password file
//! (`pgpass`) and service file (`pg_service.conf`), MySQL's login file
//! (`.mylogin.cnf`, written by `mysql_config_editor`) and option file
//! (`~/.my.cnf`).

use std::path::Path;

use super::{Found, libpq_tls, port};
use crate::import::crypto;
use crate::profiles::Protocol;

// ---- pgpass ---------------------------------------------------------------

/// One line of `pgpass`: `host:port:database:user:password`, `*` matching
/// anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgPass {
    host: String,
    port: String,
    database: String,
    user: String,
    password: String,
}

pub fn pgpass(path: &Path) -> Vec<PgPass> {
    super::read_text(path).map(|text| parse_pgpass(&text)).unwrap_or_default()
}

fn parse_pgpass(text: &str) -> Vec<PgPass> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            // `\` escapes the next character, `:` or `\` in practice.
            let mut fields = vec![String::new()];
            let mut chars = line.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => fields.last_mut()?.extend(chars.next()),
                    ':' if fields.len() < 5 => fields.push(String::new()),
                    // The password ends at the next separator.
                    ':' => break,
                    c => fields.last_mut()?.push(c),
                }
            }
            let [host, port, database, user, password] = <[String; 5]>::try_from(fields).ok()?;
            Some(PgPass {
                host,
                port,
                database,
                user,
                password,
            })
        })
        .collect()
}

/// The password libpq would find for this connection.
pub fn pgpass_lookup(entries: &[PgPass], found: &Found) -> Option<String> {
    // Through a tunnel, the host and port are another computer's.
    if found.tunnel.is_some() || !found.uri.is_empty() {
        return None;
    }
    let host = if found.host.is_empty() { "localhost" } else { found.host.as_str() };
    let port = if found.port == 0 { 5432 } else { found.port }.to_string();
    let database = if found.database.is_empty() { "postgres" } else { found.database.as_str() };
    let matches = |pattern: &str, value: &str| pattern == "*" || pattern == value;
    entries
        .iter()
        .find(|entry| {
            matches(&entry.host, host)
                && matches(&entry.port, &port)
                && matches(&entry.database, database)
                && matches(&entry.user, &found.user)
        })
        .map(|entry| entry.password.clone())
        .filter(|password| !password.is_empty())
}

/// The lines naming one server and one user: connections of their own.
pub fn pgpass_connections(entries: &[PgPass]) -> Vec<Found> {
    let given = |field: &str| if field == "*" { String::new() } else { field.to_owned() };
    entries
        .iter()
        .filter(|entry| !matches!(entry.host.as_str(), "*" | "") && !matches!(entry.user.as_str(), "*" | ""))
        .map(|entry| Found {
            name: format!("{}@{}", entry.user, entry.host),
            protocol: Protocol::Postgres,
            host: entry.host.clone(),
            port: port(&given(&entry.port)),
            user: entry.user.clone(),
            password: Some(entry.password.clone()),
            database: given(&entry.database),
            ..Found::default()
        })
        .collect()
}

// ---- pg_service.conf ------------------------------------------------------

/// `[name]` sections of libpq's `key=value` settings.
pub fn pg_service(path: &Path) -> Vec<Found> {
    let Some(text) = super::read_text(path) else {
        return Vec::new();
    };
    sections(&text, |line| line.split_once('=').map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned())))
        .into_iter()
        .filter_map(|(name, settings)| {
            let get = |key: &str| settings.iter().find(|(k, _)| k == key).map_or("", |(_, value)| value.as_str());
            // Several hosts: the first one.
            let host = [get("host"), get("hostaddr")]
                .into_iter()
                .find(|host| !host.is_empty())?
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .to_owned();
            // A path is a socket's folder.
            if host.starts_with('/') {
                return None;
            }
            Some(Found {
                name,
                protocol: Protocol::Postgres,
                host,
                port: port(get("port").split(',').next().unwrap_or("")),
                user: get("user").to_owned(),
                password: Some(get("password").to_owned()).filter(|password| !password.is_empty()),
                database: get("dbname").to_owned(),
                tls: libpq_tls(get("sslmode")),
                ..Found::default()
            })
        })
        .collect()
}

/// The sections of an INI-like file, each line given to `entry`.
fn sections(
    text: &str,
    entry: impl Fn(&str) -> Option<(String, String)>,
) -> Vec<(String, Vec<(String, String)>)> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('!') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            sections.push((name.trim().to_owned(), Vec::new()));
        } else if let Some((_, settings)) = sections.last_mut()
            && let Some(pair) = entry(line)
        {
            settings.push(pair);
        }
    }
    sections
}

// ---- MySQL's option files ------------------------------------------------

/// `key = value` of MySQL's option files: quotes, escapes, comments.
fn option(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once('=').unwrap_or((line, ""));
    let key = key.trim().to_ascii_lowercase().replace('-', "_");
    let mut value = value.trim();
    let quoted = value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\'')));
    if quoted {
        value = &value[1..value.len() - 1];
    } else if let Some(at) = value.find(" #").or_else(|| value.starts_with('#').then_some(0)) {
        value = value[..at].trim_end();
    }
    let mut text = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('b') => text.push('\u{8}'),
            Some('s') => text.push(' '),
            Some(c @ ('"' | '\'' | '\\')) => text.push(c),
            Some(c) => {
                text.push('\\');
                text.push(c);
            }
            None => text.push('\\'),
        }
    }
    Some((key, text))
}

/// The connections of an option file's sections: `[client]` and the login
/// paths of `mysql_config_editor`, `[mysql]` too in `~/.my.cnf`.
fn mysql_sections(text: &str, wanted: impl Fn(&str) -> bool) -> Vec<Found> {
    sections(text, option)
        .into_iter()
        .filter(|(name, _)| wanted(name))
        .filter_map(|(name, settings)| {
            let get = |key: &str| settings.iter().rev().find(|(k, _)| k == key).map_or("", |(_, value)| value.as_str());
            if get("user").is_empty() && get("host").is_empty() {
                return None;
            }
            // Only a socket: not reached from here.
            if get("host").is_empty() && !get("socket").is_empty() {
                return None;
            }
            let host = match get("host") {
                "" => "localhost",
                host => host,
            };
            Some(Found {
                name,
                protocol: Protocol::MySql,
                host: host.to_owned(),
                port: port(get("port")),
                user: get("user").to_owned(),
                password: Some(get("password").to_owned()).filter(|password| !password.is_empty()),
                database: get("database").to_owned(),
                ..Found::default()
            })
        })
        .collect()
}

pub fn mycnf(path: &Path) -> Vec<Found> {
    let Some(text) = super::read_text(path) else {
        return Vec::new();
    };
    mysql_sections(&text, |name| matches!(name, "client" | "mysql"))
        .into_iter()
        .map(|mut found| {
            found.name = format!("~/.my.cnf [{}]", found.name);
            found
        })
        .collect()
}

pub fn mylogin(path: &Path) -> Vec<Found> {
    let Some(text) = std::fs::read(path).ok().and_then(|file| open_login(&file)) else {
        return Vec::new();
    };
    mysql_sections(&text, |_| true)
}

/// `.mylogin.cnf`: four unused bytes, a 20-byte key folded into AES-128's,
/// then each line as its length and its AES-128-ECB.
fn open_login(file: &[u8]) -> Option<String> {
    let key = file.get(4..24)?;
    let mut folded = [0u8; 16];
    for (index, byte) in key.iter().enumerate() {
        folded[index % 16] ^= byte;
    }
    let mut text = String::new();
    let mut at = 24;
    while let Some(length) = file.get(at..at + 4) {
        let length = usize::try_from(i32::from_le_bytes(length.try_into().ok()?)).ok()?;
        let line = file.get(at + 4..at + 4 + length)?;
        text.push_str(&String::from_utf8_lossy(&crypto::aes_ecb(&folded, line)?));
        at += 4 + length;
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pgpass_is_read_and_looked_up() {
        let entries = parse_pgpass(
            "# comment\n\
             db.example:5432:shop:app:pa\\:ss\\\\word:ignored\n\
             *:*:*:postgres:superuser\n\
             localhost:*:*:me:local\n\
             short:line\n",
        );
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].password, r"pa:ss\word");

        let connection = |host: &str, database: &str, user: &str| Found {
            protocol: Protocol::Postgres,
            host: host.to_owned(),
            database: database.to_owned(),
            user: user.to_owned(),
            ..Found::default()
        };
        assert_eq!(pgpass_lookup(&entries, &connection("db.example", "shop", "app")).as_deref(), Some(r"pa:ss\word"));
        assert_eq!(pgpass_lookup(&entries, &connection("anywhere", "", "postgres")).as_deref(), Some("superuser"));
        assert_eq!(pgpass_lookup(&entries, &connection("", "", "me")).as_deref(), Some("local"));
        assert!(pgpass_lookup(&entries, &connection("db.example", "other", "app")).is_none());

        let own = pgpass_connections(&entries);
        let names: Vec<&str> = own.iter().map(|found| found.name.as_str()).collect();
        assert_eq!(names, ["app@db.example", "me@localhost"], "wildcards name no server");
        assert_eq!((own[1].port, own[1].database.as_str()), (0, ""));
    }

    #[test]
    fn option_files_are_read() {
        let text = "[client]\nuser = \"root\"\npassword = 'p\\\"w'\nport=3307 # local\n\
                    [mysqld]\nuser=mysql\n\
                    [mysql]\nhost=db.example\nuser=app\nsocket=/tmp/x\n!includedir /etc/mysql/conf.d/\n";
        let found = mysql_sections(text, |name| matches!(name, "client" | "mysql"));
        assert_eq!(found.len(), 2, "the server's section is not a connection");
        assert_eq!((found[0].host.as_str(), found[0].port, found[0].user.as_str()), ("localhost", 3307, "root"));
        assert_eq!(found[0].password.as_deref(), Some("p\"w"));
        assert_eq!((found[1].host.as_str(), found[1].user.as_str()), ("db.example", "app"));
    }

    #[test]
    fn the_login_file_is_decrypted() {
        // Written the way `mysql_config_editor set --login-path=prod
        // --host=db.example --user=admin --password` does, by Python.
        let file = crypto::hex(LOGIN_FILE).unwrap();
        let found = mysql_sections(&open_login(&file).unwrap(), |_| true);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].host.as_str()), ("prod", "db.example"));
        assert_eq!((found[0].user.as_str(), found[0].password.as_deref()), ("admin", Some("s3cr\"t")));
        assert!(open_login(&file[..10]).is_none_or(|text| text.is_empty()));
    }

    const LOGIN_FILE: &str = "000000000102030405060708090a0b0c0d0e0f1011121314100000000766b7b90cd6e580dad900b3547a27c3100000000e18cca7422849c67512c0fd20473bc020000000bb9aa7d459bf9feaad6d1621a80b782254391b3b6314dcaf4eadc8b9400d7db5200000009c8446ad53f79a6f97ba7fab3c2345332ebaf37459b1176c592a2cc2dbd2acba";

    #[test]
    fn services_are_read() {
        let found = pg_service_text("[prod]\nhost=db1.example,db2.example\nport=6432\ndbname=shop\nuser=app\nsslmode=require\n[sock]\nhost=/var/run/postgresql\n");
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].host.as_str(), found[0].port), ("prod", "db1.example", 6432));
        assert_eq!(found[0].tls, farfile_core::db::Tls::Require);
    }

    fn pg_service_text(text: &str) -> Vec<Found> {
        let dir = std::env::temp_dir().join(format!("farfile-pg-service-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pg_service.conf");
        std::fs::write(&path, text).unwrap();
        let found = pg_service(&path);
        let _ = std::fs::remove_dir_all(&dir);
        found
    }
}
