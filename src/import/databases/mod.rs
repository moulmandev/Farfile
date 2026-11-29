//! Database connections saved by the other clients (HeidiSQL, MySQL
//! Workbench, MongoDB Compass, DBeaver, Navicat…) and by the database tools
//! themselves (PostgreSQL's password and service files, MySQL's login and
//! option files).
//!
//! Each reader turns what its client stores into [`Found`]s; this module
//! makes them [`Candidate`]s, with the SSH server of a tunnel as one more
//! SSH connection the database is linked to once imported.

mod beekeeper;
mod compass;
mod datagrip;
mod dbeaver;
mod dbgate;
mod heidisql;
mod native;
mod navicat;
mod pgadmin;
mod robo3t;
mod sequel;
mod sqltools;
mod tableplus;
mod workbench;

use std::path::{Path, PathBuf};

use farfile_core::db::Tls;

use super::{Candidate, Source};
use crate::hosts::HostColor;
use crate::profiles::{Panes, Profile, Protocol};

/// A database connection as another client describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    /// Its folder, levels separated by `/`.
    pub group: String,
    pub protocol: Protocol,
    /// As seen from the SSH server when there is a tunnel.
    pub host: String,
    /// 0 for the default one.
    pub port: u16,
    pub user: String,
    pub password: Option<String>,
    /// The database to start in; MongoDB's authentication database.
    pub database: String,
    pub tls: Tls,
    /// MongoDB: a whole connection string, in place of the host and port.
    pub uri: String,
    pub color: Option<HostColor>,
    pub tunnel: Option<Tunnel>,
    /// Where the password is, when the client saved one out of reach.
    pub kept: Option<Kept>,
    pub note: Option<String>,
}

/// Where a password the client saved is kept, when it is not read here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// By the client itself: its own store, its master password…
    By(&'static str),
    /// In the Keychain of macOS, or the keyring of the system.
    Keychain,
}

impl Kept {
    fn note(self) -> String {
        match self {
            Self::By(client) => tr!("mot de passe gardé par {client} : à saisir à nouveau", client),
            Self::Keychain => tr!("mot de passe dans le trousseau du système : à saisir à nouveau").to_owned(),
        }
    }
}

/// The SSH server a database is reached through.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tunnel {
    pub host: String,
    /// 0 for 22.
    pub port: u16,
    pub user: String,
    pub password: Option<String>,
    pub key_path: String,
}

/// Where each client keeps its connections. [`Places::system`] is the real
/// thing; [`Places::in_dir`] reads fixtures instead.
#[derive(Default)]
pub struct Places {
    /// HeidiSQL and Navicat on Windows keep theirs in the registry.
    pub registry: bool,
    /// HeidiSQL's `settings.json` (its Linux and macOS builds) or
    /// `portable_settings.txt`.
    pub heidisql: Vec<PathBuf>,
    /// Folders holding Workbench's `connections.xml`.
    pub workbench: Vec<PathBuf>,
    /// Compass's folders of application data.
    pub compass: Vec<PathBuf>,
    /// DBeaver's `workspace6` folders.
    pub dbeaver: Vec<PathBuf>,
    /// pgAdmin's `pgadmin4.db`.
    pub pgadmin: Vec<PathBuf>,
    /// The folders of the JetBrains IDEs' settings, one folder per IDE and
    /// version in each (DataGrip and the others' database tool).
    pub jetbrains: Vec<PathBuf>,
    /// DataGrip's folder of projects.
    pub datagrip_projects: Option<PathBuf>,
    /// What `$USER_HOME$` stands for in JetBrains' files.
    pub home: Option<PathBuf>,
    /// TablePlus's `Data` folders (`settings` on Linux).
    pub tableplus: Vec<PathBuf>,
    /// Beekeeper Studio's folders of application data.
    pub beekeeper: Vec<PathBuf>,
    /// The home folder holding `.3T` (Robo 3T).
    pub robo3t: Option<PathBuf>,
    /// Folders holding DbGate's `connections.jsonl`.
    pub dbgate: Vec<PathBuf>,
    pub sequel: Vec<(Source, PathBuf)>,
    /// `settings.json` of VS Code and its kin (the SQLTools extension).
    pub vscode: Vec<PathBuf>,
    pub pgpass: Vec<PathBuf>,
    pub pg_service: Vec<PathBuf>,
    pub mylogin: Vec<PathBuf>,
    pub mycnf: Vec<PathBuf>,
}

