//! The synchronised document, and how each device merges into it.
//!
//! The document is a map of items (a connection, its password, the
//! folders, the watched servers…) to their last value, with when it was set
//! and by which device. A deleted item stays as a tombstone (no value) for
//! [`TOMBSTONE_DAYS`], so that a device that had it does not bring it back.
//!
//! Each device also keeps a [`State`] of its own: what it agreed on with
//! the document at its last synchronisation (by hash), and the local
//! changes it noticed since, with when it first saw each. Synchronising is
//! then a three-way merge per item ([`reconcile`]):
//!
//! - changed here only: the document takes the local value;
//! - changed in the document only: the device takes the document's;
//! - changed on both sides: the latest change wins, except on a device's
//!   very first synchronisation, where the document wins (a computer
//!   joining must not overwrite newer connections with its old copies).
//!
//! An entry of the document older than what the device last agreed on
//! (two devices wrote at the same time, and the second erased the first's
//! change) is not taken: the device writes its value again, so that such a
//! lost write heals at the next round instead of spreading.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::crypto::{self, Purpose, SyncKey};

/// A device's items, by name (see [`crate::items`]).
pub type Items = BTreeMap<String, Value>;

/// The format this build writes, and the newest it reads.
pub const FORMAT: u32 = 1;
/// How long a deleted item is remembered.
pub const TOMBSTONE_DAYS: i64 = 90;
const DAY_MS: i64 = 24 * 3600 * 1000;
/// A device is noted in the document again at most this often when
/// nothing else changes, so that a quiet round writes nothing.
const SEEN_EVERY_MS: i64 = DAY_MS;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Doc {
    pub format: u32,
    pub items: BTreeMap<String, Entry>,
    /// The devices that synchronise, by id: shown in the settings.
    pub devices: BTreeMap<String, Device>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// When the value was set ([`crate::now_ms`]).
    pub at: i64,
    /// The id of the device that set it.
    pub by: String,
    /// None once deleted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    /// What the user calls it, e.g. the computer's name.
    pub name: String,
    /// `windows`, `linux`, `macos`, `android` or `ios`.
    pub platform: String,
    /// Its last synchronisation that wrote, roughly.
    pub seen: i64,
}

/// Why the document could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocError {
    Crypto(crypto::Error),
    /// Written in a newer format: never merged into, never overwritten.
    TooNew(u32),
    /// Opened, but not a document.
    Damaged,
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Crypto(error) => error.fmt(f),
            Self::TooNew(format) => {
                write!(f, "written by a newer version of Farfile (format {format})")
            }
            Self::Damaged => f.write_str("damaged"),
        }
    }
}

impl std::error::Error for DocError {}

impl Doc {
    pub fn new() -> Self {
        Self {
            format: FORMAT,
            ..Self::default()
        }
    }

    pub fn open(key: &SyncKey, sealed: &[u8]) -> Result<Self, DocError> {
        let plain = key
            .open(Purpose::Document, sealed)
            .map_err(DocError::Crypto)?;
        let value: Value = serde_json::from_slice(&plain).map_err(|_| DocError::Damaged)?;
        let format = value.get("format").and_then(Value::as_u64).unwrap_or(0);
        if format > u64::from(FORMAT) {
            return Err(DocError::TooNew(u32::try_from(format).unwrap_or(u32::MAX)));
        }
        serde_json::from_value(value).map_err(|_| DocError::Damaged)
    }

    pub fn seal(&self, key: &SyncKey) -> Result<Vec<u8>, crypto::Error> {
        let plain =
            zeroize::Zeroizing::new(serde_json::to_vec(self).map_err(|_| crypto::Error::Damaged)?);
        key.seal(Purpose::Document, &plain)
    }

    /// The live items, without the tombstones.
    pub fn values(&self) -> Items {
        self.items
            .iter()
            .filter_map(|(key, entry)| Some((key.clone(), entry.value.clone()?)))
            .collect()
    }
}

/// What a device knows of one item.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// [`hash`] of the value as the device keeps it; empty for none.
    pub hash: String,
    /// [`hash`] of the document's value it stands for, when the device keeps
    /// it in another form (see [`State::settle`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// When that value was set, or first noticed.
    pub at: i64,
}

impl Known {
    fn doc_hash(&self) -> &str {
        self.doc.as_deref().unwrap_or(&self.hash)
    }
}

