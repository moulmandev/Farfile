//! Synchronising the connections and settings with the user's other
//! devices (another computer, the phone app), and sending the alerts of the
//! dashboard to phones ([`phone`]).
//!
//! The file, its encryption and the merge are `farfile-core`'s (`core/` in
//! the repository); this is the desktop's side: what it synchronises, and a
//! thread that does each round away from the window.
//!
//! What travels: the connections (every field), their passwords and secret
//! keys, their private key files, the identities of the SSH keychain with
//! their secrets and key files, the keys of the servers this computer
//! trusts (as fingerprints, for the phones), the folders of the list, and
//! the watched servers with the thresholds of their alerts (see [`keys`]
//! for how key files and host keys are kept).
//!
//! The file lives in a bucket (S3) or in a folder of an SFTP server; for
//! SFTP, the pairing holds the password or the private key that logs in,
//! and the fingerprint of the server's key.
//!
//! The pairing (where the file lives, with the credentials to reach it, the
//! key, the ntfy server) is a secret: it is kept in the system's credential
//! store, like the passwords. What this computer last agreed on with the
//! file is kept next to the preferences (`sync-state.json`: hashes and
//! dates, nothing secret).

pub mod keys;
pub mod phone;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use farfile_core::crypto::SyncKey;
use farfile_core::doc::{self, Device, Items, State};
use farfile_core::items as names;
use farfile_core::pairing::{Pairing, PushSpec};
use farfile_core::store::{Problem, Store, StoreSpec};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dev;
use crate::monitor::alerts::Rules;
use crate::profiles::{self, Profile, Protocol};
use crate::ssh_auth::keychain::{self, Identity, Secret};

pub const USER_AGENT: &str = concat!("Farfile/", env!("CARGO_PKG_VERSION"));
/// Where the credential store keeps the pairing.
const PAIRING_SECRET: &str = "farfile-sync-pairing";
const STATE_FILE: &str = "sync-state.json";
/// The folder offered for the file: in the bucket, or from the home of
/// the SFTP account.
pub const DEFAULT_PREFIX: &str = "farfile";
/// Between two rounds when nothing changed here.
pub const EVERY: Duration = Duration::from_secs(60);
/// After a change here, so that a few in a row go in one round.
pub const AFTER_CHANGE: Duration = Duration::from_secs(3);

/// The preferences of the synchronisation, kept with the others.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    /// Set up, and on: the pairing is in the credential store.
    pub enabled: bool,
    /// The dashboard's alerts also go to the phones (through ntfy).
    pub phone_alerts: bool,
    /// What the other devices call this computer; empty for its own name.
    pub device_name: String,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            phone_alerts: true,
            device_name: String::new(),
        }
    }
}

impl SyncSettings {
    pub fn name(&self) -> String {
        match self.device_name.trim() {
            "" => computer_name(),
            name => name.to_owned(),
        }
    }
}

/// This computer's name, as the system says it.
pub fn computer_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.trim().is_empty()))
        .unwrap_or_else(|| crate::APP_NAME.to_owned())
}

pub fn platform() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "macos",
        _ => "linux",
    }
}

/// The TLS code of the build, as for S3 and the updates.
pub fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// A pairing for a new set-up: the file in this bucket, a new key.
pub fn create(profile: &Profile, secret: &str, bucket: &str, prefix: &str, ntfy: Option<&str>) -> Result<Pairing> {
    if profile.protocol != Protocol::S3 {
        return Err(anyhow!(tr!("choisissez une connexion S3")));
    }
    let bucket = bucket.trim().trim_matches('/');
    if bucket.is_empty() || bucket.contains('/') {
        return Err(anyhow!(tr!("indiquez un bucket")));
    }
    let key = SyncKey::generate().map_err(|error| anyhow!("{error}"))?;
    let store = StoreSpec::S3 {
        endpoint: profile.endpoint.clone(),
        region: profile.region.clone(),
        bucket: bucket.to_owned(),
        prefix: prefix.trim().trim_matches('/').to_owned(),
        access_key: profile.user.clone(),
        secret_key: secret.to_owned(),
        path_style: profile.path_style,
    };
    let push = ntfy.map(|server| PushSpec {
        server: server.trim().to_owned(),
    });
    Ok(Pairing::new(computer_name(), store, &key, push))
}

/// How an SFTP connection logs in, as a pairing can carry it: a password,
/// or a private key with its passphrase. Never an agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SftpLogin {
    pub user: String,
    pub password: String,
    pub private_key: String,
    pub passphrase: String,
}

/// A pairing for a new set-up: the file in a folder of this SFTP server, a
/// new key. `host_key` is the fingerprint this computer trusts for it;
/// empty, the first round learns it (see `Report::Done`).
pub fn create_sftp(
    profile: &Profile,
    login: &SftpLogin,
    folder: &str,
    host_key: &str,
    ntfy: Option<&str>,
) -> Result<Pairing> {
    if profile.protocol != Protocol::Sftp {
        return Err(anyhow!(tr!("choisissez une connexion S3 ou SFTP")));
    }
    if login.private_key.trim().is_empty() && login.password.is_empty() {
        return Err(anyhow!(tr!(
            "cette connexion ne se connecte que par l'agent SSH : un téléphone ne peut pas s'en servir. \
             Enregistrez son mot de passe ou sa clé privée"
        )));
    }
    let folder = folder.trim().trim_end_matches('/');
    let key = SyncKey::generate().map_err(|error| anyhow!("{error}"))?;
    let store = StoreSpec::Sftp {
        host: profile.host().to_owned(),
        port: profile.port(),
        user: login.user.clone(),
        password: store_password(login),
        private_key: login.private_key.clone(),
        host_key: host_key.trim().to_owned(),
        path: if folder.is_empty() { DEFAULT_PREFIX.to_owned() } else { folder.to_owned() },
    };
    let push = ntfy.map(|server| PushSpec {
        server: server.trim().to_owned(),
    });
    Ok(Pairing::new(computer_name(), store, &key, push))
}

/// What the `password` of an SFTP store holds for `login`: with a key, its
/// passphrase (see `farfile_core::store`).
fn store_password(login: &SftpLogin) -> String {
    if login.private_key.trim().is_empty() { login.password.clone() } else { login.passphrase.clone() }
}

