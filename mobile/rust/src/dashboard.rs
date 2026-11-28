//! The phone's dashboard, without the bridge: how to log in to a watched
//! server with what the computer synchronised, the SSH sessions kept
//! between two readings, the host keys trusted on this phone, and the
//! thresholds of the alerts.
//!
//! Kept out of [`crate::api`], which flutter_rust_bridge turns into Dart.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use farfile_core::doc::Items;
use farfile_core::items;
use farfile_core::ssh::{self, HostKey, Session, SshError};
use farfile_core::stats::{self, Sample};
use serde::Deserialize;
use serde_json::Value;

/// A session unused this long is closed.
pub const IDLE: Duration = Duration::from_secs(60);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
/// The first reading of a server is taken twice, this far apart: the
/// processor and network figures compare two readings.
pub const FIRST_GAP: Duration = Duration::from_millis(1200);

/// How to reach a server, or why the phone cannot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Login(ssh::Target),
    /// Through a jump host: not from the phone yet.
    Jump,
    /// The computer's SSH agent only: there is none on a phone.
    AgentOnly,
    /// Not an SSH connection.
    NotSsh,
    /// Neither a password nor a key came with the settings.
    NoCredentials,
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// How to log in to the connection `id`, from the synchronised items. The
/// host key is left to [`expected_key`].
pub fn reach(items: &Items, id: &str) -> Option<Reach> {
    let profile = items.get(&format!("{}{id}", items::PROFILE))?;
    if !matches!(text(profile, "protocol"), "sftp") {
        return Some(Reach::NotSsh);
    }
    if !text(profile, "jump").trim().is_empty() {
        return Some(Reach::Jump);
    }
    let auth = text(profile, "auth");
    if auth == "agent" {
        return Some(Reach::AgentOnly);
    }
    let mut user = text(profile, "access_key").to_owned();
    let (mut password, mut private_key, mut passphrase) =
        (String::new(), String::new(), String::new());

    let identity = text(profile, "identity").trim();
    if !identity.is_empty() {
        // The keychain identity gives the user and the secrets.
        if let Some(found) = items.get(&format!("{}{identity}", items::IDENTITY)) {
            let name = text(found, "user").trim();
            if !name.is_empty() {
                user = name.to_owned();
            }
        }
        if let Some(secrets) = items.get(&format!("{}{identity}", items::IDENTITY_SECRET)) {
            password = text(secrets, "password").to_owned();
            passphrase = text(secrets, "passphrase").to_owned();
        }
        if let Some(file) = items.get(&format!("{}{identity}", items::IDENTITY_KEY_FILE)) {
            private_key = text(file, "content").to_owned();
        }
    } else {
        let secret = items
            .get(&format!("{}{id}", items::SECRET))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match items.get(&format!("{}{id}", items::KEY_FILE)) {
            // With a key file, the secret is its passphrase.
            Some(file) => {
                private_key = text(file, "content").to_owned();
                passphrase = secret;
            }
            None => password = secret,
        }
    }
    match auth {
        "password" => private_key.clear(),
        "key" => password.clear(),
        _ => {}
    }
    if password.is_empty() && private_key.trim().is_empty() {
        return Some(Reach::NoCredentials);
    }
    let port = profile
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .unwrap_or(0);
    Some(Reach::Login(ssh::Target {
        host: text(profile, "endpoint").trim().to_owned(),
        port,
        user: user.trim().to_owned(),
        password,
        private_key,
        passphrase,
        host_key: HostKey::Learn,
    }))
}

/// `host:port`, the name of a server's key here and in the items.
pub fn address(target: &ssh::Target) -> String {
    format!("{}:{}", target.host, target.port())
}

/// The keys trusted on this phone, by `host:port`: learnt on first use, or
/// accepted by the user when a key changed. Kept in `host-keys.json`.
pub struct Trusted {
    path: std::path::PathBuf,
}

impl Trusted {
    pub fn new(data_dir: &str) -> Self {
        Self {
            path: Path::new(data_dir).join("host-keys.json"),
        }
    }

    pub fn load(&self) -> BTreeMap<String, String> {
        std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn get(&self, address: &str) -> Option<String> {
        self.load().remove(address)
    }

    pub fn set(&self, address: &str, fingerprint: &str) -> Result<()> {
        let mut keys = self.load();
        keys.insert(address.to_owned(), fingerprint.to_owned());
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temporary = self.path.with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_vec_pretty(&keys)?)?;
        std::fs::rename(&temporary, &self.path).context("saving the trusted keys")
    }
}

/// The key expected of a server: the one this phone trusts, else the one
/// the computer trusts; None the first time (learnt, then kept).
pub fn expected_key(items: &Items, trusted: &Trusted, address: &str) -> Option<String> {
    trusted
        .get(address)
        .or_else(|| computer_key(items, address))
}

pub fn computer_key(items: &Items, address: &str) -> Option<String> {
    items
        .get(&format!("{}{address}", items::KNOWN_HOST))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|print| !print.trim().is_empty())
}