/// What one device remembers between synchronisations. Private to it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// This device's id in the document.
    pub device: String,
    /// What it agreed on with the document at its last synchronisation.
    pub synced: BTreeMap<String, Known>,
    /// Local changes noticed since, with when each was first seen.
    pub pending: BTreeMap<String, Known>,
    /// Its last synchronisation; 0 before the first.
    pub last_sync: i64,
}

impl State {
    pub fn new(device: String) -> Self {
        Self {
            device,
            ..Self::default()
        }
    }

    /// Notes what changed locally since the last synchronisation. Called
    /// whenever the items may have changed (after a save, say), it dates
    /// each change from when it was made rather than from the next round,
    /// which is what makes the latest change win.
    pub fn observe(&mut self, local: &Items, now: i64) {
        let keys: BTreeSet<String> = local
            .keys()
            .chain(self.synced.keys())
            .chain(self.pending.keys())
            .cloned()
            .collect();
        for key in keys {
            let hash = hash(local.get(&key));
            let synced = self
                .synced
                .get(&key)
                .map_or("", |known| known.hash.as_str());
            if hash == synced {
                self.pending.remove(&key);
            } else if self
                .pending
                .get(&key)
                .is_none_or(|known| known.hash != hash)
            {
                self.pending.insert(
                    key,
                    Known {
                        hash,
                        doc: None,
                        at: now,
                    },
                );
            }
        }
    }

    /// Whether some local change waits for the next synchronisation.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// After the changes of a round were applied: an item the device keeps
    /// in a form of its own (a newer version's field it does not know, say)
    /// is recorded as it is kept, so that it does not look changed locally
    /// and go back to the document without that field.
    pub fn settle(&mut self, applied: &[String], local: &Items) {
        for key in applied {
            if let Some(known) = self.synced.get_mut(key) {
                let kept = hash(local.get(key));
                if kept != known.hash {
                    known.doc = Some(std::mem::replace(&mut known.hash, kept));
                }
            }
        }
    }
}

/// The result of a round of [`reconcile`].
#[derive(Debug)]
pub struct Outcome {
    /// The document as it must now be.
    pub doc: Doc,
    /// Whether it differs from the one read, and must be written.
    pub upload: bool,
    /// The local changes to make: a value to set, or None to delete.
    pub apply: Vec<(String, Option<Value>)>,
    /// The device's state, to keep once the document is written (or right
    /// away when nothing needs writing), and after [`State::settle`].
    pub state: State,
}