/// Puts `login` in place of the one an SFTP pairing logs in with, keeping
/// its server, folder and key. Returns whether anything changed.
pub fn refresh_sftp_login(pairing: &mut Pairing, login: &SftpLogin) -> bool {
    let StoreSpec::Sftp {
        user,
        password,
        private_key,
        ..
    } = &mut pairing.store
    else {
        return false;
    };
    let fresh = (login.user.clone(), store_password(login), login.private_key.clone());
    if (user.clone(), password.clone(), private_key.clone()) == fresh {
        return false;
    }
    (*user, *password, *private_key) = fresh;
    true
}

/// `user@host`, with the port when it is not SSH's.
fn login_address(store: &StoreSpec) -> String {
    match store {
        StoreSpec::Sftp { host, port, user, .. } => match port {
            0 | 22 => format!("{user}@{host}"),
            port => format!("{user}@{host}:{port}"),
        },
        other => other.describe(),
    }
}

/// Whether the server of the store turned down the login the pairing holds
/// (rather than being out of reach, say).
fn login_refused(error: &anyhow::Error) -> bool {
    use farfile_core::ssh::SshError;
    error
        .chain()
        .any(|cause| matches!(cause.downcast_ref::<SshError>(), Some(SshError::LoginRefused)))
}

/// The pairing kept, if any. A script run gets its own from
/// `S3V_DEV_SYNC` (a pairing code) and never reads the user's.
pub fn load_pairing() -> Option<Pairing> {
    let code = if dev::active() {
        dev_pairing().or_else(|| std::env::var("S3V_DEV_SYNC").ok())
    } else {
        profiles::secret(PAIRING_SECRET).ok()
    }?;
    Pairing::decode(&code).ok()
}

pub fn save_pairing(pairing: &Pairing) -> Result<()> {
    let code = pairing.encode();
    if dev::active() {
        *lock(&DEV_PAIRING) = Some(code);
        return Ok(());
    }
    profiles::set_secret(PAIRING_SECRET, &code)
}

/// Turning the synchronisation off forgets the pairing and the state of
/// this computer; the file stays where it is, for the other devices.
pub fn forget_pairing() {
    if dev::active() {
        *lock(&DEV_PAIRING) = None;
        return;
    }
    profiles::delete_secret(PAIRING_SECRET);
    if let Some(path) = state_path() {
        let _ = std::fs::remove_file(path);
    }
}

static DEV_PAIRING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn dev_pairing() -> Option<String> {
    lock(&DEV_PAIRING).clone()
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The part of the monitoring settings that travels: which servers, and
/// their thresholds. How alerts are told and the look of the dashboard are
/// each computer's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SharedMonitor {
    pub watched: Vec<String>,
    pub rules: Rules,
    pub overrides: BTreeMap<String, Rules>,
}

impl SharedMonitor {
    pub fn of(settings: &crate::monitor::MonitorSettings) -> Self {
        Self {
            watched: settings.watched.clone(),
            rules: settings.rules.clone(),
            overrides: settings.overrides.clone(),
        }
    }
}

/// What the window hands a round: a copy of what travels, but the
/// secrets and the key files, which the round reads itself.
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub identities: Vec<Identity>,
    pub folders: Vec<String>,
    pub monitor: SharedMonitor,
}

/// What a round brings for the window to apply. The secrets, key files
/// and host keys are already in place.
#[derive(Debug, Default)]
pub struct Changes {
    /// A connection to add or replace, or None to remove, by id.
    pub profiles: Vec<(String, Option<Profile>)>,
    /// An identity of the keychain to add or replace, or None to remove.
    pub identities: Vec<(String, Option<Identity>)>,
    pub folders: Option<Vec<String>>,
    pub monitor: Option<SharedMonitor>,
    pub secrets: usize,
    pub key_files: usize,
    pub host_keys: usize,
}

impl Changes {
    pub fn count(&self) -> usize {
        self.profiles.len()
            + self.identities.len()
            + usize::from(self.folders.is_some())
            + usize::from(self.monitor.is_some())
            + self.secrets
            + self.key_files
            + self.host_keys
    }
}

/// A device of the document, for the settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Peer {
    pub name: String,
    pub platform: String,
    pub seen: chrono::DateTime<chrono::Local>,
    pub this_one: bool,
}

pub enum Report {
    Done {
        /// Boxed: much larger than the other reports.
        changes: Box<Changes>,
        peers: Vec<Peer>,
        /// The key of the SFTP server holding the file, when the pairing
        /// did not name one yet: to keep in it.
        host_key: Option<String>,
    },
    Failed {
        message: String,
        /// The SFTP server turned down the login of the pairing: the app
        /// may know a newer one (see `App::refresh_sync_login`).
        login_refused: bool,
    },
    TestSent,
    TestFailed(String),
}

enum Request {
    Round(Pairing, Device, Snapshot),
    Test(Pairing, farfile_core::push::Alert),
}

/// Where the window stands with the synchronisation.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Off,
    Running,
    Done { at: chrono::DateTime<chrono::Local>, changes: usize },
    Failed { at: chrono::DateTime<chrono::Local>, message: String },
}

/// The window's side: starts rounds on a thread of their own, and reads
/// what they found.
pub struct Syncer {
    requests: Sender<Request>,
    reports: Receiver<Report>,
    pub status: Status,
    pub peers: Vec<Peer>,
    /// The last round that finished failed. Unlike `status`, a round under
    /// way leaves it: a failure that lasts is told once, not at every round.
    pub failing: bool,
    /// A round is under way.
    busy: bool,
    /// When the next round is due (egui time).
    next: f64,
    /// Something that travels changed here; set from `&self` code.
    touched: std::cell::Cell<bool>,
    ctx: egui::Context,
}

impl Syncer {
    pub fn new(ctx: &egui::Context) -> Self {
        let (requests, inbox) = channel();
        let (outbox, reports) = channel();
        let thread_ctx = ctx.clone();
        std::thread::Builder::new()
            .name("sync".to_owned())
            .spawn(move || run(inbox, outbox, thread_ctx))
            .expect("starting the synchronisation thread");
        Self {
            requests,
            reports,
            status: Status::Off,
            peers: Vec::new(),
            failing: false,
            busy: false,
            // The first round soon after start, once the window is up.
            next: 3.0,
            touched: std::cell::Cell::new(false),
            ctx: ctx.clone(),
        }
    }