/// A session kept between readings, with the reading before.
pub struct Kept {
    pub session: Session,
    pub address: String,
    pub previous: Option<(Sample, Instant)>,
    pub used: Instant,
}

/// Where a server's session waits between readings.
pub type Slot = Arc<Mutex<Option<Kept>>>;

fn sessions() -> &'static Mutex<HashMap<String, Slot>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The slot of a server's session: one at a time reads a server, several
/// servers at once.
pub fn slot(id: &str) -> Slot {
    lock(sessions()).entry(id.to_owned()).or_default().clone()
}

/// Closes the sessions unused for [`IDLE`], or all of them.
pub fn close_idle(all: bool) {
    let slots: Vec<Slot> = lock(sessions()).values().cloned().collect();
    for slot in slots {
        // A slot being read is in use.
        let Ok(mut kept) = slot.try_lock() else {
            continue;
        };
        if kept
            .as_ref()
            .is_some_and(|kept| all || kept.used.elapsed() > IDLE)
        {
            *kept = None;
        }
    }
}

/// What reading a server found, before the bridge's own types.
pub struct Reading {
    /// The fingerprint of the server's key.
    pub host_key: String,
    pub sample: Sample,
    pub cpu: Option<f32>,
    pub network: Option<(f64, f64)>,
}

/// Reads a server, keeping the session in `slot` for the next time. A
/// fresh session reads twice, [`FIRST_GAP`] apart, for the processor and
/// network figures.
pub fn read(slot: &Mutex<Option<Kept>>, target: &ssh::Target) -> Result<Reading> {
    let mut kept = lock(slot);
    let address = address(target);
    if kept.as_ref().is_some_and(|kept| kept.address != address) {
        *kept = None;
    }
    if kept.is_none() {
        let session = ssh::connect(target, CONNECT_TIMEOUT)?;
        let first = stats::parse(&session.exec(stats::COMMAND, COMMAND_TIMEOUT)?);
        *kept = Some(Kept {
            session,
            address,
            previous: Some((first, Instant::now())),
            used: Instant::now(),
        });
        std::thread::sleep(FIRST_GAP);
    }
    let entry = kept.as_mut().expect("opened above");
    let output = match entry.session.exec(stats::COMMAND, COMMAND_TIMEOUT) {
        Ok(output) => output,
        Err(error) => {
            // The connection broke: the next reading opens another.
            *kept = None;
            return Err(error);
        }
    };
    let now = Instant::now();
    let sample = stats::parse(&output);
    let (cpu, network) = match &entry.previous {
        Some((before, at)) => (
            before
                .cpu
                .zip(sample.cpu)
                .and_then(|(old, new)| stats::cpu_usage(old, new)),
            before.traffic.zip(sample.traffic).and_then(|(old, new)| {
                stats::rates(old, new, now.duration_since(*at).as_secs_f64())
            }),
        ),
        None => (None, None),
    };
    entry.previous = Some((sample.clone(), now));
    entry.used = now;
    Ok(Reading {
        host_key: entry.session.host_key().to_owned(),
        sample,
        cpu,
        network,
    })
}

/// The kind of a failure, for the screen to word: `host_key`, `login`,
/// `unreachable` or `other`.
pub fn kind_of(error: &anyhow::Error) -> (&'static str, Option<(String, String)>) {
    match error.downcast_ref::<SshError>() {
        Some(SshError::HostKeyChanged { expected, seen }) => {
            ("host_key", Some((expected.clone(), seen.clone())))
        }
        Some(SshError::LoginRefused) => ("login", None),
        Some(SshError::Unreachable(_)) => ("unreachable", None),
        None => {
            let text = format!("{error:#}").to_lowercase();
            if text.contains("connection refused")
                || text.contains("timed out")
                || text.contains("no route")
            {
                ("unreachable", None)
            } else {
                ("other", None)
            }
        }
    }
}

/// When a figure is worth an alert: the desktop's thresholds, as they
/// travel (`monitor` item: `rules`, and `overrides` by connection).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Threshold {
    pub enabled: bool,
    pub warning: f32,
    pub critical: f32,
}

impl Threshold {
    const fn new(enabled: bool, warning: f32, critical: f32) -> Self {
        Self {
            enabled,
            warning,
            critical,
        }
    }

    /// `ok`, `warning` or `critical`; `off` when not watched. The phone
    /// shows a moment, so there is no margin nor duration as on the
    /// desktop.
    pub fn level(&self, value: f32) -> &'static str {
        if !self.enabled {
            return "off";
        }
        if value >= self.critical.max(self.warning) {
            "critical"
        } else if value >= self.warning {
            "warning"
        } else {
            "ok"
        }
    }
}

impl Default for Threshold {
    fn default() -> Self {
        Self::new(true, 85.0, 95.0)
    }
}

/// The desktop's defaults, for a field the item leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub disk: Threshold,
    pub memory: Threshold,
    pub cpu: Threshold,
    pub swap: Threshold,
    pub load: Threshold,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            disk: Threshold::new(true, 85.0, 95.0),
            memory: Threshold::new(true, 85.0, 95.0),
            cpu: Threshold::new(true, 85.0, 95.0),
            swap: Threshold::new(false, 85.0, 95.0),
            load: Threshold::new(true, 2.0, 4.0),
        }
    }
}