/// Merges a device's `local` items with the `remote` document (None when
/// there is none yet). `me` describes the device in the document.
pub fn reconcile(
    state: &State,
    local: &Items,
    remote: Option<&Doc>,
    me: &Device,
    now: i64,
) -> Outcome {
    let mut state = state.clone();
    state.observe(local, now);
    let joining = state.last_sync == 0;
    let mut doc = remote.cloned().unwrap_or_else(Doc::new);
    doc.format = FORMAT;
    let mut upload = remote.is_none();
    let mut apply = Vec::new();

    let keys: BTreeSet<String> = local
        .keys()
        .chain(state.synced.keys())
        .chain(doc.items.keys())
        .cloned()
        .collect();
    for key in keys {
        let local_value = local.get(&key);
        let local_hash = hash(local_value);
        let synced = state.synced.get(&key).cloned().unwrap_or_default();
        let pending = state.pending.get(&key).cloned();
        let entry = doc.items.get(&key).cloned();
        let remote_hash = entry.as_ref().map(|entry| hash(entry.value.as_ref()));
        // Changed since the last round, and not an older value coming back.
        let remote_changed = match (&entry, &remote_hash) {
            (Some(entry), Some(remote_hash)) => {
                remote_hash != synced.doc_hash() && entry.at > synced.at
            }
            _ => false,
        };

        let take_remote = match (&pending, &entry) {
            (Some(pending), Some(entry)) if remote_changed => {
                remote_hash.as_deref() == Some(local_hash.as_str())
                    || joining
                    || entry.at > pending.at
                    || (entry.at == pending.at && entry.by > state.device)
            }
            (Some(_), _) => false,
            (None, _) => remote_changed,
        };

        if take_remote {
            let entry = entry.expect("only a remote entry can be taken");
            let remote_hash = remote_hash.expect("taken with its hash");
            if remote_hash != local_hash {
                apply.push((key.clone(), entry.value.clone()));
            }
            state.synced.insert(
                key,
                Known {
                    hash: remote_hash,
                    doc: None,
                    at: entry.at,
                },
            );
            continue;
        }

        // The local value stands, changed or not: make sure the document
        // holds it. Unchanged here, it may hold it in a fuller form.
        let at = pending.as_ref().map_or(synced.at, |pending| pending.at);
        let as_kept = pending.is_none() && remote_hash.as_deref() == Some(synced.doc_hash());
        let same = remote_hash.as_deref() == Some(local_hash.as_str()) || as_kept;
        let nothing_to_delete =
            local_value.is_none() && entry.as_ref().is_none_or(|entry| entry.value.is_none());
        if !same && !nothing_to_delete {
            doc.items.insert(
                key.clone(),
                Entry {
                    at,
                    by: state.device.clone(),
                    value: local_value.cloned(),
                },
            );
            upload = true;
        }
        let at = match (&entry, same) {
            (Some(entry), true) => entry.at,
            _ => at,
        };
        let doc = as_kept.then(|| synced.doc.clone()).flatten();
        state.synced.insert(
            key,
            Known {
                hash: local_hash,
                doc,
                at,
            },
        );
    }

    // Tombstones are dropped after a while, here and in the document.
    let forget = now - TOMBSTONE_DAYS * DAY_MS;
    let before = doc.items.len();
    doc.items
        .retain(|_, entry| entry.value.is_some() || entry.at >= forget);
    upload |= doc.items.len() != before;
    state.synced.retain(|key, known| {
        !known.hash.is_empty() || known.at >= forget || doc.items.contains_key(key)
    });

    // A device silent for as long is gone (unpaired, reinstalled).
    let before = doc.devices.len();
    doc.devices
        .retain(|id, device| *id == state.device || device.seen >= forget);
    upload |= doc.devices.len() != before;

    let listed = doc.devices.get(&state.device);
    if upload
        || listed.is_none_or(|device| {
            device.name != me.name
                || device.platform != me.platform
                || now - device.seen > SEEN_EVERY_MS
        })
    {
        doc.devices.insert(
            state.device.clone(),
            Device {
                seen: now,
                ..me.clone()
            },
        );
        upload = true;
    }

    state.pending.clear();
    state.last_sync = now;
    Outcome {
        doc,
        upload,
        apply,
        state,
    }
}

/// A short hash of a value, the same whatever the order of its fields;
/// empty for no value.
pub fn hash(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let mut text = String::new();
    canonical(value, &mut text);
    data_encoding::HEXLOWER.encode(&Sha256::digest(text.as_bytes())[..16])
}

