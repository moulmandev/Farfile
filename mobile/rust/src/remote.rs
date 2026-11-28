//! The phone's files and terminals, without the bridge: how to reach a
//! synchronised S3, SFTP or FTP connection (credentials as the dashboard
//! finds them, see [`crate::dashboard::reach`]), one open connection per
//! server for browsing, transfers on connections of their own that can be
//! cancelled, and the terminals running.
//!
//! Kept out of [`crate::api`], which flutter_rust_bridge turns into Dart.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use farfile_core::doc::Items;
use farfile_core::files::{self, Remote, Spec};
use farfile_core::items;
use farfile_core::ssh::{self, HostKey, SshError};
use farfile_core::terminal::Terminal;
use serde_json::Value;

use crate::dashboard::{self as board, Reach, Trusted};
use crate::local::{open, provider, Local, USER_AGENT};

/// Why something failed, for the screens to word: a kind, the details,
/// and both keys when a server's key changed.
#[derive(Clone, Debug, Default)]
pub struct Failed {
    /// `host_key`, `login`, `unreachable`, `not_found`, `denied`,
    /// `cancelled`, `jump`, `agent`, `no_credentials`, `not_supported`,
    /// `missing` or `other`.
    pub kind: String,
    pub message: String,
    pub expected_key: String,
    pub seen_key: String,
}

impl Failed {
    pub fn of(kind: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            ..Self::default()
        }
    }

    pub fn from_error(error: &anyhow::Error) -> Self {
        let message = format!("{error:#}");
        if let Some(problem) = error.downcast_ref::<files::Error>() {
            let kind = match problem {
                files::Error::Cancelled => "cancelled",
                files::Error::NotFound(_) => "not_found",
                files::Error::Denied(_) => "denied",
                files::Error::LoginRefused => "login",
            };
            return Self {
                kind: kind.to_owned(),
                message,
                ..Self::default()
            };
        }
        let (kind, keys) = board::kind_of(error);
        let (expected_key, seen_key) = keys.unwrap_or_default();
        let lower = message.to_lowercase();
        let kind = if kind == "other"
            && [
                "server not found",
                "no connection",
                "does not answer",
                "dns",
                "connection refused",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
        {
            "unreachable"
        } else {
            kind
        };
        Self {
            kind: kind.to_owned(),
            message,
            expected_key,
            seen_key,
        }
    }
}

impl From<anyhow::Error> for Failed {
    fn from(error: anyhow::Error) -> Self {
        Self::from_error(&error)
    }
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// The synchronised items of the pairing.
pub fn items(code: &str, data_dir: &str) -> Result<Items, Failed> {
    let (_, key) = open(code)?;
    Ok(Local::new(data_dir, key).load_items()?)
}

/// What a connection is: `s3`, `sftp`, `ftp`, or none when unknown here.
pub fn protocol(items: &Items, id: &str) -> Option<String> {
    let profile = items.get(&format!("{}{id}", items::PROFILE))?;
    Some(value_or(text(profile, "protocol"), "s3").to_owned())
}

fn value_or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() {
        default
    } else {
        value
    }
}

/// Where a connection opens: the folder it names, else none (the
/// server's home).
pub fn start_path(items: &Items, id: &str) -> String {
    items
        .get(&format!("{}{id}", items::PROFILE))
        .map(|profile| text(profile, "initial_path").trim().to_owned())
        .unwrap_or_default()
}

/// How to reach the connection `id`, the SSH host key expected included.
pub fn spec(items: &Items, data_dir: &str, id: &str) -> Result<Spec, Failed> {
    let profile = items
        .get(&format!("{}{id}", items::PROFILE))
        .ok_or_else(|| Failed::of("missing"))?;
    let secret = items
        .get(&format!("{}{id}", items::SECRET))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let port = profile
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .unwrap_or(0);
    match value_or(text(profile, "protocol"), "s3") {
        "s3" => Ok(Spec::S3 {
            endpoint: text(profile, "endpoint").to_owned(),
            region: text(profile, "region").to_owned(),
            access_key: text(profile, "access_key").to_owned(),
            secret_key: secret,
            path_style: profile
                .get("path_style")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }),
        "ftp" => Ok(Spec::Ftp {
            host: text(profile, "endpoint").to_owned(),
            port,
            user: text(profile, "access_key").to_owned(),
            password: secret,
            tls: profile.get("tls").and_then(Value::as_bool).unwrap_or(false),
        }),
        "sftp" => Ok(Spec::Sftp(ssh_target(items, data_dir, id)?)),
        _ => Err(Failed::of("not_supported")),
    }
}

