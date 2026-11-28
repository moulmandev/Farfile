//! The phone's database client, without the bridge: how to reach a
//! synchronised MySQL/MariaDB, PostgreSQL or MongoDB connection (as the
//! desktop's `database::target` does), the sessions kept between calls,
//! and the SSH tunnel's key (checked as the dashboard checks a server's).
//!
//! A database connection names the SSH connection it is reached through in
//! `jump`: the engine opens the tunnel itself, logging in with that
//! connection's synchronised credentials (see [`crate::remote::ssh_target`]).
//!
//! Kept out of [`crate::api`], which flutter_rust_bridge turns into Dart.

// The failure crosses to Dart whole, as one struct the screens read; it is
// built once per failed call, so its size does not matter.
#![allow(clippy::result_large_err)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use farfile_core::db::{self, DbError, Kind, Target, Tls};
use farfile_core::doc::Items;
use farfile_core::items;
use farfile_core::ssh::HostKey;
use serde_json::Value;

use crate::dashboard::{self as board, Trusted};
use crate::local::provider;
use crate::remote::{self, Failed};

/// A session unused this long is closed.
pub const IDLE: Duration = Duration::from_secs(5 * 60);

/// Why something failed, for the screens to word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DbFailed {
    /// `unreachable`, `login`, `tls`, `host_key`, `ssh_login`, `tunnel`,
    /// `statement`, `refused`, `cancelled`, `missing`, `not_supported`,
    /// `tunnel_jump`, `tunnel_agent`, `tunnel_no_credentials`,
    /// `tunnel_missing`, `tunnel_not_supported` or `other`.
    pub kind: String,
    pub message: String,
    /// The server's code of a refused statement (`42P01`, `1146`…).
    pub code: String,
    /// Where in the statement, when the server says (1-based).
    pub position: Option<u32>,
    pub expected_key: String,
    pub seen_key: String,
}

impl DbFailed {
    pub fn of(kind: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            ..Self::default()
        }
    }

    pub fn from_db(error: &DbError) -> Self {
        let message = error.to_string();
        let mut failed = Self {
            message,
            ..Self::default()
        };
        failed.kind = match error {
            DbError::Unreachable(_) => "unreachable",
            DbError::AuthRefused(_) => "login",
            DbError::Tls(_) => "tls",
            DbError::HostKeyChanged { expected, seen } => {
                failed.expected_key = expected.clone();
                failed.seen_key = seen.clone();
                "host_key"
            }
            DbError::SshLoginRefused => "ssh_login",
            DbError::TunnelRefused(_) => "tunnel",
            DbError::Statement {
                code,
                message,
                position,
            } => {
                failed.code = code.clone();
                failed.message = message.clone();
                failed.position = *position;
                "statement"
            }
            DbError::Refused(_) => "refused",
            DbError::Cancelled => "cancelled",
            DbError::Other(_) => "other",
        }
        .to_owned();
        failed
    }

    /// A failure of the tunnel's SSH connection, before anything was sent.
    fn tunnel(failed: Failed) -> Self {
        let kind = match failed.kind.as_str() {
            kind @ ("jump" | "agent" | "no_credentials" | "missing" | "not_supported") => {
                format!("tunnel_{kind}")
            }
            other => other.to_owned(),
        };
        Self {
            kind,
            message: failed.message,
            expected_key: failed.expected_key,
            seen_key: failed.seen_key,
            ..Self::default()
        }
    }
}