impl Places {
    pub fn system() -> Self {
        let Some(home) = directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()) else {
            return Self::default();
        };
        let base = directories::BaseDirs::new();
        // Roaming on Windows, ~/.config on Linux, Application Support on macOS.
        let config = base.as_ref().map_or_else(|| home.join(".config"), |dirs| dirs.config_dir().to_path_buf());
        // The same, but ~/.local/share on Linux.
        let data = base.as_ref().map_or_else(|| home.join(".local/share"), |dirs| dirs.data_dir().to_path_buf());
        // Local instead of Roaming on Windows.
        let local = base.as_ref().map_or_else(|| data.clone(), |dirs| dirs.data_local_dir().to_path_buf());
        let (windows, mac) = (cfg!(windows), cfg!(target_os = "macos"));
        let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);

        let mut places = Self {
            registry: windows,
            ..Self::default()
        };
        if !windows {
            // HeidiSQL's Lazarus build: the configuration folder of Free Pascal.
            places.heidisql.push(home.join(".config/heidisql/settings.json"));
            if mac {
                places.heidisql.push(config.join("heidisql/settings.json"));
            }
        }
        places.workbench.push(if windows || mac {
            config.join("MySQL").join("Workbench")
        } else {
            home.join(".mysql/workbench")
        });
        for product in [
            "MongoDB Compass",
            "MongoDB Compass Readonly",
            "MongoDB Compass Isolated Edition",
            "MongoDB Compass Beta",
        ] {
            places.compass.push(config.join(product));
        }
        places.dbeaver.push(if mac {
            home.join("Library/DBeaverData/workspace6")
        } else {
            data.join("DBeaverData").join("workspace6")
        });
        places.pgadmin.push(if windows {
            config.join("pgAdmin").join("pgadmin4.db")
        } else {
            home.join(".pgadmin/pgadmin4.db")
        });
        places.jetbrains.push(config.join("JetBrains"));
        if !windows && !mac {
            places.jetbrains.push(home.join(".var/app/com.jetbrains.DataGrip/config/JetBrains"));
        }
        places.datagrip_projects = Some(home.join("DataGripProjects"));
        places.home = Some(home.clone());
        if windows {
            places.tableplus.push(local.join("com.tinyapp.TablePlus").join("Data"));
        } else if mac {
            places.tableplus.push(config.join("com.tinyapp.TablePlus/Data"));
            places.tableplus.push(config.join("com.tinyapp.TablePlus-setapp/Data"));
        } else {
            places.tableplus.push(home.join(".tableplus/settings"));
        }
        places.beekeeper.push(config.join("beekeeper-studio"));
        if mac {
            places.beekeeper.push(config.join("Beekeeper Studio"));
        } else if !windows {
            places.beekeeper.push(home.join(".var/app/io.beekeeperstudio.Studio/config/beekeeper-studio"));
            places.beekeeper.push(home.join("snap/beekeeper-studio/current/.config/beekeeper-studio"));
        }
        places.robo3t = Some(home.clone());
        places.dbgate.push(variable("WORKSPACE_DIR").unwrap_or_else(|| home.join(".dbgate")));
        if mac {
            places.sequel.push((
                Source::SequelAce,
                home.join("Library/Containers/com.sequel-ace.sequel-ace/Data/Library/Application Support/Sequel Ace/Data/Favorites.plist"),
            ));
            places.sequel.push((Source::SequelPro, config.join("Sequel Pro/Data/Favorites.plist")));
        }
        for editor in ["Code", "Code - Insiders", "VSCodium", "Cursor"] {
            places.vscode.push(config.join(editor).join("User").join("settings.json"));
        }
        let postgres = config.join("postgresql");
        places.pgpass.push(variable("PGPASSFILE").unwrap_or_else(|| {
            if windows { postgres.join("pgpass.conf") } else { home.join(".pgpass") }
        }));
        places.pg_service.push(variable("PGSERVICEFILE").unwrap_or_else(|| {
            if windows { postgres.join(".pg_service.conf") } else { home.join(".pg_service.conf") }
        }));
        places.mylogin.push(variable("MYSQL_TEST_LOGIN_FILE").unwrap_or_else(|| {
            if windows { config.join("MySQL").join(".mylogin.cnf") } else { home.join(".mylogin.cnf") }
        }));
        // Windows has no option file of the user's own.
        if !windows {
            places.mycnf.push(home.join(".my.cnf"));
        }
        places.heidisql.dedup();
        places
    }

    /// One folder of fixtures: `heidisql/portable_settings.txt`,
    /// `workbench/`, `compass/`, `dbeaver/`, `pgadmin4.db`, `jetbrains/`,
    /// `DataGripProjects/`, `tableplus/`, `beekeeper/`, `robo3t/` (a home
    /// folder), `dbgate/`, `sequel/Favorites.plist`, `vscode/settings.json`,
    /// `pgpass.conf`, `pg_service.conf`, `mylogin.cnf` and `my.cnf`.
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            registry: false,
            heidisql: vec![dir.join("heidisql/portable_settings.txt"), dir.join("heidisql/settings.json")],
            workbench: vec![dir.join("workbench")],
            compass: vec![dir.join("compass")],
            dbeaver: vec![dir.join("dbeaver")],
            pgadmin: vec![dir.join("pgadmin4.db")],
            jetbrains: vec![dir.join("jetbrains")],
            datagrip_projects: Some(dir.join("DataGripProjects")),
            home: Some(dir.to_path_buf()),
            tableplus: vec![dir.join("tableplus")],
            beekeeper: vec![dir.join("beekeeper")],
            robo3t: Some(dir.join("robo3t")),
            dbgate: vec![dir.join("dbgate")],
            sequel: vec![(Source::SequelAce, dir.join("sequel/Favorites.plist"))],
            vscode: vec![dir.join("vscode/settings.json")],
            pgpass: vec![dir.join("pgpass.conf")],
            pg_service: vec![dir.join("pg_service.conf")],
            mylogin: vec![dir.join("mylogin.cnf")],
            mycnf: vec![dir.join("my.cnf")],
        }
    }
}