/// The SSH login of a connection, with the key expected of the server: the
/// one this phone trusts, else the one the computer does, else learnt.
pub fn ssh_target(items: &Items, data_dir: &str, id: &str) -> Result<ssh::Target, Failed> {
    let mut target = match board::reach(items, id) {
        Some(Reach::Login(target)) => target,
        Some(Reach::Jump) => return Err(Failed::of("jump")),
        Some(Reach::AgentOnly) => return Err(Failed::of("agent")),
        Some(Reach::NoCredentials) => return Err(Failed::of("no_credentials")),
        Some(Reach::NotSsh) => return Err(Failed::of("not_supported")),
        None => return Err(Failed::of("missing")),
    };
    let trusted = Trusted::new(data_dir);
    target.host_key = match board::expected_key(items, &trusted, &board::address(&target)) {
        Some(print) => HostKey::Expect(print),
        None => HostKey::Learn,
    };
    Ok(target)
}

/// Logs in to an SSH server with `connect`, learning its key the first
/// time, and taking a new key on its own when the computer already trusts
/// it (the server was reinstalled, and the computer told the user).
pub fn with_trust<T>(
    items: &Items,
    data_dir: &str,
    mut target: ssh::Target,
    connect: impl Fn(&ssh::Target) -> anyhow::Result<T>,
    host_key: impl Fn(&T) -> String,
) -> Result<T, Failed> {
    let trusted = Trusted::new(data_dir);
    let address = board::address(&target);
    let learning = target.host_key == HostKey::Learn;
    let connected = match connect(&target) {
        Ok(connected) => connected,
        Err(error) => {
            let seen = match error.downcast_ref::<SshError>() {
                Some(SshError::HostKeyChanged { seen, .. }) => Some(seen.clone()),
                _ => None,
            };
            match seen {
                Some(seen)
                    if board::computer_key(items, &address).as_deref() == Some(seen.as_str()) =>
                {
                    trusted.set(&address, &seen)?;
                    target.host_key = HostKey::Expect(seen);
                    connect(&target)?
                }
                _ => return Err(Failed::from_error(&error)),
            }
        }
    };
    if learning {
        let print = host_key(&connected);
        if !print.is_empty() {
            trusted.set(&address, &print)?;
        }
    }
    Ok(connected)
}