impl From<Failed> for DbFailed {
    fn from(failed: Failed) -> Self {
        Self {
            kind: failed.kind,
            message: failed.message,
            expected_key: failed.expected_key,
            seen_key: failed.seen_key,
            ..Self::default()
        }
    }
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// The kind of database of a protocol, as the desktop names them.
pub fn kind_of(protocol: &str) -> Option<Kind> {
    match protocol {
        "mysql" => Some(Kind::MySql),
        "postgres" => Some(Kind::Postgres),
        "mongodb" => Some(Kind::Mongo),
        _ => None,
    }
}

/// `prefer` when absent, as the desktop leaves its default out.
pub fn tls_of(name: &str) -> Tls {
    match name {
        "off" => Tls::Off,
        "require" => Tls::Require,
        "verify" => Tls::Verify,
        _ => Tls::Prefer,
    }
}

/// The engine's target for the database connection `id`: its server
/// directly, or through the SSH connection it names, whose key is the one
/// this phone trusts, else the one the computer does, else learnt.
pub fn target(items: &Items, data_dir: &str, id: &str) -> Result<Target, DbFailed> {
    let profile = items
        .get(&format!("{}{id}", items::PROFILE))
        .ok_or_else(|| DbFailed::of("missing"))?;
    let kind = kind_of(text(profile, "protocol")).ok_or_else(|| DbFailed::of("not_supported"))?;
    let secret = items
        .get(&format!("{}{id}", items::SECRET))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let user = text(profile, "access_key").trim().to_owned();
    let database = text(profile, "initial_path").trim().to_owned();
    let tls = tls_of(text(profile, "db_tls"));
    let uri = text(profile, "db_uri").trim();
    // A connection string of its own goes as it is, never through a tunnel:
    // it names its own hosts.
    if kind == Kind::Mongo && !uri.is_empty() {
        return Ok(Target {
            kind: Some(kind),
            uri: with_credentials(uri, &user, &secret),
            user,
            password: secret,
            database,
            tls,
            ..Target::default()
        });
    }
    let port = profile
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .unwrap_or(0);
    let jump = text(profile, "jump").trim();
    let via = if jump.is_empty() {
        None
    } else {
        Some(remote::ssh_target(items, data_dir, jump).map_err(DbFailed::tunnel)?)
    };
    Ok(Target {
        kind: Some(kind),
        host: text(profile, "endpoint").trim().to_owned(),
        port,
        user,
        password: secret,
        database,
        tls,
        uri: String::new(),
        via,
    })
}

/// The SSH connection a database connection goes through, if any.
pub fn tunnel_of(items: &Items, id: &str) -> Option<String> {
    let profile = items.get(&format!("{}{id}", items::PROFILE))?;
    let jump = text(profile, "jump").trim();
    (!jump.is_empty()).then(|| jump.to_owned())
}

/// Connects, learning the tunnel's key the first time, and taking a new key
/// on its own when the computer already trusts it.
pub fn connect(items: &Items, data_dir: &str, mut target: Target) -> Result<db::Session, DbFailed> {
    let trusted = Trusted::new(data_dir);
    let learning = target
        .via
        .as_ref()
        .is_some_and(|via| via.host_key == HostKey::Learn);
    let session = match db::connect(&target, provider()) {
        Ok(session) => session,
        Err(DbError::HostKeyChanged { expected, seen }) => {
            let via = target.via.as_mut().expect("only a tunnel has a host key");
            let address = board::address(via);
            if board::computer_key(items, &address).as_deref() != Some(seen.as_str()) {
                return Err(DbFailed::from_db(&DbError::HostKeyChanged {
                    expected,
                    seen,
                }));
            }
            trusted
                .set(&address, &seen)
                .map_err(|error| DbFailed::from(Failed::from_error(&error)))?;
            via.host_key = HostKey::Expect(seen);
            db::connect(&target, provider()).map_err(|error| DbFailed::from_db(&error))?
        }
        Err(error) => return Err(DbFailed::from_db(&error)),
    };
    if learning {
        if let (Some(via), Some(print)) = (&target.via, session.host_key()) {
            trusted
                .set(&board::address(via), print)
                .map_err(|error| DbFailed::from(Failed::from_error(&error)))?;
        }
    }
    Ok(session)
}

struct Open {
    session: Arc<db::Session>,
    used: Instant,
}

fn sessions() -> &'static Mutex<HashMap<String, Open>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Open>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Closes the sessions unused for [`IDLE`].
fn close_idle() {
    lock(sessions()).retain(|_, open| open.used.elapsed() < IDLE);
}

/// The session of `id`, opened the first time.
pub fn session(code: &str, data_dir: &str, id: &str) -> Result<Arc<db::Session>, DbFailed> {
    close_idle();
    if let Some(open) = lock(sessions()).get_mut(id) {
        open.used = Instant::now();
        return Ok(open.session.clone());
    }
    let items = remote::items(code, data_dir)?;
    let target = target(&items, data_dir, id)?;
    let session = Arc::new(connect(&items, data_dir, target)?);
    lock(sessions()).insert(
        id.to_owned(),
        Open {
            session: session.clone(),
            used: Instant::now(),
        },
    );
    Ok(session)
}

/// Runs `work` on the session of `id`. A connection that broke is opened
/// again once when `again` (reading); the server's refusals stand, and
/// what writes is never sent twice.
pub fn run<T>(
    code: &str,
    data_dir: &str,
    id: &str,
    again: bool,
    work: impl Fn(&db::Session) -> db::Result<T>,
) -> Result<T, DbFailed> {
    for attempt in 0..2 {
        let session = session(code, data_dir, id)?;
        match work(&session) {
            Ok(value) => return Ok(value),
            Err(error) => {
                let broken = matches!(error, DbError::Unreachable(_) | DbError::Other(_));
                if broken {
                    close(Some(id));
                }
                if attempt == 0 && broken && again {
                    continue;
                }
                return Err(DbFailed::from_db(&error));
            }
        }
    }
    unreachable!("the loop returns on its second turn")
}

/// Stops the statement running on `id`'s session, if the server can.
pub fn cancel(id: &str) -> Result<(), DbFailed> {
    let session = lock(sessions()).get(id).map(|open| open.session.clone());
    match session {
        Some(session) => session.cancel().map_err(|error| DbFailed::from_db(&error)),
        None => Ok(()),
    }
}

/// Forgets the session of `id` (or all of them).
pub fn close(id: Option<&str>) {
    let mut all = lock(sessions());
    match id {
        Some(id) => {
            all.remove(id);
        }
        None => all.clear(),
    }
}

/// Trusts the key the tunnel's SSH server now shows, after the user saw
/// both: the next session expects it.
pub fn trust(code: &str, data_dir: &str, id: &str, fingerprint: &str) -> Result<(), DbFailed> {
    let items = remote::items(code, data_dir)?;
    let jump = tunnel_of(&items, id).ok_or_else(|| DbFailed::of("refused"))?;
    let via = remote::ssh_target(&items, data_dir, &jump).map_err(DbFailed::tunnel)?;
    Trusted::new(data_dir)
        .set(&board::address(&via), fingerprint.trim())
        .map_err(|error| DbFailed::from(Failed::from_error(&error)))?;
    close(Some(id));
    Ok(())
}

/// A MongoDB connection string with the user and password put in (the
/// desktop keeps the password out of it), unless it has some already.
pub fn with_credentials(uri: &str, user: &str, password: &str) -> String {
    let uri = uri.trim();
    let Some((scheme, rest)) = uri.split_once("://") else {
        return uri.to_owned();
    };
    if user.is_empty()
        || rest
            .split(['/', '?'])
            .next()
            .is_some_and(|authority| authority.contains('@'))
    {
        return uri.to_owned();
    }
    let credentials = if password.is_empty() {
        percent_encode(user)
    } else {
        format!("{}:{}", percent_encode(user), percent_encode(password))
    };
    format!("{scheme}://{credentials}@{rest}")
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn items(pairs: &[(&str, Value)]) -> Items {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    #[test]
    fn a_direct_connection_reads_as_the_desktop_writes_it() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().to_str().unwrap();
        let items = items(&[
            (
                "profile/pg",
                json!({"id": "pg", "protocol": "postgres", "endpoint": " db.example.com ",
                    "port": 6543, "access_key": "app", "initial_path": "shop", "db_tls": "require"}),
            ),
            ("secret/pg", json!("p@ss")),
        ]);
        let target = target(&items, data_dir, "pg").unwrap();
        assert_eq!(target.kind, Some(Kind::Postgres));
        assert_eq!(
            (target.host.as_str(), target.port, target.user.as_str()),
            ("db.example.com", 6543, "app")
        );
        assert_eq!(
            (target.password.as_str(), target.database.as_str()),
            ("p@ss", "shop")
        );
        assert_eq!(target.tls, Tls::Require);
        assert!(target.via.is_none());
    }

    #[test]
    fn a_tunnel_logs_in_with_the_ssh_connection() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().to_str().unwrap();
        let items = items(&[
            (
                "profile/my",
                json!({"id": "my", "protocol": "mysql", "endpoint": "mysql", "jump": "ssh"}),
            ),
            (
                "profile/ssh",
                json!({"id": "ssh", "protocol": "sftp", "endpoint": "lords.example.com",
                    "port": 2222, "access_key": "theo"}),
            ),
            ("secret/ssh", json!("sshpass")),
            ("knownhost/lords.example.com:2222", json!("SHA256:computer")),
        ]);
        let target = target(&items, data_dir, "my").unwrap();
        assert_eq!(target.tls, Tls::Prefer, "the desktop's default");
        let via = target.via.unwrap();
        assert_eq!(
            (via.host.as_str(), via.port, via.user.as_str()),
            ("lords.example.com", 2222, "theo")
        );
        assert_eq!(via.password, "sshpass");
        assert_eq!(via.host_key, HostKey::Expect("SHA256:computer".to_owned()));
    }