    /// Something that travels was saved: a round comes shortly.
    pub fn touch(&self) {
        self.touched.set(true);
        // A frame must come to start it, even if nothing else moves.
        self.ctx.request_repaint_after(AFTER_CHANGE);
    }

    /// When the next round is due (egui time).
    pub fn next(&self) -> f64 {
        self.next
    }

    /// Whether a round is due at `now`; also takes a change into account.
    pub fn due(&mut self, now: f64) -> bool {
        if self.touched.replace(false) {
            self.next = self.next.min(now + AFTER_CHANGE.as_secs_f64());
        }
        !self.busy && now >= self.next
    }

    /// A round as soon as possible.
    pub fn soon(&mut self) {
        self.next = 0.0;
    }

    pub fn start(&mut self, pairing: Pairing, me: Device, snapshot: Snapshot, now: f64) {
        self.busy = true;
        self.status = Status::Running;
        self.next = now + EVERY.as_secs_f64();
        let _ = self.requests.send(Request::Round(pairing, me, snapshot));
    }

    pub fn send_test(&self, pairing: Pairing, alert: farfile_core::push::Alert) {
        let _ = self.requests.send(Request::Test(pairing, alert));
    }

    /// What finished since the last frame.
    pub fn reports(&mut self) -> Vec<Report> {
        let reports: Vec<Report> = self.reports.try_iter().collect();
        for report in &reports {
            let now = chrono::Local::now();
            match report {
                Report::Done { changes, peers, .. } => {
                    self.busy = false;
                    self.status = Status::Done {
                        at: now,
                        changes: changes.count(),
                    };
                    self.peers = peers.clone();
                    self.failing = false;
                }
                Report::Failed { message, .. } => {
                    self.busy = false;
                    self.failing = true;
                    self.status = Status::Failed {
                        at: now,
                        message: message.clone(),
                    };
                }
                Report::TestSent | Report::TestFailed(_) => {}
            }
        }
        reports
    }

    pub fn stop(&mut self) {
        self.status = Status::Off;
        self.failing = false;
        self.peers.clear();
        self.next = 3.0;
    }
}