/// Opens a connection to browse or transfer.
pub fn connect(items: &Items, data_dir: &str, id: &str) -> Result<Box<dyn Remote>, Failed> {
    match spec(items, data_dir, id)? {
        Spec::Sftp(target) => {
            let remote = with_trust(
                items,
                data_dir,
                target,
                files::sftp::SftpRemote::connect,
                |remote| remote.host_key().to_owned(),
            )?;
            Ok(Box::new(remote))
        }
        other => files::open(&other, provider(), USER_AGENT).map_err(Failed::from),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

type Shared = Arc<Mutex<Option<Box<dyn Remote>>>>;

/// The connection kept for browsing each server.
fn browsing() -> &'static Mutex<HashMap<String, Shared>> {
    static BROWSING: OnceLock<Mutex<HashMap<String, Shared>>> = OnceLock::new();
    BROWSING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Runs `work` on the browsing connection of `id`, opened the first time,
/// and once more on a new one when the kept one broke.
pub fn browse<T>(
    code: &str,
    data_dir: &str,
    id: &str,
    work: impl Fn(&mut dyn Remote) -> anyhow::Result<T>,
) -> Result<T, Failed> {
    let shared = lock(browsing()).entry(id.to_owned()).or_default().clone();
    let mut slot = lock(&shared);
    for attempt in 0..2 {
        if slot.is_none() {
            let items = items(code, data_dir)?;
            *slot = Some(connect(&items, data_dir, id)?);
        }
        let remote = slot.as_mut().expect("opened above");
        match work(remote.as_mut()) {
            Ok(value) => return Ok(value),
            Err(error) => {
                let failed = Failed::from_error(&error);
                // The server's own refusal stands; a broken connection is
                // opened again, once.
                let broken = matches!(failed.kind.as_str(), "other" | "unreachable")
                    && !error.chain().any(|cause| cause.is::<files::Error>());
                if attempt == 0 && broken {
                    *slot = None;
                    continue;
                }
                return Err(failed);
            }
        }
    }
    unreachable!("the loop returns on its second turn")
}

/// Forgets the browsing connection of `id` (or all of them).
pub fn close(id: Option<&str>) {
    let mut all = lock(browsing());
    match id {
        Some(id) => {
            all.remove(id);
        }
        None => all.clear(),
    }
}

/// The transfers under way, to cancel them.
fn transfers() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static TRANSFERS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    TRANSFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registers a transfer; its flag turns true when it is to stop.
pub fn start_transfer(transfer: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    lock(transfers()).insert(transfer.to_owned(), flag.clone());
    flag
}

pub fn end_transfer(transfer: &str) {
    lock(transfers()).remove(transfer);
}

pub fn cancel_transfer(transfer: &str) {
    if let Some(flag) = lock(transfers()).get(transfer) {
        flag.store(true, Ordering::Relaxed);
    }
}

/// The terminals open, by their id, and those still logging in: the shell
/// prints its banner before [`add_terminal`], and the screen answers it
/// with its size, which must not be lost.
#[derive(Default)]
struct Terminals {
    running: HashMap<String, Terminal>,
    starting: HashMap<String, Waiting>,
}

/// What was sent to a terminal still starting.
#[derive(Default)]
struct Waiting {
    size: Option<(u32, u32)>,
    input: Vec<u8>,
}

fn terminals() -> &'static Mutex<Terminals> {
    static TERMINALS: OnceLock<Mutex<Terminals>> = OnceLock::new();
    TERMINALS.get_or_init(|| Mutex::new(Terminals::default()))
}

/// A terminal is being opened: what is sent to it until [`add_terminal`]
/// is kept.
pub fn start_terminal(id: &str) {
    lock(terminals())
        .starting
        .insert(id.to_owned(), Waiting::default());
}

/// The terminal is open: it gets what was sent meanwhile. One closed or
/// ended in the meantime is let go.
pub fn add_terminal(id: String, terminal: Terminal) {
    let mut terminals = lock(terminals());
    let Some(waiting) = terminals.starting.remove(&id) else {
        terminal.close();
        return;
    };
    if let Some((cols, rows)) = waiting.size {
        terminal.resize(cols, rows);
    }
    if !waiting.input.is_empty() {
        terminal.write(&waiting.input);
    }
    terminals.running.insert(id, terminal);
}

pub fn write_terminal(id: &str, data: &[u8]) {
    let mut terminals = lock(terminals());
    if let Some(terminal) = terminals.running.get(id) {
        terminal.write(data);
    } else if let Some(waiting) = terminals.starting.get_mut(id) {
        waiting.input.extend_from_slice(data);
    }
}

pub fn resize_terminal(id: &str, cols: u32, rows: u32) {
    let mut terminals = lock(terminals());
    if let Some(terminal) = terminals.running.get(id) {
        terminal.resize(cols, rows);
    } else if let Some(waiting) = terminals.starting.get_mut(id) {
        waiting.size = Some((cols, rows));
    }
}

pub fn remove_terminal(id: &str) {
    let mut terminals = lock(terminals());
    terminals.starting.remove(id);
    if let Some(terminal) = terminals.running.remove(id) {
        terminal.close();
    }
}

/// Forgets a terminal that ended by itself, or never opened.
pub fn forget_terminal(id: &str) {
    let mut terminals = lock(terminals());
    terminals.starting.remove(id);
    terminals.running.remove(id);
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
    fn a_starting_terminal_keeps_its_size_and_keys() {
        let waiting = |id: &str| {
            lock(terminals())
                .starting
                .get(id)
                .map(|waiting| (waiting.size, waiting.input.clone()))
        };
        // Unknown: dropped.
        resize_terminal("t-unknown", 80, 24);
        write_terminal("t-unknown", b"ls");
        assert_eq!(waiting("t-unknown"), None);

        start_terminal("t-start");
        resize_terminal("t-start", 80, 24);
        resize_terminal("t-start", 51, 26);
        write_terminal("t-start", b"l");
        write_terminal("t-start", b"s\r");
        assert_eq!(waiting("t-start"), Some((Some((51, 26)), b"ls\r".to_vec())));

        // Closed or failed before it opened: forgotten.
        remove_terminal("t-start");
        assert_eq!(waiting("t-start"), None);
        start_terminal("t-fail");
        forget_terminal("t-fail");
        assert_eq!(waiting("t-fail"), None);
    }

    #[test]
    fn each_protocol_logs_in_with_what_came() {
        let dir = std::env::temp_dir().join(format!(
            "ffphone-spec-{}",
            farfile_core::doc::new_device_id()
        ));
        let data_dir = dir.to_str().unwrap();
        let items = items(&[
            (
                "profile/s3",
                json!({"protocol": "s3", "endpoint": "s3.eu-west-2.wasabisys.com", "access_key": "AK", "path_style": true, "initial_path": "/cdn.example.com/img"}),
            ),
            ("secret/s3", json!("SK")),
            (
                "profile/ftp",
                json!({"protocol": "ftp", "endpoint": "ftp.example.com", "port": 2121, "access_key": "theo", "tls": true}),
            ),
            ("secret/ftp", json!("pw")),
            (
                "profile/ssh",
                json!({"protocol": "sftp", "endpoint": "lords.example.com", "access_key": "theo"}),
            ),
            ("secret/ssh", json!("pw")),
            (
                "profile/jump",
                json!({"protocol": "sftp", "endpoint": "x", "access_key": "u", "jump": "ssh"}),
            ),
            (
                "profile/bare",
                json!({"protocol": "sftp", "endpoint": "x", "access_key": "u"}),
            ),
            ("knownhost/lords.example.com:22", json!("SHA256:computer")),
        ]);
        match spec(&items, data_dir, "s3").unwrap() {
            Spec::S3 {
                endpoint,
                access_key,
                secret_key,
                path_style,
                ..
            } => {
                assert_eq!(
                    (
                        endpoint.as_str(),
                        access_key.as_str(),
                        secret_key.as_str(),
                        path_style
                    ),
                    ("s3.eu-west-2.wasabisys.com", "AK", "SK", true)
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(start_path(&items, "s3"), "/cdn.example.com/img");
        match spec(&items, data_dir, "ftp").unwrap() {
            Spec::Ftp {
                port,
                user,
                password,
                tls,
                ..
            } => assert_eq!(
                (port, user.as_str(), password.as_str(), tls),
                (2121, "theo", "pw", true)
            ),
            other => panic!("{other:?}"),
        }
        match spec(&items, data_dir, "ssh").unwrap() {
            Spec::Sftp(target) => {
                assert_eq!(
                    (target.user.as_str(), target.password.as_str()),
                    ("theo", "pw")
                );
                assert_eq!(
                    target.host_key,
                    HostKey::Expect("SHA256:computer".to_owned()),
                    "the computer's key is expected"
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(spec(&items, data_dir, "jump").unwrap_err().kind, "jump");
        assert_eq!(
            spec(&items, data_dir, "bare").unwrap_err().kind,
            "no_credentials"
        );
        assert_eq!(
            spec(&items, data_dir, "nothing").unwrap_err().kind,
            "missing"
        );
        assert_eq!(protocol(&items, "ftp").as_deref(), Some("ftp"));
    }

    #[test]
    fn failures_are_told_apart() {
        let cancelled = Failed::from_error(&anyhow::Error::new(files::Error::Cancelled));
        assert_eq!(cancelled.kind, "cancelled");
        let denied = Failed::from_error(
            &anyhow::Error::new(files::Error::Denied("/x".to_owned())).context("AccessDenied"),
        );
        assert_eq!(denied.kind, "denied");
        let changed = Failed::from_error(&anyhow::Error::new(SshError::HostKeyChanged {
            expected: "SHA256:a".to_owned(),
            seen: "SHA256:b".to_owned(),
        }));
        assert_eq!(
            (
                changed.kind.as_str(),
                changed.expected_key.as_str(),
                changed.seen_key.as_str()
            ),
            ("host_key", "SHA256:a", "SHA256:b")
        );
        assert_eq!(
            Failed::from_error(&anyhow::anyhow!("server not found")).kind,
            "unreachable"
        );
    }
}
