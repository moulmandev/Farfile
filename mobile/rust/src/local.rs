//! What the phone keeps in its data folder:
//! - `sync-state.json`: its device id and what it last agreed on with the
//!   document (hashes and dates only, nothing secret), and the devices last
//!   seen in it;
//! - `items.bin`: the synchronised items, secrets included, sealed with the
//!   key of the pairing ([`Purpose::LocalCopy`]).
//!
//! Kept out of [`crate::api`], which flutter_rust_bridge turns into Dart.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use farfile_core::crypto::{Purpose, SyncKey};
use farfile_core::doc::{self, Device, Items, State};
use farfile_core::pairing::Pairing;
use serde_json::Value;

use crate::api::sync::DeviceInfo;

pub const USER_AGENT: &str = concat!("Farfile-mobile/", env!("CARGO_PKG_VERSION"));

pub fn open(code: &str) -> Result<(Pairing, SyncKey)> {
    let pairing = Pairing::decode(code).map_err(|error| anyhow!("pairing code: {error}"))?;
    let key = pairing
        .key()
        .ok_or_else(|| anyhow!("pairing code: no key"))?;
    Ok((pairing, key))
}

pub fn provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    std::sync::Arc::new(rustls::crypto::ring::default_provider())
}

const STATE_FILE: &str = "sync-state.json";
const ITEMS_FILE: &str = "items.bin";

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The id of the key it goes with: another pairing starts afresh.
    pub key_id: String,
    pub state: State,
    pub devices: BTreeMap<String, Device>,
}

pub struct Local {
    dir: PathBuf,
    key: SyncKey,
}

impl Local {
    pub fn new(dir: &str, key: SyncKey) -> Self {
        Self {
            dir: PathBuf::from(dir),
            key,
        }
    }

    pub fn load_state(&self) -> Result<Saved> {
        let path = self.dir.join(STATE_FILE);
        let fresh = || Saved {
            key_id: self.key.id_hex(),
            state: State::new(doc::new_device_id()),
            devices: BTreeMap::new(),
        };
        let saved: Saved = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| fresh()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => fresh(),
            Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
        };
        if saved.key_id != self.key.id_hex() || saved.state.device.is_empty() {
            return Ok(fresh());
        }
        Ok(saved)
    }

    pub fn save_state(&self, saved: &Saved) -> Result<()> {
        write_atomic(
            &self.dir.join(STATE_FILE),
            &serde_json::to_vec_pretty(saved)?,
        )
    }

    /// The items kept, none when the copy is missing, of another key or
    /// unreadable (the next round fetches them again).
    pub fn load_items(&self) -> Result<Items> {
        let path = self.dir.join(ITEMS_FILE);
        let sealed = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Items::new()),
            Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
        };
        let Ok(plain) = self.key.open(Purpose::LocalCopy, &sealed) else {
            return Ok(Items::new());
        };
        let value: Value = serde_json::from_slice(&plain).unwrap_or(Value::Null);
        Ok(match value {
            Value::Object(map) => map.into_iter().collect(),
            _ => Items::new(),
        })
    }

    pub fn save_items(&self, items: &Items) -> Result<()> {
        let plain = zeroize_vec(serde_json::to_vec(items)?);
        let sealed = self.key.seal(Purpose::LocalCopy, &plain)?;
        write_atomic(&self.dir.join(ITEMS_FILE), &sealed)
    }
}

fn zeroize_vec(bytes: Vec<u8>) -> farfile_core::crypto::Plain {
    farfile_core::crypto::Plain::new(bytes)
}

/// Writes next to the file, then puts it in place: a phone switched off
/// halfway leaves the old file whole.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes).with_context(|| format!("writing {}", temporary.display()))?;
    fs::rename(&temporary, path).with_context(|| format!("writing {}", path.display()))
}

/// Forgets everything kept in the data folder.
pub fn forget(data_dir: &str) -> Result<()> {
    for name in [STATE_FILE, ITEMS_FILE] {
        let path = Path::new(data_dir).join(name);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| format!("removing {}", path.display()))
            }
        }
    }
    Ok(())
}

pub fn devices(saved: &Saved) -> Vec<DeviceInfo> {
    let mut list: Vec<DeviceInfo> = saved
        .devices
        .iter()
        .map(|(id, device)| DeviceInfo {
            id: id.clone(),
            name: device.name.clone(),
            platform: device.platform.clone(),
            seen: device.seen,
            this_device: *id == saved.state.device,
        })
        .collect();
    list.sort_by(|a, b| b.this_device.cmp(&a.this_device).then(b.seen.cmp(&a.seen)));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_copy_is_sealed_and_tied_to_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let key = SyncKey::generate().unwrap();
        let local = Local::new(dir.path().to_str().unwrap(), key.clone());
        let mut items = Items::new();
        items.insert("secret/p1".to_owned(), Value::String("hunter2".to_owned()));
        local.save_items(&items).unwrap();
        let on_disk = fs::read(dir.path().join(ITEMS_FILE)).unwrap();
        assert!(!String::from_utf8_lossy(&on_disk).contains("hunter2"));
        assert_eq!(local.load_items().unwrap(), items);

        let other = Local::new(dir.path().to_str().unwrap(), SyncKey::generate().unwrap());
        assert!(other.load_items().unwrap().is_empty());

        let saved = local.load_state().unwrap();
        local.save_state(&saved).unwrap();
        assert_eq!(local.load_state().unwrap().state.device, saved.state.device);
        assert_ne!(
            other.load_state().unwrap().state.device,
            saved.state.device,
            "another pairing starts afresh"
        );

        forget(dir.path().to_str().unwrap()).unwrap();
        assert!(local.load_items().unwrap().is_empty());
        forget(dir.path().to_str().unwrap()).unwrap();
    }
}
