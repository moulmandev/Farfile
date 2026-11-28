//! What the synchronisation keeps of SSH keys on this computer: the private
//! key files that came from another device, and the host keys the other
//! devices trust.
//!
//! A synchronised key file is written under the config folder
//! (`synced-keys/`), and only used when the path the connection names does
//! not exist here: the connection keeps that path, so that the computer it
//! came from still finds its own file, and this one connects all the same
//! (see [`usable`], called where the SSH settings are put together).
//!
//! Host keys travel as SHA-256 fingerprints, for the phones to check before
//! logging in. Those of the other devices are kept apart
//! (`sync-known-hosts.json`), never in a known_hosts file: they only go
//! back into the next rounds, so that two computers with different
//! known_hosts files add up instead of erasing each other's.
//!
//! Script runs and tests keep all of it in memory or in a folder of the
//! temp directory: the user's config folder is theirs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::dev;

/// Private key files are small; anything bigger is not one (as for the
/// encrypted export).
pub const MAX_KEY_FILE: u64 = crate::hosts::vault::MAX_KEY_FILE;

/// Whose key file it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner<'a> {
    Profile(&'a str),
    Identity(&'a str),
}

impl Owner<'_> {
    fn file_name(&self) -> String {
        let (kind, id) = match self {
            Self::Profile(id) => ("profile", id),
            Self::Identity(id) => ("identity", id),
        };
        let id: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        format!("{kind}-{id}")
    }
}

/// A key file as it travels: `{ "name", "content" }`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyFile {
    /// Its file name where it came from.
    pub name: String,
    pub content: String,
}

/// Where synchronised key files go: the config folder, or a folder of the
/// temp directory for script runs and tests.
fn folder() -> Option<PathBuf> {
    if dev::active() || cfg!(test) {
        return Some(std::env::temp_dir().join(format!("s3viewer-dev-synced-keys-{}", std::process::id())));
    }
    let dirs = directories::ProjectDirs::from("", "", crate::APP_ID)?;
    Some(dirs.config_dir().join("synced-keys"))
}

/// The synchronised copy of a key, wherever it is or would be.
pub fn copy_path(owner: Owner) -> Option<PathBuf> {
    Some(folder()?.join(owner.file_name()))
}

/// The key file to log in with: the one named when it exists here, else
/// its synchronised copy when there is one.
pub fn usable(path: &Path, owner: Owner) -> PathBuf {
    if path.exists() {
        return path.to_path_buf();
    }
    match copy_path(owner) {
        Some(copy) if copy.is_file() => copy,
        _ => path.to_path_buf(),
    }
}

/// The key file of a connection or an identity, to send: the one named, or
/// else the synchronised copy, so that a computer that only has the copy
/// does not look as if it had deleted it.
pub fn read(key_path: &str, owner: Owner) -> Option<KeyFile> {
    let named = key_path.trim();
    if named.is_empty() {
        return None;
    }
    let path = usable(Path::new(named), owner);
    let metadata = std::fs::metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_KEY_FILE {
        return None;
    }
    let content = std::fs::read_to_string(&path).ok()?;
    let name = Path::new(named)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(KeyFile { name, content })
}

/// Keeps a key file that came from another device, unless the path its
/// connection names exists here (that file is the one used). Returns the
/// key file as this computer will send it back: its own when it has one.
pub fn receive(key_path: &str, owner: Owner, key: &KeyFile) -> Result<KeyFile> {
    let named = key_path.trim();
    if !named.is_empty() && Path::new(named).is_file() {
        return Ok(read(named, owner).unwrap_or_else(|| key.clone()));
    }
    let path = copy_path(owner).context("no config folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    write_private(&path, key.content.as_bytes())?;
    Ok(key.clone())
}

/// Forgets the synchronised copy.
pub fn forget(owner: Owner) {
    if let Some(path) = copy_path(owner) {
        let _ = std::fs::remove_file(path);
    }
}

/// Writes a file that only this account may read: mode 600 on Unix; on
/// Windows the config folder is already the user's alone.
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes).with_context(|| format!("writing {}", temporary.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&temporary, path).with_context(|| format!("writing {}", path.display()))
}

/// `host:port`, the name of a host key item after its prefix.
pub fn host_name(host: &str, port: u16) -> String {
    format!("{}:{port}", host.trim().to_lowercase())
}