fn run(requests: Receiver<Request>, reports: Sender<Report>, ctx: egui::Context) {
    let mut saved: Option<Saved> = None;
    for request in requests {
        let report = match request {
            Request::Round(pairing, me, snapshot) => match round(&mut saved, &pairing, &me, snapshot) {
                Ok(report) => report,
                Err(error) if login_refused(&error) => Report::Failed {
                    message: tr!(
                        "{address} refuse l'identifiant enregistré pour la synchronisation : connectez-vous \
                         une fois à ce serveur dans Farfile pour le mettre à jour",
                        address = login_address(&pairing.store)
                    ),
                    login_refused: true,
                },
                Err(error) => Report::Failed {
                    message: describe(&error),
                    login_refused: false,
                },
            },
            Request::Test(pairing, alert) => match test(&pairing, &alert) {
                Ok(()) => Report::TestSent,
                Err(error) => Report::TestFailed(describe(&error)),
            },
        };
        if reports.send(report).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn test(pairing: &Pairing, alert: &farfile_core::push::Alert) -> Result<()> {
    let key = pairing.key().ok_or_else(|| anyhow!("no key"))?;
    let push = pairing
        .push
        .as_ref()
        .ok_or_else(|| anyhow!(tr!("les alertes sur le téléphone sont désactivées")))?;
    let agent = farfile_core::http::agent(provider(), USER_AGENT);
    farfile_core::push::publish(&agent, &push.server, &key, alert)
}

/// One round: read the file, merge, apply the secrets, write the file.
fn round(saved: &mut Option<Saved>, pairing: &Pairing, me: &Device, snapshot: Snapshot) -> Result<Report> {
    let key = pairing.key().ok_or_else(|| anyhow!("no key"))?;
    let mut kept = match saved.take() {
        Some(kept) if kept.key_id == key.id_hex() => kept,
        _ => Saved::load(&key),
    };
    let items = local_items(&snapshot);
    let store = Store::open(pairing.store.clone(), provider(), USER_AGENT)?;
    let remote = store.read_doc(&key)?;
    let now = farfile_core::now_ms();
    let outcome = doc::reconcile(&kept.state, &items, remote.as_ref(), me, now);

    let mut changes = Changes::default();
    let mut after = items.clone();
    let mut applied = Vec::new();
    let merged = outcome.doc.values();
    for (name, value) in &outcome.apply {
        let Some(normalised) = apply(name, value.as_ref(), &merged, &snapshot, &mut changes) else {
            continue;
        };
        match normalised {
            Some(value) => after.insert(name.clone(), value),
            None => after.remove(name),
        };
        applied.push(name.clone());
    }
    if outcome.upload {
        store.write_doc(&key, &outcome.doc).context(tr!("écriture du fichier de synchronisation"))?;
    }
    kept.state = outcome.state;
    kept.state.settle(&applied, &after);
    kept.save();
    let peers = peers(&outcome.doc.devices, &kept.state.device);
    *saved = Some(kept);
    let host_key = match &pairing.store {
        StoreSpec::Sftp { host_key, .. } if host_key.trim().is_empty() => store.sftp_host_key(),
        _ => None,
    };
    Ok(Report::Done {
        changes: Box::new(changes),
        peers,
        host_key,
    })
}

fn peers(devices: &BTreeMap<String, Device>, this_one: &str) -> Vec<Peer> {
    use chrono::TimeZone;
    let mut peers: Vec<Peer> = devices
        .iter()
        .map(|(id, device)| Peer {
            name: device.name.clone(),
            platform: device.platform.clone(),
            seen: chrono::Local
                .timestamp_millis_opt(device.seen)
                .single()
                .unwrap_or_else(chrono::Local::now),
            this_one: id == this_one,
        })
        .collect();
    peers.sort_by(|a, b| b.this_one.cmp(&a.this_one).then(b.seen.cmp(&a.seen)));
    peers
}

/// Says what failed, in the user's language when it is one of ours.
fn describe(error: &anyhow::Error) -> String {
    if let Some(problem) = error.downcast_ref::<Problem>() {
        return match problem {
            Problem::TooNew(format) => tr!(
                "le fichier de synchronisation vient d'une version plus récente de Farfile (format {format}) : \
                 mettez Farfile à jour",
                format
            ),
            Problem::OtherKey => tr!(
                "un autre réglage de synchronisation utilise déjà cet emplacement : rejoignez-le avec son code \
                 d'appairage, ou choisissez un autre dossier"
            )
            .to_owned(),
            Problem::Unreadable => tr!("le fichier de synchronisation est illisible").to_owned(),
        };
    }
    format!("{error:#}")
}

/// What travels, as items (see `farfile_core::items`).
pub fn local_items(snapshot: &Snapshot) -> Items {
    let mut items = Items::new();
    let hosts = keys::synced_hosts();
    for profile in &snapshot.profiles {
        if profile.protocol == Protocol::Local || profile.id.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::to_value(profile) {
            items.insert(format!("{}{}", names::PROFILE, profile.id), value);
        }
        let secret = read_secret(&profile.id);
        let owner = keys::Owner::Profile(&profile.id);
        let key = keys::read(&profile.key_path, owner).or_else(|| {
            // Logs in with a key of `~/.ssh` here (or the agent): the
            // phone needs that key. Not with a password, which a key file
            // would turn into its passphrase.
            needs_default_key(profile, secret.is_some())
                .then(|| keys::read_copy(owner).or_else(|| keys::default_key(&profile.user, &profile.endpoint, profile.port())))
                .flatten()
        });
        if let Some(secret) = secret {
            items.insert(format!("{}{}", names::SECRET, profile.id), Value::String(secret));
        }
        if let Some(value) = key.and_then(|key| serde_json::to_value(key).ok()) {
            items.insert(format!("{}{}", names::KEY_FILE, profile.id), value);
        }
    }
    host_items(&snapshot.profiles, keys::trusted, &hosts, &mut items);
    for identity in &snapshot.identities {
        if identity.id.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::to_value(identity) {
            items.insert(format!("{}{}", names::IDENTITY, identity.id), value);
        }
        if let Some(value) = identity_secrets(&identity.id) {
            items.insert(format!("{}{}", names::IDENTITY_SECRET, identity.id), value);
        }
        if let Some(value) = keys::read(&identity.key_path, keys::Owner::Identity(&identity.id))
            .and_then(|key| serde_json::to_value(key).ok())
        {
            items.insert(format!("{}{}", names::IDENTITY_KEY_FILE, identity.id), value);
        }
    }
    if !snapshot.folders.is_empty() {
        items.insert(names::FOLDERS.to_owned(), serde_json::json!(snapshot.folders));
    }
    if let Ok(value) = serde_json::to_value(&snapshot.monitor) {
        items.insert(names::MONITOR.to_owned(), value);
    }
    items
}

/// An SSH connection that logs in automatically, naming no key file, no
/// identity and no password: on this computer, with the agent or a key of
/// `~/.ssh`, which the phone has none of.
fn needs_default_key(profile: &Profile, has_secret: bool) -> bool {
    profile.protocol == Protocol::Sftp
        && profile.auth == crate::ssh_auth::AuthMethod::Auto
        && profile.key_path.trim().is_empty()
        && profile.identity.trim().is_empty()
        && profile.jump.trim().is_empty()
        && !has_secret
}

/// The keys of the servers of the SFTP connections, for the phones: the
/// one this computer trusts (`trusted`), else the one another device does
/// (`synced`). Sending the others' too is what makes the sets add up.
fn host_items(
    profiles: &[Profile],
    trusted: impl Fn(&str, u16) -> Option<String>,
    synced: &BTreeMap<String, String>,
    items: &mut Items,
) {
    for profile in profiles {
        if profile.protocol != Protocol::Sftp || profile.host().trim().is_empty() {
            continue;
        }
        let name = keys::host_name(profile.host(), profile.port());
        if let Some(print) = trusted(profile.host(), profile.port()).or_else(|| synced.get(&name).cloned()) {
            items.insert(format!("{}{name}", names::KNOWN_HOST), Value::String(print));
        }
    }
}

/// What a host key item becomes here: kept for the next rounds, and sent
/// back as this computer's own key for the host when it has one.
fn kept_host_key(own: Option<String>, received: Option<&str>) -> Option<Value> {
    own.or(received.map(str::to_owned)).map(Value::String)
}

/// The secrets of an identity, as they travel: `{ "password",
/// "passphrase" }` without the empty ones; none when both are.
fn identity_secrets(id: &str) -> Option<Value> {
    let mut secrets = serde_json::Map::new();
    for (which, field) in [(Secret::Password, "password"), (Secret::Passphrase, "passphrase")] {
        if let Some(secret) = read_identity_secret(id, which) {
            secrets.insert(field.to_owned(), Value::String(secret));
        }
    }
    (!secrets.is_empty()).then_some(Value::Object(secrets))
}

/// The key path a key file item goes with: the connection's or identity's
/// as the document now has it, else as this computer has it.
fn key_path_of(owner: keys::Owner, merged: &Items, snapshot: &Snapshot) -> String {
    let (prefix, id) = match owner {
        keys::Owner::Profile(id) => (names::PROFILE, id),
        keys::Owner::Identity(id) => (names::IDENTITY, id),
    };
    if let Some(path) = merged
        .get(&format!("{prefix}{id}"))
        .and_then(|value| value.get("key_path"))
        .and_then(Value::as_str)
    {
        return path.to_owned();
    }
    match owner {
        keys::Owner::Profile(id) => snapshot.profiles.iter().find(|profile| profile.id == id).map(|profile| profile.key_path.clone()),
        keys::Owner::Identity(id) => snapshot
            .identities
            .iter()
            .find(|identity| identity.id == id)
            .map(|identity| identity.key_path.clone()),
    }
    .unwrap_or_default()
}

/// Keeps or forgets a key file that came from another device.
fn apply_key_file(owner: keys::Owner, value: Option<&Value>, merged: &Items, snapshot: &Snapshot) -> Option<Option<Value>> {
    match value {
        Some(value) => {
            let key: keys::KeyFile = serde_json::from_value(value.clone()).ok()?;
            let kept = keys::receive(&key_path_of(owner, merged, snapshot), owner, &key).ok()?;
            Some(serde_json::to_value(kept).ok())
        }
        None => {
            keys::forget(owner);
            Some(None)
        }
    }
}

/// Notes a change for the window, or makes it (secrets, key files, host
/// keys). Returns the value as it is kept here (None: removed), or None to
/// leave the item alone: one this version does not know, or does not read.
/// `merged` is the document as it now is, for the key paths.
fn apply(
    name: &str,
    value: Option<&Value>,
    merged: &Items,
    snapshot: &Snapshot,
    changes: &mut Changes,
) -> Option<Option<Value>> {
    if let Some(id) = names::id_of(name, names::KEY_FILE) {
        let kept = apply_key_file(keys::Owner::Profile(id), value, merged, snapshot)?;
        changes.key_files += 1;
        return Some(kept);
    }
    if let Some(id) = names::id_of(name, names::IDENTITY_KEY_FILE) {
        let kept = apply_key_file(keys::Owner::Identity(id), value, merged, snapshot)?;
        changes.key_files += 1;
        return Some(kept);
    }
    if let Some(id) = names::id_of(name, names::IDENTITY_SECRET) {
        let field = |field: &str| value.and_then(|value| value.get(field)).and_then(Value::as_str);
        if value.is_some_and(|value| !value.is_object()) {
            return None;
        }
        write_identity_secret(id, Secret::Password, field("password").filter(|secret| !secret.is_empty()));
        write_identity_secret(id, Secret::Passphrase, field("passphrase").filter(|secret| !secret.is_empty()));
        changes.secrets += 1;
        return Some(identity_secrets(id));
    }
    if let Some(id) = names::id_of(name, names::IDENTITY) {
        let identity = match value {
            Some(value) => {
                let mut identity: Identity = serde_json::from_value(value.clone()).ok()?;
                identity.id = id.to_owned();
                Some(identity)
            }
            None => None,
        };
        let kept = identity.as_ref().and_then(|identity| serde_json::to_value(identity).ok());
        changes.identities.push((id.to_owned(), identity));
        return Some(kept);
    }
    if let Some(host) = names::id_of(name, names::KNOWN_HOST) {
        let print = match value {
            Some(value) => Some(value.as_str()?),
            None => None,
        };
        keys::set_synced_host(host, print);
        changes.host_keys += 1;
        // The key this computer trusts goes back, if it has one of its own.
        let own = host
            .rsplit_once(':')
            .and_then(|(host, port)| keys::trusted(host, port.parse().ok()?));
        return Some(kept_host_key(own, print));
    }
    if let Some(id) = names::id_of(name, names::PROFILE) {
        let profile = match value {
            Some(value) => {
                let mut profile: Profile = serde_json::from_value(value.clone()).ok()?;
                profile.id = id.to_owned();
                Some(profile)
            }
            None => None,
        };
        let kept = profile.as_ref().and_then(|profile| serde_json::to_value(profile).ok());
        changes.profiles.push((id.to_owned(), profile));
        return Some(kept);
    }
    if let Some(id) = names::id_of(name, names::SECRET) {
        match value {
            Some(value) => {
                let secret = value.as_str()?;
                write_secret(id, Some(secret));
            }
            None => write_secret(id, None),
        }
        changes.secrets += 1;
        return Some(value.cloned());
    }
    match name {
        names::FOLDERS => {
            let folders: Vec<String> = match value {
                Some(value) => serde_json::from_value(value.clone()).ok()?,
                None => Vec::new(),
            };
            let kept = (!folders.is_empty()).then(|| serde_json::json!(folders));
            changes.folders = Some(folders);
            Some(kept)
        }
        names::MONITOR => {
            let monitor: SharedMonitor = match value {
                Some(value) => serde_json::from_value(value.clone()).ok()?,
                None => SharedMonitor::default(),
            };
            let kept = serde_json::to_value(&monitor).ok();
            changes.monitor = Some(monitor);
            Some(kept)
        }
        _ => None,
    }
}

/// The secrets of a script run stay in memory: the credential store is the
/// user's.
static DEV_SECRETS: std::sync::Mutex<BTreeMap<String, String>> = std::sync::Mutex::new(BTreeMap::new());

fn read_secret(id: &str) -> Option<String> {
    if dev::active() || cfg!(test) {
        return lock(&DEV_SECRETS).get(id).cloned();
    }
    profiles::secret(id).ok().filter(|secret| !secret.is_empty())
}

fn read_identity_secret(id: &str, which: Secret) -> Option<String> {
    if dev::active() || cfg!(test) {
        return lock(&DEV_SECRETS).get(&identity_secret_name(id, which)).cloned();
    }
    keychain::secret(id, which)
}

fn write_identity_secret(id: &str, which: Secret, secret: Option<&str>) {
    if dev::active() || cfg!(test) {
        let name = identity_secret_name(id, which);
        let mut secrets = lock(&DEV_SECRETS);
        match secret {
            Some(secret) => secrets.insert(name, secret.to_owned()),
            None => secrets.remove(&name),
        };
        return;
    }
    match secret {
        Some(secret) => {
            let _ = keychain::set_secret(id, which, secret);
        }
        None => keychain::delete_secret(id, which),
    }
}

/// Apart from the connections' secrets, which use the bare id.
fn identity_secret_name(id: &str, which: Secret) -> String {
    let which = match which {
        Secret::Password => "password",
        Secret::Passphrase => "passphrase",
    };
    format!("identity:{id}:{which}")
}

fn write_secret(id: &str, secret: Option<&str>) {
    if dev::active() || cfg!(test) {
        let mut secrets = lock(&DEV_SECRETS);
        match secret {
            Some(secret) => secrets.insert(id.to_owned(), secret.to_owned()),
            None => secrets.remove(id),
        };
        return;
    }
    match secret {
        Some(secret) => {
            let _ = profiles::set_secret(id, secret);
        }
        None => profiles::delete_secret(id),
    }
}

fn state_path() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", crate::APP_ID)?;
    Some(dirs.config_dir().join(STATE_FILE))
}

/// What this computer remembers between rounds.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    key_id: String,
    state: State,
}

