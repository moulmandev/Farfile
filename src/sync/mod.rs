//! Synchronising the connections and settings with the user's other
//! devices (another computer, the phone app), and sending the alerts of the
//! dashboard to phones ([`phone`]).
//!
//! The file, its encryption and the merge are `farfile-core`'s (`core/` in
//! the repository); this is the desktop's side: what it synchronises, and a
//! thread that does each round away from the window.
//!
//! What travels: the connections (every field), their passwords and secret
//! keys, the folders of the list, and the watched servers with the
//! thresholds of their alerts. Not yet: private key files and the identities
//! of the SSH keychain, which stay on each computer.
//!
//! The pairing (where the file lives, with the credentials to reach it, the
//! key, the ntfy server) is a secret: it is kept in the system's credential
//! store, like the passwords. What this computer last agreed on with the
//! file is kept next to the preferences (`sync-state.json`: hashes and
//! dates, nothing secret).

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

pub const USER_AGENT: &str = concat!("Farfile/", env!("CARGO_PKG_VERSION"));
/// Where the credential store keeps the pairing.
const PAIRING_SECRET: &str = "farfile-sync-pairing";
const STATE_FILE: &str = "sync-state.json";
/// The folder of the bucket offered for the file.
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
/// secrets, which the round reads itself from the credential store.
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub folders: Vec<String>,
    pub monitor: SharedMonitor,
}

/// What a round brings for the window to apply. The secrets are already in
/// the credential store.
#[derive(Debug, Default)]
pub struct Changes {
    /// A connection to add or replace, or None to remove, by id.
    pub profiles: Vec<(String, Option<Profile>)>,
    pub folders: Option<Vec<String>>,
    pub monitor: Option<SharedMonitor>,
    pub secrets: usize,
}

impl Changes {
    pub fn count(&self) -> usize {
        self.profiles.len() + usize::from(self.folders.is_some()) + usize::from(self.monitor.is_some()) + self.secrets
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
        changes: Changes,
        peers: Vec<Peer>,
    },
    Failed(String),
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
                }
                Report::Failed(message) => {
                    self.busy = false;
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
                Err(error) => Report::Failed(describe(&error)),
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
    for (name, value) in &outcome.apply {
        let Some(normalised) = apply(name, value.as_ref(), &mut changes) else {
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
    Ok(Report::Done { changes, peers })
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
    for profile in &snapshot.profiles {
        if profile.protocol == Protocol::Local || profile.id.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::to_value(profile) {
            items.insert(format!("{}{}", names::PROFILE, profile.id), value);
        }
        if let Some(secret) = read_secret(&profile.id) {
            items.insert(format!("{}{}", names::SECRET, profile.id), Value::String(secret));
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

/// Notes a change for the window, or makes it (secrets). Returns the
/// value as it is kept here (None: removed), or None to leave the item
/// alone: one this version does not know, or does not read.
fn apply(name: &str, value: Option<&Value>, changes: &mut Changes) -> Option<Option<Value>> {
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

    #[test]
    fn what_travels_comes_back_the_same() {
        let snapshot = Snapshot {
            profiles: vec![profile("p1", "Lords"), profile("p2", "Web")],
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
            let kept = apply(name, Some(value), &mut changes).unwrap();
            assert_eq!(doc::hash(kept.as_ref()), doc::hash(Some(value)), "{name}");
        }
        assert_eq!(changes.profiles.len(), 2);
        assert_eq!(changes.monitor.unwrap().watched, vec!["p1".to_owned()]);
    }

    #[test]
    fn unknown_items_are_left_alone() {
        let mut changes = Changes::default();
        assert_eq!(apply("identity/x", Some(&serde_json::json!({})), &mut changes), None);
        assert_eq!(apply("profile/p9", Some(&serde_json::json!("not a profile")), &mut changes), None);
        assert_eq!(changes.count(), 0);
        // A removal is always understood.
        assert_eq!(apply("profile/p9", None, &mut changes), Some(None));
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
}