/// Everything found, client by client.
pub fn scan(places: &Places) -> Vec<Candidate> {
    let mut found: Vec<(Source, Vec<Found>)> = Vec::new();
    if places.registry {
        found.push((Source::HeidiSql, heidisql::registry()));
    }
    for path in &places.heidisql {
        found.push((Source::HeidiSql, heidisql::file(path)));
    }
    for dir in &places.workbench {
        found.push((Source::Workbench, workbench::read(dir)));
    }
    for dir in &places.compass {
        found.push((Source::Compass, compass::read(dir)));
    }
    for dir in &places.dbeaver {
        found.push((Source::DBeaver, dbeaver::read(dir)));
    }
    if places.registry {
        found.push((Source::Navicat, navicat::registry()));
    }
    for path in &places.pgadmin {
        found.push((Source::PgAdmin, pgadmin::read(path)));
    }
    found.push((
        Source::DataGrip,
        datagrip::read(&places.jetbrains, places.datagrip_projects.as_deref(), places.home.as_deref()),
    ));
    for dir in &places.tableplus {
        found.push((Source::TablePlus, tableplus::read(dir)));
    }
    for dir in &places.beekeeper {
        found.push((Source::Beekeeper, beekeeper::read(dir)));
    }
    if let Some(home) = &places.robo3t {
        found.push((Source::Robo3T, robo3t::read(home)));
    }
    for dir in &places.dbgate {
        found.push((Source::DbGate, dbgate::read(dir)));
    }
    for (source, path) in &places.sequel {
        found.push((*source, sequel::read(path, *source)));
    }
    for path in &places.vscode {
        found.push((Source::SqlTools, sqltools::read(path)));
    }
    for path in &places.pg_service {
        found.push((Source::PgService, native::pg_service(path)));
    }
    for path in &places.mylogin {
        found.push((Source::MySqlLogin, native::mylogin(path)));
    }
    for path in &places.mycnf {
        found.push((Source::MySqlOptions, native::mycnf(path)));
    }

    // PostgreSQL's password file also gives the passwords the clients left
    // out (as libpq would, connecting), then its own connections.
    let passwords: Vec<native::PgPass> = places.pgpass.iter().flat_map(|path| native::pgpass(path)).collect();
    for (_, list) in &mut found {
        for connection in list.iter_mut().filter(|c| c.protocol == Protocol::Postgres && c.password.is_none()) {
            connection.password = native::pgpass_lookup(&passwords, connection);
        }
    }
    found.push((Source::PgPass, native::pgpass_connections(&passwords)));

    let mut tunnels = Vec::new();
    found
        .into_iter()
        .flat_map(|(source, list)| list.into_iter().map(move |connection| (source, connection)))
        .flat_map(|(source, connection)| candidates(source, connection, &mut tunnels))
        .collect()
}