    #[test]
    fn a_tunnel_the_phone_cannot_open_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().to_str().unwrap();
        let items = items(&[
            (
                "profile/a",
                json!({"protocol": "postgres", "endpoint": "db", "jump": "agent"}),
            ),
            (
                "profile/agent",
                json!({"protocol": "sftp", "endpoint": "h", "auth": "agent"}),
            ),
            (
                "profile/b",
                json!({"protocol": "postgres", "endpoint": "db", "jump": "gone"}),
            ),
            ("profile/c", json!({"protocol": "ftp", "endpoint": "h"})),
        ]);
        assert_eq!(
            target(&items, data_dir, "a").unwrap_err().kind,
            "tunnel_agent"
        );
        assert_eq!(
            target(&items, data_dir, "b").unwrap_err().kind,
            "tunnel_missing"
        );
        assert_eq!(
            target(&items, data_dir, "c").unwrap_err().kind,
            "not_supported"
        );
        assert_eq!(target(&items, data_dir, "z").unwrap_err().kind, "missing");
    }

    #[test]
    fn a_mongodb_connection_string_gets_its_password_and_no_tunnel() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().to_str().unwrap();
        let items = items(&[
            (
                "profile/m",
                json!({"protocol": "mongodb", "access_key": "app", "jump": "ssh",
                    "db_uri": "mongodb+srv://cluster0.example.net/shop?retryWrites=true"}),
            ),
            ("secret/m", json!("p@ss:w")),
        ]);
        let target = target(&items, data_dir, "m").unwrap();
        assert_eq!(
            target.uri,
            "mongodb+srv://app:p%40ss%3Aw@cluster0.example.net/shop?retryWrites=true"
        );
        assert!(target.via.is_none());
        assert_eq!(
            with_credentials("mongodb://u:x@h/", "app", "y"),
            "mongodb://u:x@h/",
            "credentials already there stay"
        );
    }

    #[test]
    fn engine_failures_keep_their_details() {
        let failed = DbFailed::from_db(&DbError::Statement {
            code: "42P01".to_owned(),
            message: "relation \"nope\" does not exist".to_owned(),
            position: Some(15),
        });
        assert_eq!(
            (failed.kind.as_str(), failed.code.as_str(), failed.position),
            ("statement", "42P01", Some(15))
        );
        assert_eq!(failed.message, "relation \"nope\" does not exist");
        let key = DbFailed::from_db(&DbError::HostKeyChanged {
            expected: "SHA256:a".to_owned(),
            seen: "SHA256:b".to_owned(),
        });
        assert_eq!(
            (key.kind.as_str(), key.seen_key.as_str()),
            ("host_key", "SHA256:b")
        );
        assert_eq!(
            DbFailed::from_db(&DbError::AuthRefused(String::new())).kind,
            "login"
        );
    }
}