/// JSON with the fields of every object sorted.
fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut fields: Vec<(&String, &Value)> = map.iter().collect();
            fields.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            for (index, (name, value)) in fields.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(name.clone()).to_string());
                out.push(':');
                canonical(value, out);
            }
            out.push('}');
        }
        Value::Array(values) => {
            out.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                canonical(value, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// A new device id: 16 hexadecimal digits.
pub fn new_device_id() -> String {
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        bytes = crate::now_ms().to_le_bytes();
    }
    data_encoding::HEXLOWER.encode(&bytes)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A device with its items and state, synchronising through `remote`.
    struct Phone {
        items: Items,
        state: State,
        me: Device,
        uploads: usize,
    }

    impl Phone {
        fn new(id: &str) -> Self {
            Self {
                items: Items::new(),
                state: State::new(id.to_owned()),
                me: Device {
                    name: id.to_owned(),
                    platform: "test".to_owned(),
                    seen: 0,
                },
                uploads: 0,
            }
        }

        fn set(&mut self, key: &str, value: Value, now: i64) {
            self.items.insert(key.to_owned(), value);
            self.state.observe(&self.items, now);
        }

        fn remove(&mut self, key: &str, now: i64) {
            self.items.remove(key);
            self.state.observe(&self.items, now);
        }

        fn sync(&mut self, remote: &mut Option<Doc>, now: i64) {
            let outcome = reconcile(&self.state, &self.items, remote.as_ref(), &self.me, now);
            let mut applied = Vec::new();
            for (key, value) in outcome.apply {
                match value {
                    Some(value) => self.items.insert(key.clone(), value),
                    None => self.items.remove(&key),
                };
                applied.push(key);
            }
            self.state = outcome.state;
            self.state.settle(&applied, &self.items);
            if outcome.upload {
                self.uploads += 1;
                *remote = Some(outcome.doc);
            }
        }

        fn get(&self, key: &str) -> Option<&Value> {
            self.items.get(key)
        }
    }

    #[test]
    fn a_new_device_gets_everything_and_writes_nothing_back() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        pc.set("profile/a", json!({"name": "A"}), 10);
        pc.set("secret/a", json!("hunter2"), 10);
        pc.sync(&mut remote, 20);
        assert_eq!(pc.uploads, 1);

        let mut phone = Phone::new("phone");
        phone.sync(&mut remote, 30);
        assert_eq!(phone.get("profile/a"), Some(&json!({"name": "A"})));
        assert_eq!(phone.get("secret/a"), Some(&json!("hunter2")));
        // Only to list itself among the devices.
        assert_eq!(phone.uploads, 1);
        phone.sync(&mut remote, 40);
        pc.sync(&mut remote, 50);
        assert_eq!(
            (phone.uploads, pc.uploads),
            (1, 1),
            "quiet rounds write nothing"
        );
    }

    #[test]
    fn changes_to_different_items_both_arrive() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        let mut phone = Phone::new("phone");
        pc.set("profile/a", json!(1), 10);
        pc.sync(&mut remote, 11);
        phone.sync(&mut remote, 12);

        pc.set("profile/a", json!(2), 20);
        phone.set("profile/b", json!("b"), 21);
        pc.sync(&mut remote, 30);
        phone.sync(&mut remote, 31);
        pc.sync(&mut remote, 32);
        for device in [&pc, &phone] {
            assert_eq!(device.get("profile/a"), Some(&json!(2)));
            assert_eq!(device.get("profile/b"), Some(&json!("b")));
        }
    }

    #[test]
    fn the_latest_change_wins_whoever_syncs_last() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        let mut phone = Phone::new("phone");
        pc.set("monitor", json!({"disk": 85}), 10);
        pc.sync(&mut remote, 11);
        phone.sync(&mut remote, 12);

        // The phone changes it later, but the computer syncs after it.
        pc.set("monitor", json!({"disk": 90}), 20);
        phone.set("monitor", json!({"disk": 95}), 25);
        phone.sync(&mut remote, 30);
        pc.sync(&mut remote, 40);
        phone.sync(&mut remote, 50);
        assert_eq!(pc.get("monitor"), Some(&json!({"disk": 95})));
        assert_eq!(phone.get("monitor"), Some(&json!({"disk": 95})));
    }

    #[test]
    fn a_deletion_spreads_and_is_not_undone() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        let mut phone = Phone::new("phone");
        pc.set("profile/a", json!("A"), 10);
        pc.set("profile/b", json!("B"), 10);
        pc.sync(&mut remote, 11);
        phone.sync(&mut remote, 12);

        phone.remove("profile/a", 20);
        phone.sync(&mut remote, 21);
        pc.sync(&mut remote, 22);
        assert_eq!(pc.get("profile/a"), None);
        assert_eq!(pc.get("profile/b"), Some(&json!("B")));
        phone.sync(&mut remote, 23);
        assert_eq!(phone.get("profile/a"), None);
        let doc = remote.as_ref().unwrap();
        assert!(
            doc.items["profile/a"].value.is_none(),
            "kept as a tombstone"
        );
        assert!(!doc.values().contains_key("profile/a"));
    }

    #[test]
    fn tombstones_go_after_a_while() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        pc.set("profile/a", json!("A"), 10);
        pc.sync(&mut remote, 11);
        pc.remove("profile/a", 20);
        pc.sync(&mut remote, 21);
        assert!(remote.as_ref().unwrap().items.contains_key("profile/a"));
        pc.sync(&mut remote, 21 + TOMBSTONE_DAYS * DAY_MS + 1);
        assert!(!remote.as_ref().unwrap().items.contains_key("profile/a"));
        assert!(!pc.state.synced.contains_key("profile/a"));
    }

    #[test]
    fn silent_devices_are_forgotten() {
        let mut remote = None;
        let mut old = Phone::new("old");
        old.sync(&mut remote, 10);
        let mut pc = Phone::new("pc");
        pc.sync(&mut remote, 20);
        assert_eq!(remote.as_ref().unwrap().devices.len(), 2);
        pc.sync(&mut remote, 20 + TOMBSTONE_DAYS * DAY_MS);
        assert_eq!(remote.as_ref().unwrap().devices.len(), 1);
        assert!(remote.as_ref().unwrap().devices.contains_key("pc"));
    }

    #[test]
    fn a_lost_write_heals_instead_of_spreading() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        let mut phone = Phone::new("phone");
        pc.set("profile/a", json!(1), 10);
        pc.sync(&mut remote, 11);
        phone.sync(&mut remote, 12);
        let before = remote.clone();

        // The phone writes a change, then the computer overwrites the file
        // with what it read before the phone's write.
        phone.set("profile/a", json!(2), 20);
        phone.sync(&mut remote, 21);
        let mut stale = before.unwrap();
        stale.devices.clear();
        remote = Some(stale);

        phone.sync(&mut remote, 30);
        assert_eq!(
            phone.get("profile/a"),
            Some(&json!(2)),
            "the older value is not taken"
        );
        pc.sync(&mut remote, 31);
        assert_eq!(pc.get("profile/a"), Some(&json!(2)));
    }

    #[test]
    fn a_joining_computer_does_not_overwrite_newer_values() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        pc.set("profile/a", json!("new"), 10);
        pc.sync(&mut remote, 11);

        // A second computer with an old copy of the same connection, and one
        // of its own.
        let mut laptop = Phone::new("laptop");
        laptop.set("profile/a", json!("old"), 50);
        laptop.set("profile/z", json!("mine"), 50);
        laptop.sync(&mut remote, 60);
        assert_eq!(laptop.get("profile/a"), Some(&json!("new")));
        pc.sync(&mut remote, 70);
        assert_eq!(pc.get("profile/z"), Some(&json!("mine")));
    }

    #[test]
    fn a_value_kept_in_another_form_does_not_bounce_back() {
        let mut remote = None;
        let mut pc = Phone::new("pc");
        pc.set("profile/a", json!({"name": "A", "newer_field": true}), 10);
        pc.sync(&mut remote, 11);

        // An older build drops the field it does not know when it stores it.
        let mut old = Phone::new("old");
        let outcome = reconcile(&old.state, &old.items, remote.as_ref(), &old.me, 20);
        for (key, _) in &outcome.apply {
            old.items.insert(key.clone(), json!({"name": "A"}));
        }
        old.state = outcome.state;
        old.state.settle(&["profile/a".to_owned()], &old.items);
        remote = Some(outcome.doc);

        old.sync(&mut remote, 30);
        assert_eq!(
            remote.as_ref().unwrap().items["profile/a"].value,
            Some(json!({"name": "A", "newer_field": true}))
        );
    }

    #[test]
    fn hashes_ignore_the_order_of_fields() {
        let a: Value = serde_json::from_str(r#"{"b": 1, "a": [true, {"y": 2, "x": 1}]}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"a": [true, {"x": 1, "y": 2}], "b": 1}"#).unwrap();
        assert_eq!(hash(Some(&a)), hash(Some(&b)));
        assert_ne!(hash(Some(&a)), hash(Some(&json!({"b": 1}))));
        assert_eq!(hash(None), "");
    }

    #[test]
    fn the_document_goes_through_its_envelope() {
        let key = SyncKey::generate().unwrap();
        let mut doc = Doc::new();
        doc.items.insert(
            "profile/a".to_owned(),
            Entry {
                at: 1,
                by: "pc".to_owned(),
                value: Some(json!({"name": "A"})),
            },
        );
        let sealed = doc.seal(&key).unwrap();
        assert_eq!(Doc::open(&key, &sealed).unwrap(), doc);

        let newer = key
            .seal(Purpose::Document, br#"{"format": 99, "items": {}}"#)
            .unwrap();
        assert_eq!(Doc::open(&key, &newer).unwrap_err(), DocError::TooNew(99));
        let other = SyncKey::generate().unwrap();
        assert_eq!(
            Doc::open(&other, &sealed).unwrap_err(),
            DocError::Crypto(crypto::Error::OtherKey)
        );
    }
}