/// The candidate of one connection, after the SSH server of its tunnel when
/// that one is not listed yet.
fn candidates(source: Source, found: Found, tunnels: &mut Vec<(String, u16, String)>) -> Vec<Candidate> {
    let mut profile = Profile {
        name: found.name.trim().to_owned(),
        protocol: found.protocol,
        endpoint: found.host.trim().to_owned(),
        port: if found.port == found.protocol.default_port() { 0 } else { found.port },
        user: found.user.trim().to_owned(),
        initial_path: found.database.trim().to_owned(),
        db_tls: found.tls,
        color: found.color,
        ..Profile::default()
    };
    let mut found = found;
    through_tunnel(&mut found);
    let mut secret = found.password.filter(|password| !password.is_empty());
    let kept = found.kept;
    if found.protocol == Protocol::Mongo && !found.uri.trim().is_empty() {
        // The password of a connection string goes with the other secrets.
        let (uri, user, password) = crate::database::split_uri(&found.uri);
        profile.db_uri = uri;
        if profile.user.is_empty() {
            profile.user = user.unwrap_or_default();
        }
        secret = secret.or(password.filter(|password| !password.is_empty()));
        profile.endpoint.clear();
        profile.port = 0;
    } else if profile.endpoint.is_empty() {
        return Vec::new();
    }

    let mut list = Vec::new();
    let mut jump = None;
    if let Some(tunnel) = found.tunnel.filter(|tunnel| !tunnel.host.trim().is_empty()) {
        let host = tunnel.host.trim().to_owned();
        let port = if tunnel.port == 0 { Protocol::Sftp.default_port() } else { tunnel.port };
        let user = match tunnel.user.trim() {
            "" => super::local_user(),
            user => user.to_owned(),
        };
        jump = Some(format!("{user}@{host}:{port}"));
        let key = (host.to_ascii_lowercase(), port, user.clone());
        if !tunnels.contains(&key) {
            tunnels.push(key);
            list.push(Candidate {
                source,
                group: found.group.clone(),
                profile: Profile {
                    name: host.clone(),
                    protocol: Protocol::Sftp,
                    endpoint: host,
                    port: if port == Protocol::Sftp.default_port() { 0 } else { port },
                    user,
                    key_path: tunnel.key_path.trim().to_owned(),
                    panes: Panes::Terminal,
                    ..Profile::default()
                },
                secret: tunnel.password.filter(|password| !password.is_empty()),
                note: Some(tr!("tunnel SSH de « {name} »", name = profile.title())),
                jump: None,
            });
        }
    }
    // Found elsewhere (`pgpass`), the password needs no note.
    let note = found.note.or_else(|| kept.filter(|_| secret.is_none()).map(Kept::note));
    list.push(Candidate {
        source,
        group: found.group,
        profile,
        secret,
        note,
        jump,
    });
    list
}