impl Saved {
    fn load(key: &SyncKey) -> Self {
        let fresh = || Self {
            key_id: key.id_hex(),
            state: State::new(doc::new_device_id()),
        };
        if dev::active() || cfg!(test) {
            return fresh();
        }
        let Some(saved) = state_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
        else {
            return fresh();
        };
        if saved.key_id != key.id_hex() || saved.state.device.is_empty() {
            return fresh();
        }
        saved
    }

    fn save(&self) {
        if dev::active() || cfg!(test) {
            return;
        }
        let Some(path) = state_path() else { return };
        let Ok(bytes) = serde_json::to_vec_pretty(self) else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, bytes).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, name: &str) -> Profile {
        Profile {
            id: id.to_owned(),
            name: name.to_owned(),
            protocol: Protocol::Sftp,
            endpoint: "lords.example.com".to_owned(),
            user: "theo".to_owned(),
            ..Profile::default()
        }
    }

    fn empty() -> Snapshot {
        Snapshot {
            profiles: Vec::new(),
            identities: Vec::new(),
            folders: Vec::new(),
            monitor: SharedMonitor::default(),
        }
    }

    /// Only an automatic SSH login with nothing named and no password gets
    /// a key of `~/.ssh` for the phone.
    #[test]
    fn only_logins_without_credentials_need_a_usual_key() {
        let auto = profile("p1", "Moon");
        assert!(needs_default_key(&auto, false));
        assert!(!needs_default_key(&auto, true), "a password: the phone uses it");
        let named = Profile { key_path: "C:/keys/moon".to_owned(), ..auto.clone() };
        assert!(!needs_default_key(&named, false));
        let identity = Profile { identity: "id-1".to_owned(), ..auto.clone() };
        assert!(!needs_default_key(&identity, false));
        let agent = Profile { auth: crate::ssh_auth::AuthMethod::Agent, ..auto.clone() };
        assert!(!needs_default_key(&agent, false));
        let s3 = Profile { protocol: Protocol::S3, ..auto };
        assert!(!needs_default_key(&s3, false));
    }

    #[test]
    fn what_travels_comes_back_the_same() {
        let snapshot = Snapshot {
            profiles: vec![profile("p1", "Lords"), profile("p2", "Web")],
            identities: Vec::new(),
            folders: vec!["Prod".to_owned()],
            monitor: SharedMonitor {
                watched: vec!["p1".to_owned()],
                ..SharedMonitor::default()
            },
        };
        let items = local_items(&snapshot);
        assert!(items.contains_key("profile/p1"));
        assert_eq!(items["profile/p1"]["access_key"], "theo", "the desktop's own field names");
        assert_eq!(items["folders"], serde_json::json!(["Prod"]));

        // Applied on another computer, each item is kept exactly as sent:
        // nothing looks changed there afterwards.
        let mut changes = Changes::default();
        for (name, value) in &items {
            let kept = apply(name, Some(value), &items, &snapshot, &mut changes).unwrap();
            assert_eq!(doc::hash(kept.as_ref()), doc::hash(Some(value)), "{name}");
        }
        assert_eq!(changes.profiles.len(), 2);
        assert_eq!(changes.monitor.unwrap().watched, vec!["p1".to_owned()]);
    }

    #[test]
    fn keys_and_identities_come_back_the_same() {
        let dir = std::env::temp_dir().join(format!("s3viewer-sync-items-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let key_path = dir.join("id_test");
        std::fs::write(&key_path, "-----BEGIN OPENSSH PRIVATE KEY-----\nxyz\n-----END OPENSSH PRIVATE KEY-----\n").unwrap();
        let mut lords = profile("pk1", "Lords");
        lords.key_path = key_path.display().to_string();
        let identity = Identity {
            id: "id-items".to_owned(),
            name: "Déploiement".to_owned(),
            user: "deploy".to_owned(),
            key_path: key_path.display().to_string(),
            has_password: true,
            has_passphrase: false,
        };
        write_identity_secret("id-items", Secret::Password, Some("pw"));
        let snapshot = Snapshot {
            profiles: vec![lords],
            identities: vec![identity],
            folders: Vec::new(),
            monitor: SharedMonitor::default(),
        };
        let items = local_items(&snapshot);
        assert_eq!(items["keyfile/pk1"]["name"], "id_test");
        assert!(items["keyfile/pk1"]["content"].as_str().unwrap().contains("xyz"));
        assert_eq!(items["identity/id-items"]["user"], "deploy");
        assert_eq!(items["identity-secret/id-items"], serde_json::json!({"password": "pw"}));
        assert_eq!(items["identity-keyfile/id-items"]["name"], "id_test");

        let mut changes = Changes::default();
        for (name, value) in &items {
            let kept = apply(name, Some(value), &items, &snapshot, &mut changes).unwrap();
            assert_eq!(doc::hash(kept.as_ref()), doc::hash(Some(value)), "{name}");
        }
        assert_eq!(changes.identities.len(), 1);
        assert_eq!(changes.key_files, 2);

        // Both secrets gone: no item, and the secret is removed here.
        let mut changes = Changes::default();
        assert_eq!(
            apply("identity-secret/id-items", None, &items, &snapshot, &mut changes),
            Some(None)
        );
        assert_eq!(read_identity_secret("id-items", Secret::Password), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Two computers with different known_hosts files: each sends what it
    /// trusts and keeps what the other does, nothing is deleted, and once
    /// they agree a round writes nothing, even where they trust different
    /// keys for the same server.
    #[test]
    fn computers_with_different_known_hosts_add_up() {
        struct Computer {
            trusted: BTreeMap<String, String>,
            synced: BTreeMap<String, String>,
            state: State,
            me: Device,
            uploads: usize,
        }
        let server = |id: &str, host: &str, port: u16| Profile {
            endpoint: host.to_owned(),
            port,
            ..profile(id, host)
        };
        let profiles = vec![
            server("x", "x.example.com", 22),
            server("y", "y.example.com", 2222),
            server("z", "z.example.com", 22),
        ];
        let computer = |id: &str, trusted: &[(&str, &str)]| Computer {
            trusted: trusted.iter().map(|(host, print)| ((*host).to_owned(), (*print).to_owned())).collect(),
            synced: BTreeMap::new(),
            state: State::new(id.to_owned()),
            me: Device {
                name: id.to_owned(),
                platform: "test".to_owned(),
                seen: 0,
            },
            uploads: 0,
        };
        let mut pc = computer("pc", &[("x.example.com:22", "SHA256:x"), ("z.example.com:22", "SHA256:z-pc")]);
        let mut laptop = computer("laptop", &[("y.example.com:2222", "SHA256:y"), ("z.example.com:22", "SHA256:z-laptop")]);
        let mut remote: Option<doc::Doc> = None;

        fn round(computer: &mut Computer, profiles: &[Profile], remote: &mut Option<doc::Doc>, now: i64) {
            let mut items = Items::new();
            let trusted = computer.trusted.clone();
            host_items(profiles, |host, port| trusted.get(&keys::host_name(host, port)).cloned(), &computer.synced, &mut items);
            let outcome = doc::reconcile(&computer.state, &items, remote.as_ref(), &computer.me, now);
            let mut after = items.clone();
            let mut applied = Vec::new();
            for (name, value) in &outcome.apply {
                let host = names::id_of(name, names::KNOWN_HOST).unwrap();
                let print = value.as_ref().and_then(Value::as_str);
                match print {
                    Some(print) => computer.synced.insert(host.to_owned(), print.to_owned()),
                    None => computer.synced.remove(host),
                };
                match kept_host_key(computer.trusted.get(host).cloned(), print) {
                    Some(kept) => after.insert(name.clone(), kept),
                    None => after.remove(name),
                };
                applied.push(name.clone());
            }
            computer.state = outcome.state;
            computer.state.settle(&applied, &after);
            if outcome.upload {
                computer.uploads += 1;
                *remote = Some(outcome.doc);
            }
        }
        for (step, now) in (10..=80).step_by(10).enumerate() {
            if step % 2 == 0 {
                round(&mut pc, &profiles, &mut remote, now);
            } else {
                round(&mut laptop, &profiles, &mut remote, now);
            }
        }
        let doc = remote.clone().unwrap();
        let values = doc.values();
        assert_eq!(values["knownhost/x.example.com:22"], "SHA256:x");
        assert_eq!(values["knownhost/y.example.com:2222"], "SHA256:y");
        assert!(values.contains_key("knownhost/z.example.com:22"));
        assert!(doc.items.values().all(|entry| entry.value.is_some()), "no tombstones");
        assert_eq!(pc.synced.get("y.example.com:2222").map(String::as_str), Some("SHA256:y"));
        assert_eq!(laptop.synced.get("x.example.com:22").map(String::as_str), Some("SHA256:x"));

        let (before_pc, before_laptop) = (pc.uploads, laptop.uploads);
        round(&mut pc, &profiles, &mut remote, 90);
        round(&mut laptop, &profiles, &mut remote, 100);
        round(&mut pc, &profiles, &mut remote, 110);
        assert_eq!((pc.uploads, laptop.uploads), (before_pc, before_laptop), "they agree: nothing written");
    }

    #[test]
    fn unknown_items_are_left_alone() {
        let mut changes = Changes::default();
        let (none, snapshot) = (Items::new(), empty());
        assert_eq!(apply("phonebook/x", Some(&serde_json::json!({})), &none, &snapshot, &mut changes), None);
        assert_eq!(
            apply("profile/p9", Some(&serde_json::json!("not a profile")), &none, &snapshot, &mut changes),
            None
        );
        assert_eq!(apply("identity-secret/i9", Some(&serde_json::json!("x")), &none, &snapshot, &mut changes), None);
        assert_eq!(changes.count(), 0);
        // A removal is always understood.
        assert_eq!(apply("profile/p9", None, &none, &snapshot, &mut changes), Some(None));
        assert_eq!(changes.profiles.len(), 1);
        assert_eq!(changes.profiles[0].0, "p9");
        assert!(changes.profiles[0].1.is_none());
    }

    #[test]
    fn a_pairing_needs_an_s3_connection_and_a_bucket() {
        let mut s3 = profile("p1", "Wasabi");
        assert!(create(&s3, "secret", "bucket", "farfile", None).is_err());
        s3.protocol = Protocol::S3;
        s3.endpoint = "s3.eu-west-2.wasabisys.com".to_owned();
        s3.path_style = true;
        assert!(create(&s3, "secret", " ", "farfile", None).is_err());
        let pairing = create(&s3, "secret", "/cdn.example.com/", "/farfile/", Some("https://ntfy.sh")).unwrap();
        let StoreSpec::S3 { bucket, prefix, secret_key, path_style, .. } = &pairing.store else {
            panic!("an S3 store");
        };
        assert_eq!((bucket.as_str(), prefix.as_str(), secret_key.as_str(), *path_style), ("cdn.example.com", "farfile", "secret", true));
        assert!(pairing.topic().is_some());
        assert_eq!(Pairing::decode(&pairing.encode()).unwrap(), pairing);
    }

    #[test]
    fn an_sftp_pairing_carries_a_password_or_a_key() {
        let mut server = profile("p1", "Lords");
        server.port = 2222;
        let agent_only = SftpLogin {
            user: "theo".to_owned(),
            ..SftpLogin::default()
        };
        assert!(create_sftp(&server, &agent_only, "farfile", "", None).is_err());

        let with_password = SftpLogin {
            password: "pw".to_owned(),
            ..agent_only.clone()
        };
        let pairing = create_sftp(&server, &with_password, " ", "SHA256:abc", None).unwrap();
        let StoreSpec::Sftp { host, port, user, password, private_key, host_key, path } = &pairing.store else {
            panic!("an SFTP store");
        };
        assert_eq!((host.as_str(), *port, user.as_str()), ("lords.example.com", 2222, "theo"));
        assert_eq!((password.as_str(), private_key.as_str(), host_key.as_str(), path.as_str()), ("pw", "", "SHA256:abc", DEFAULT_PREFIX));

        // With a key, the password field holds its passphrase.
        let with_key = SftpLogin {
            private_key: "-----BEGIN OPENSSH PRIVATE KEY-----".to_owned(),
            passphrase: "phrase".to_owned(),
            ..with_password
        };
        let pairing = create_sftp(&server, &with_key, "/srv/farfile/", "", None).unwrap();
        let StoreSpec::Sftp { password, path, .. } = &pairing.store else {
            panic!("an SFTP store");
        };
        assert_eq!((password.as_str(), path.as_str()), ("phrase", "/srv/farfile"));
        let mut s3 = server.clone();
        s3.protocol = Protocol::S3;
        assert!(create_sftp(&s3, &with_key, "farfile", "", None).is_err());
    }

    /// The server stopped taking the password (root with
    /// `prohibit-password`): the key the computer logs in with takes its
    /// place, and the server, folder and key of the pairing stay.
    #[test]
    fn a_refused_sftp_login_is_replaced_by_the_one_that_works() {
        let server = profile("p1", "Lords");
        let with_password = SftpLogin {
            user: "root".to_owned(),
            password: "pw".to_owned(),
            ..SftpLogin::default()
        };
        let mut pairing = create_sftp(&server, &with_password, "farfile", "SHA256:abc", None).unwrap();
        let before = pairing.clone();
        assert!(!refresh_sftp_login(&mut pairing, &with_password), "the same login: nothing to save");

        let with_key = SftpLogin {
            private_key: "-----BEGIN OPENSSH PRIVATE KEY-----".to_owned(),
            ..with_password
        };
        assert!(refresh_sftp_login(&mut pairing, &with_key));
        let StoreSpec::Sftp { user, password, private_key, host_key, path, .. } = &pairing.store else {
            panic!("an SFTP store");
        };
        // A key with no passphrase: the password field is that passphrase.
        assert_eq!((user.as_str(), password.as_str()), ("root", ""));
        assert_eq!(private_key, &with_key.private_key);
        assert_eq!((host_key.as_str(), path.as_str()), ("SHA256:abc", "farfile"));
        assert_eq!((&pairing.key, &pairing.push), (&before.key, &before.push));
        assert!(!refresh_sftp_login(&mut pairing, &with_key));

        let mut bucket = profile("p2", "Bucket");
        bucket.protocol = Protocol::S3;
        let mut s3 = create(&bucket, "secret", "bucket", "farfile", None).unwrap();
        assert!(!refresh_sftp_login(&mut s3, &with_key), "an S3 store has no SSH login");
    }

    /// Only a login turned down asks for another one: not a server out of
    /// reach, whatever context the error picked up on its way.
    #[test]
    fn a_refused_login_is_told_from_other_failures() {
        use farfile_core::ssh::SshError;
        let refused = anyhow::Error::new(SshError::LoginRefused).context("opening the store");
        assert!(login_refused(&refused));
        assert!(!login_refused(&anyhow::Error::new(SshError::Unreachable("timeout".to_owned()))));
        assert!(!login_refused(&anyhow!("the server refused the login")), "words are not enough");
    }

    /// Two computers through a folder of a real SFTP server, a key file
    /// going from one to the other, which then logs in with it:
    /// `S3V_TEST_SYNC_SFTP=user:password@host:port` and
    /// `S3V_TEST_SYNC_KEY=<a private key file that server accepts for that
    /// user>` (a throwaway linuxserver/openssh-server container started
    /// with its public key in PUBLIC_KEY).
    #[test]
    #[ignore]
    fn a_live_sftp_store_carries_a_key_to_another_computer() {
        let spec = std::env::var("S3V_TEST_SYNC_SFTP").expect("S3V_TEST_SYNC_SFTP=user:password@host:port");
        let key_file = std::env::var("S3V_TEST_SYNC_KEY").expect("S3V_TEST_SYNC_KEY=<private key file>");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let port: u16 = port.parse().unwrap();

        // The store, on the server, logged in with the password.
        let mut store = profile("store", "Store");
        store.endpoint = host.to_owned();
        store.port = port;
        let login = SftpLogin {
            user: user.to_owned(),
            password: password.to_owned(),
            ..SftpLogin::default()
        };
        let folder = format!("farfile-sync-test-{}", doc::new_device_id());
        let pairing = create_sftp(&store, &login, &folder, "", None).unwrap();

        // The first computer has a connection logging in with a key file.
        let dir = std::env::temp_dir().join(format!("s3viewer-sync-live-{}", doc::new_device_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let own_key = dir.join("id_ed25519");
        std::fs::copy(&key_file, &own_key).unwrap();
        let mut keyed = profile("live-keyed", "Keyed");
        keyed.endpoint = host.to_owned();
        keyed.port = port;
        keyed.user = user.to_owned();
        keyed.key_path = own_key.display().to_string();
        let device = |name: &str| Device {
            name: name.to_owned(),
            platform: "test".to_owned(),
            seen: 0,
        };
        let mut pc = None;
        let first = round(
            &mut pc,
            &pairing,
            &device("pc"),
            Snapshot {
                profiles: vec![keyed.clone()],
                identities: Vec::new(),
                folders: Vec::new(),
                monitor: SharedMonitor::default(),
            },
        )
        .unwrap();
        let Report::Done { host_key, .. } = first else { panic!("a round") };
        let learned = host_key.expect("the server's key, learned");
        assert!(learned.starts_with("SHA256:"), "{learned}");

        // The other computer does not have that file.
        std::fs::remove_file(&own_key).unwrap();
        let mut laptop = None;
        let second = round(
            &mut laptop,
            &pairing,
            &device("laptop"),
            Snapshot {
                profiles: Vec::new(),
                identities: Vec::new(),
                folders: Vec::new(),
                monitor: SharedMonitor::default(),
            },
        )
        .unwrap();
        let Report::Done { changes, peers, .. } = second else { panic!("a round") };
        assert_eq!(peers.len(), 2);
        assert_eq!(changes.key_files, 1);
        let (_, received) = changes.profiles.iter().find(|(id, _)| id == "live-keyed").expect("the connection");
        let received = received.clone().expect("not a deletion");
        assert_eq!(received.key_path, keyed.key_path, "the path stays as named");
        let usable = keys::usable(std::path::Path::new(&received.key_path), keys::Owner::Profile("live-keyed"));
        assert_ne!(usable, own_key, "the synchronised copy");

        // It logs in with the copy, as the desktop does.
        let settings = crate::storage::ssh::SshSettings {
            host: host.to_owned(),
            port,
            user: user.to_owned(),
            key_path: Some(usable),
            extra: crate::ssh_auth::SshExtra {
                method: crate::ssh_auth::AuthMethod::Key,
                ..crate::ssh_auth::SshExtra::default()
            },
            ..crate::storage::ssh::SshSettings::default()
        };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let output = runtime.block_on(async {
            let handle = crate::storage::ssh::connect(&settings).await.expect("logged in with the synchronised key");
            crate::storage::ssh::run_command(&handle, "echo key-ok").await.unwrap()
        });
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "key-ok");

        // Quiet afterwards: nothing more to bring either way.
        let Report::Done { changes, .. } = round(
            &mut pc,
            &pairing,
            &device("pc"),
            Snapshot {
                profiles: vec![keyed],
                identities: Vec::new(),
                folders: Vec::new(),
                monitor: SharedMonitor::default(),
            },
        )
        .unwrap() else {
            panic!("a round")
        };
        assert_eq!(changes.count(), 0);
        keys::forget(keys::Owner::Profile("live-keyed"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