/// The fingerprint of the key this computer trusts for a host, from
/// Farfile's known_hosts then the user's OpenSSH one (only read). With
/// several keys, the one an SSH client is offered first: Ed25519, then
/// ECDSA, then RSA.
pub fn trusted(host: &str, port: u16) -> Option<String> {
    let mut files = Vec::new();
    if dev::active() || cfg!(test) {
        // Never the user's files from a script or a test.
        files.extend(std::env::var_os("S3V_DEV_KNOWN_HOSTS").map(PathBuf::from));
    } else {
        files.extend(crate::profiles::known_hosts_path());
        if let Some(home) = directories::UserDirs::new() {
            files.push(home.home_dir().join(".ssh").join("known_hosts"));
        }
    }
    files.iter().find_map(|file| trusted_in(host.trim(), port, file))
}

fn trusted_in(host: &str, port: u16, file: &Path) -> Option<String> {
    use russh::keys::{Algorithm, HashAlg};
    let keys = russh::keys::known_hosts::known_host_keys_path(host, port, file).ok()?;
    let rank = |algorithm: &Algorithm| match algorithm {
        Algorithm::Ed25519 => 0,
        Algorithm::Ecdsa { .. } => 1,
        Algorithm::Rsa { .. } => 2,
        _ => 3,
    };
    keys.iter()
        .rev()
        .min_by_key(|(_, key)| rank(&key.algorithm()))
        .map(|(_, key)| key.fingerprint(HashAlg::Sha256).to_string())
}

/// The host keys the other devices trust, by `host:port`.
static DEV_HOSTS: Mutex<Option<BTreeMap<String, String>>> = Mutex::new(None);

fn hosts_path() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", crate::APP_ID)?;
    Some(dirs.config_dir().join("sync-known-hosts.json"))
}

pub fn synced_hosts() -> BTreeMap<String, String> {
    if dev::active() || cfg!(test) {
        return lock(&DEV_HOSTS).clone().unwrap_or_default();
    }
    hosts_path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn set_synced_host(name: &str, fingerprint: Option<&str>) {
    let mut hosts = synced_hosts();
    match fingerprint {
        Some(fingerprint) => hosts.insert(name.to_owned(), fingerprint.to_owned()),
        None => hosts.remove(name),
    };
    if dev::active() || cfg!(test) {
        *lock(&DEV_HOSTS) = Some(hosts);
        return;
    }
    let Some(path) = hosts_path() else { return };
    if let (Some(dir), Ok(bytes)) = (path.parent(), serde_json::to_vec_pretty(&hosts)) {
        let _ = std::fs::create_dir_all(dir);
        let _ = write_private(&path, &bytes);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_key_file_falls_back_on_its_synchronised_copy() {
        let owner = Owner::Profile("fallback-test");
        forget(owner);
        let missing = std::env::temp_dir().join("s3viewer-no-such-key").join("id_ed25519");
        assert_eq!(usable(&missing, owner), missing, "no copy: the path as named");
        assert_eq!(read(&missing.display().to_string(), owner), None);

        let key = KeyFile {
            name: "id_ed25519".to_owned(),
            content: "-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\n".to_owned(),
        };
        let kept = receive(&missing.display().to_string(), owner, &key).unwrap();
        assert_eq!(kept, key);
        let copy = copy_path(owner).unwrap();
        assert_eq!(usable(&missing, owner), copy);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), key.content);
        // Sent back as it came, under the name the connection gives it.
        assert_eq!(read(&missing.display().to_string(), owner), Some(key.clone()));

        // A file that exists is the one used, and the one sent.
        let own = copy.with_file_name("own-key");
        std::fs::write(&own, "mine").unwrap();
        assert_eq!(usable(&own, owner), own);
        let kept = receive(&own.display().to_string(), owner, &key).unwrap();
        assert_eq!(kept.content, "mine");
        let _ = std::fs::remove_file(own);
        forget(owner);
        assert_eq!(usable(&missing, owner), missing);
    }

    #[test]
    fn host_keys_are_read_from_a_known_hosts_file() {
        let dir = std::env::temp_dir().join(format!("s3viewer-known-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("known_hosts");
        let ed25519 = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        std::fs::write(&file, format!("[lords.example.com]:2222 ssh-ed25519 {ed25519}\nother.example.com ssh-ed25519 {ed25519}\n")).unwrap();
        let print = trusted_in("lords.example.com", 2222, &file).unwrap();
        assert!(print.starts_with("SHA256:"), "{print}");
        assert_eq!(trusted_in("other.example.com", 22, &file), Some(print));
        assert_eq!(trusted_in("lords.example.com", 22, &file), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