/// A MongoDB connection string goes as it is, never through a tunnel: one
/// server becomes its host and port, reached through the tunnel; several
/// (or `mongodb+srv`) cannot, and the tunnel is left out.
fn through_tunnel(found: &mut Found) {
    if found.protocol != Protocol::Mongo || found.uri.trim().is_empty() || found.tunnel.is_none() {
        return;
    }
    match Url::parse(&found.uri) {
        Some(url) if url.scheme == "mongodb" && url.hosts.len() == 1 => {
            (found.host, found.port) = url.host_port();
            if found.user.is_empty() {
                found.user.clone_from(&url.user);
            }
            if found.password.is_none() {
                found.password.clone_from(&url.password);
            }
            found.database = url.option("authSource").map_or_else(|| url.path.clone(), str::to_owned);
            if found.tls == Tls::default() {
                found.tls = mongo_tls(&url);
            }
            found.uri.clear();
        }
        _ => {
            found.tunnel = None;
            found.note = Some(tr!("tunnel SSH impossible avec cette chaîne de connexion : importée sans").to_owned());
        }
    }
}

/// The TLS options of a MongoDB connection string.
fn mongo_tls(url: &Url) -> Tls {
    let on = |name: &str| url.option(name).is_some_and(|value| value.eq_ignore_ascii_case("true"));
    if !on("tls") && !on("ssl") {
        return Tls::default();
    }
    if on("tlsInsecure") || on("tlsAllowInvalidCertificates") || on("tlsAllowInvalidHostnames") {
        Tls::Require
    } else {
        Tls::Verify
    }
}

// ---- What the readers share ----------------------------------------------

/// PostgreSQL's `sslmode`, which several clients take as it is.
fn libpq_tls(mode: &str) -> Tls {
    match mode.trim().to_ascii_lowercase().as_str() {
        "disable" => Tls::Off,
        "require" => Tls::Require,
        "verify-ca" | "verify-full" => Tls::Verify,
        _ => Tls::Prefer,
    }
}

/// A port written as text, 0 when it is not one.
fn port(text: &str) -> u16 {
    text.trim().parse().unwrap_or(0)
}

/// `~/` at the start of a path, for the home folder.
fn expand_home(path: &str) -> String {
    let path = path.trim();
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => directories::UserDirs::new()
            .map(|dirs| dirs.home_dir().join(rest).display().to_string())
            .unwrap_or_else(|| path.to_owned()),
        None => path.to_owned(),
    }
}

/// The parts of a connection address (`mysql://user:pass@host:port/db?a=b`,
/// also behind `jdbc:`).
#[derive(Debug, Default, PartialEq, Eq)]
struct Url {
    scheme: String,
    user: String,
    password: Option<String>,
    /// `host` or `host:port`, as written, one per server.
    hosts: Vec<String>,
    path: String,
    query: Vec<(String, String)>,
}

impl Url {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix("jdbc:").unwrap_or(text);
        let (scheme, rest) = text.split_once("://")?;
        let (authority, tail) = match rest.find(['/', '?']) {
            Some(at) => rest.split_at(at),
            None => (rest, ""),
        };
        let (credentials, hosts) = match authority.rsplit_once('@') {
            Some((credentials, hosts)) => (Some(credentials), hosts),
            None => (None, authority),
        };
        let (user, password) = match credentials.map(|credentials| credentials.split_once(':')) {
            Some(Some((user, password))) => (user, Some(crate::database::percent_decode(password))),
            Some(None) => (credentials.unwrap_or_default(), None),
            None => ("", None),
        };
        let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
        Some(Self {
            scheme: scheme.to_ascii_lowercase(),
            user: crate::database::percent_decode(user),
            password,
            hosts: hosts.split(',').map(str::trim).filter(|host| !host.is_empty()).map(str::to_owned).collect(),
            path: crate::database::percent_decode(path.trim_start_matches('/')),
            query: query
                .split(['&', ';'])
                .filter_map(|pair| pair.split_once('='))
                .map(|(key, value)| (key.to_owned(), crate::database::percent_decode(value)))
                .collect(),
        })
    }

    fn option(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The first server's host and port (0 when none is written).
    fn host_port(&self) -> (String, u16) {
        split_host_port(self.hosts.first().map_or("", String::as_str))
    }
}