/// The thresholds of a server: its own, else everyone's.
pub fn rules_for(items: &Items, id: &str) -> Rules {
    let Some(monitor) = items.get(items::MONITOR) else {
        return Rules::default();
    };
    let own = monitor
        .get("overrides")
        .and_then(|overrides| overrides.get(id));
    own.or_else(|| monitor.get("rules"))
        .and_then(|rules| serde_json::from_value(rules.clone()).ok())
        .unwrap_or_default()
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
    fn a_password_a_key_or_an_identity() {
        let profile = json!({"protocol": "sftp", "endpoint": "lords.example.com", "port": 2222, "access_key": "theo"});
        let Some(Reach::Login(target)) = reach(
            &items(&[("profile/p1", profile.clone()), ("secret/p1", json!("pw"))]),
            "p1",
        ) else {
            panic!("a password login");
        };
        assert_eq!(
            (target.user.as_str(), target.password.as_str(), target.port),
            ("theo", "pw", 2222)
        );
        assert_eq!(address(&target), "lords.example.com:2222");

        let with_key = items(&[
            ("profile/p1", profile.clone()),
            ("secret/p1", json!("phrase")),
            (
                "keyfile/p1",
                json!({"name": "id_ed25519", "content": "-----BEGIN OPENSSH PRIVATE KEY-----"}),
            ),
        ]);
        let Some(Reach::Login(target)) = reach(&with_key, "p1") else {
            panic!()
        };
        assert_eq!(
            (target.password.as_str(), target.passphrase.as_str()),
            ("", "phrase")
        );
        assert!(target.private_key.starts_with("-----BEGIN"));

        let mut by_identity = profile.clone();
        by_identity["identity"] = json!("id-1");
        let with_identity = items(&[
            ("profile/p1", by_identity),
            ("identity/id-1", json!({"id": "id-1", "user": "deploy"})),
            ("identity-secret/id-1", json!({"password": "secret"})),
        ]);
        let Some(Reach::Login(target)) = reach(&with_identity, "p1") else {
            panic!()
        };
        assert_eq!(
            (target.user.as_str(), target.password.as_str()),
            ("deploy", "secret")
        );
    }

    #[test]
    fn what_the_phone_cannot_reach_says_why() {
        let mut jump = json!({"protocol": "sftp", "endpoint": "h", "jump": "bastion"});
        assert_eq!(
            reach(&items(&[("profile/p1", jump.clone())]), "p1"),
            Some(Reach::Jump)
        );
        jump["jump"] = json!("");
        jump["auth"] = json!("agent");
        assert_eq!(
            reach(&items(&[("profile/p1", jump.clone())]), "p1"),
            Some(Reach::AgentOnly)
        );
        jump["auth"] = json!("auto");
        assert_eq!(
            reach(&items(&[("profile/p1", jump)]), "p1"),
            Some(Reach::NoCredentials)
        );
        assert_eq!(
            reach(&items(&[("profile/p1", json!({"protocol": "s3"}))]), "p1"),
            Some(Reach::NotSsh)
        );
        assert_eq!(reach(&Items::new(), "p1"), None);
    }

    #[test]
    fn thresholds_follow_the_desktop() {
        let none = Items::new();
        let rules = rules_for(&none, "p1");
        assert_eq!(
            (
                rules.disk.level(84.0),
                rules.disk.level(85.0),
                rules.disk.level(99.0)
            ),
            ("ok", "warning", "critical")
        );
        assert_eq!(rules.swap.level(99.0), "off");
        assert_eq!(rules.load.level(2.5), "warning");

        let set = items(&[(
            "monitor",
            json!({"watched": ["p1"], "rules": {"disk": {"enabled": true, "warning": 50.0, "critical": 60.0, "minutes": 0}},
                   "overrides": {"p2": {"cpu": {"enabled": false}}}}),
        )]);
        assert_eq!(rules_for(&set, "p1").disk.level(55.0), "warning");
        assert_eq!(
            rules_for(&set, "p1").memory,
            Threshold::default(),
            "fields left out keep their default"
        );
        assert_eq!(rules_for(&set, "p2").cpu.level(99.0), "off");
        assert_eq!(
            rules_for(&set, "p2").disk.level(55.0),
            "ok",
            "its own thresholds, not everyone's"
        );
    }

    #[test]
    fn keys_trusted_here_come_before_the_computers() {
        let dir = tempfile::tempdir().unwrap();
        let trusted = Trusted::new(dir.path().to_str().unwrap());
        let known = items(&[("knownhost/h:22", json!("SHA256:pc"))]);
        assert_eq!(
            expected_key(&known, &trusted, "h:22").as_deref(),
            Some("SHA256:pc")
        );
        assert_eq!(expected_key(&known, &trusted, "other:22"), None);
        trusted.set("h:22", "SHA256:phone").unwrap();
        assert_eq!(
            expected_key(&known, &trusted, "h:22").as_deref(),
            Some("SHA256:phone")
        );
    }
}