/// `host:port`, `[v6]:port` or `host`.
fn split_host_port(text: &str) -> (String, u16) {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('[')
        && let Some((host, after)) = rest.split_once(']')
    {
        return (host.to_owned(), port(after.trim_start_matches(':')));
    }
    match text.rsplit_once(':') {
        Some((host, digits)) if !host.contains(':') => (host.to_owned(), port(digits)),
        _ => (text.to_owned(), 0),
    }
}

fn read_text(path: &Path) -> Option<String> {
    super::read(path)
}

/// A SQLite file another application may have open, read from a copy of it
/// and of its write-ahead log: nothing of theirs is locked or touched. The
/// copy goes when this does.
struct SqliteCopy {
    connection: Option<rusqlite::Connection>,
    dir: PathBuf,
}

impl SqliteCopy {
    fn open(path: &Path) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("farfile-import-{}-{count}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        let mut copy = Self { connection: None, dir };
        let file = copy.dir.join("copy.db");
        std::fs::copy(path, &file).ok()?;
        let mut log = path.as_os_str().to_owned();
        log.push("-wal");
        // Without a log, the file alone.
        let _ = std::fs::copy(PathBuf::from(log), copy.dir.join("copy.db-wal"));
        copy.connection = rusqlite::Connection::open(&file).ok();
        copy.connection.is_some().then_some(copy)
    }

    fn connection(&self) -> &rusqlite::Connection {
        self.connection.as_ref().expect("opened")
    }

    /// The columns of `table`, to read only those this version has.
    fn columns(&self, table: &str) -> Vec<String> {
        let Ok(mut statement) = self.connection().prepare(&format!("PRAGMA table_info(\"{table}\")")) else {
            return Vec::new();
        };
        statement
            .query_map([], |row| row.get::<_, String>(1))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Every row of `table` as column → text (numbers as text, NULL left
    /// out).
    fn rows(&self, table: &str) -> Vec<std::collections::HashMap<String, String>> {
        let columns = self.columns(table);
        if columns.is_empty() {
            return Vec::new();
        }
        let list = columns.iter().map(|column| format!("\"{column}\"")).collect::<Vec<_>>().join(", ");
        let Ok(mut statement) = self.connection().prepare(&format!("SELECT {list} FROM \"{table}\"")) else {
            return Vec::new();
        };
        statement
            .query_map([], |row| {
                let mut values = std::collections::HashMap::new();
                for (index, column) in columns.iter().enumerate() {
                    use rusqlite::types::ValueRef;
                    let text = match row.get_ref(index)? {
                        ValueRef::Null | ValueRef::Blob(_) => continue,
                        ValueRef::Integer(number) => number.to_string(),
                        ValueRef::Real(number) => number.to_string(),
                        ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
                    };
                    values.insert(column.clone(), text);
                }
                Ok(values)
            })
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }
}

impl Drop for SqliteCopy {
    fn drop(&mut self) {
        self.connection.take();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_split() {
        let url = Url::parse("jdbc:postgresql://app:p%40ss@db.example:6432,db2.example/shop%20eu?sslmode=require&x").unwrap();
        assert_eq!(url.scheme, "postgresql");
        assert_eq!((url.user.as_str(), url.password.as_deref()), ("app", Some("p@ss")));
        assert_eq!(url.hosts, ["db.example:6432", "db2.example"]);
        assert_eq!((url.path.as_str(), url.option("SSLMODE")), ("shop eu", Some("require")));
        assert_eq!(url.host_port(), ("db.example".to_owned(), 6432));
        assert_eq!(Url::parse("mysql://h").unwrap().host_port(), ("h".to_owned(), 0));
        assert!(Url::parse("not an address").is_none());
        assert_eq!(split_host_port("[::1]:5433"), ("::1".to_owned(), 5433));
        assert_eq!(split_host_port("::1"), ("::1".to_owned(), 0));
        assert_eq!(libpq_tls("verify-full"), Tls::Verify);
        assert_eq!(libpq_tls(""), Tls::Prefer);
    }

    fn found(name: &str, host: &str, tunnel: Option<Tunnel>) -> Found {
        Found {
            name: name.to_owned(),
            protocol: Protocol::MySql,
            host: host.to_owned(),
            port: 3306,
            user: "app".to_owned(),
            password: Some("db secret".to_owned()),
            tunnel,
            ..Found::default()
        }
    }

    /// A tunnel becomes one SSH connection, listed once however many
    /// databases go through it, and the databases name it as their jump.
    #[test]
    fn tunnels_become_ssh_connections() {
        let bastion = Tunnel {
            host: "bastion.example".into(),
            port: 2222,
            user: "ops".into(),
            password: Some("ssh secret".into()),
            key_path: String::new(),
        };
        let mut tunnels = Vec::new();
        let first = candidates(Source::HeidiSql, found("Shop", "127.0.0.1", Some(bastion.clone())), &mut tunnels);
        assert_eq!(first.len(), 2);
        let (ssh, db) = (&first[0], &first[1]);
        assert_eq!(ssh.profile.protocol, Protocol::Sftp);
        assert_eq!((ssh.profile.host(), ssh.profile.port(), ssh.profile.user.as_str()), ("bastion.example", 2222, "ops"));
        assert_eq!(ssh.secret.as_deref(), Some("ssh secret"));
        assert!(ssh.note.as_deref().is_some_and(|note| note.contains("« Shop »")));
        assert_eq!(db.jump.as_deref(), Some("ops@bastion.example:2222"));
        assert_eq!((db.profile.port, db.profile.port()), (0, 3306), "the default port is left out");
        assert_eq!(db.secret.as_deref(), Some("db secret"));

        let second = candidates(Source::HeidiSql, found("Blog", "127.0.0.1", Some(bastion)), &mut tunnels);
        assert_eq!(second.len(), 1, "the SSH server is listed once");
        assert_eq!(second[0].jump.as_deref(), Some("ops@bastion.example:2222"));
        assert!(candidates(Source::HeidiSql, found("No host", " ", None), &mut tunnels).is_empty());
    }

    #[test]
    fn mongodb_through_a_tunnel_needs_a_single_server() {
        let tunnel = Tunnel {
            host: "bastion.example".into(),
            ..Tunnel::default()
        };
        let mut one = Found {
            protocol: Protocol::Mongo,
            uri: "mongodb://admin:pw@10.0.0.4:27018/shop?authSource=admin&tls=true".into(),
            tunnel: Some(tunnel.clone()),
            ..Found::default()
        };
        through_tunnel(&mut one);
        assert!(one.uri.is_empty() && one.tunnel.is_some());
        assert_eq!((one.host.as_str(), one.port, one.user.as_str()), ("10.0.0.4", 27018, "admin"));
        assert_eq!((one.password.as_deref(), one.database.as_str(), one.tls), (Some("pw"), "admin", Tls::Verify));

        let mut srv = Found {
            protocol: Protocol::Mongo,
            uri: "mongodb+srv://c.example.net/".into(),
            tunnel: Some(tunnel),
            ..Found::default()
        };
        through_tunnel(&mut srv);
        assert!(srv.tunnel.is_none() && !srv.uri.is_empty() && srv.note.is_some());
    }

    #[test]
    fn mongodb_connection_strings_keep_no_password() {
        let mut tunnels = Vec::new();
        let connection = Found {
            name: "Atlas".into(),
            protocol: Protocol::Mongo,
            uri: "mongodb+srv://app:s%3Acret@cluster0.example.net/?retryWrites=true".into(),
            ..Found::default()
        };
        let list = candidates(Source::Compass, connection, &mut tunnels);
        let profile = &list[0].profile;
        assert_eq!(profile.db_uri, "mongodb+srv://cluster0.example.net/?retryWrites=true");
        assert_eq!(profile.user, "app");
        assert_eq!(list[0].secret.as_deref(), Some("s:cret"));
    }
}
