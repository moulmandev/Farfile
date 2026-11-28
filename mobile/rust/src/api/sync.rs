//! Pairing with a computer, and keeping a copy of the synchronised
//! connections and settings (see [`crate::local`] for what is kept).

use std::collections::BTreeMap;

use anyhow::{anyhow, Context, Result};
use farfile_core::doc::{self, Device};
use farfile_core::items::{self, MonitorView, ProfileView};
use farfile_core::pairing::Pairing;
use farfile_core::store::Store;

use crate::local::{open, provider, Local, USER_AGENT};

/// What a pairing code says, to show before joining.
pub struct PairingInfo {
    /// The computer that made it.
    pub from: String,
    /// Where the settings are kept, without credentials.
    pub store: String,
    /// A short name of the key, the same on every paired device.
    pub key_id: String,
    /// The ntfy server of the alerts; None when they are off.
    pub push_server: Option<String>,
}

/// Reads a pairing code (from the QR code, or pasted).
#[flutter_rust_bridge::frb(sync)]
pub fn read_pairing(code: String) -> Result<PairingInfo> {
    let pairing = Pairing::decode(&code).map_err(|error| anyhow!("{error}"))?;
    let key = pairing.key().ok_or_else(|| anyhow!("no key in the code"))?;
    Ok(PairingInfo {
        from: pairing.from.clone(),
        store: pairing.store.describe(),
        key_id: key.id_hex(),
        push_server: pairing.push.map(|push| push.server),
    })
}

/// A device that synchronises, as the document lists it.
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    /// Its last synchronisation that wrote (ms since 1970).
    pub seen: i64,
    pub this_device: bool,
}

/// What a round did.
pub struct SyncReport {
    /// Items that changed on this phone.
    pub changed: u32,
    /// Whether the document was written.
    pub uploaded: bool,
    /// When (ms since 1970).
    pub at: i64,
    pub connections: u32,
    pub devices: Vec<DeviceInfo>,
}

/// Synchronises with the store of the pairing: takes what changed there,
/// sends what changed here, and lists the phone among the devices.
pub fn sync_now(
    code: String,
    data_dir: String,
    device_name: String,
    platform: String,
) -> Result<SyncReport> {
    let (pairing, key) = open(&code)?;
    let local = Local::new(&data_dir, key.clone());
    let mut saved = local.load_state()?;
    let mut items = local.load_items()?;

    let store = Store::open(pairing.store.clone(), provider(), USER_AGENT)?;
    let remote = store.read_doc(&key)?;
    let me = Device {
        name: device_name,
        platform,
        seen: 0,
    };
    let now = farfile_core::now_ms();
    let outcome = doc::reconcile(&saved.state, &items, remote.as_ref(), &me, now);

    let mut applied = Vec::new();
    for (name, value) in &outcome.apply {
        match value {
            Some(value) => items.insert(name.clone(), value.clone()),
            None => items.remove(name),
        };
        applied.push(name.clone());
    }
    if outcome.upload {
        store
            .write_doc(&key, &outcome.doc)
            .context("writing the synchronised settings")?;
    }
    if !applied.is_empty() {
        local.save_items(&items)?;
    }
    saved.state = outcome.state;
    saved.state.settle(&applied, &items);
    saved.devices = outcome.doc.devices.clone();
    local.save_state(&saved)?;

    Ok(SyncReport {
        changed: applied.len() as u32,
        uploaded: outcome.upload,
        at: now,
        connections: items::profiles(&items).len() as u32,
        devices: crate::local::devices(&saved),
    })
}

/// The devices seen at the last synchronisation.
pub fn known_devices(code: String, data_dir: String) -> Result<Vec<DeviceInfo>> {
    let (_, key) = open(&code)?;
    Ok(crate::local::devices(
        &Local::new(&data_dir, key).load_state()?,
    ))
}

/// A synchronised connection, as the phone shows it.
pub struct Connection {
    pub id: String,
    pub title: String,
    /// `s3`, `sftp` or `ftp`.
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub region: String,
    pub initial_path: String,
    pub folder: String,
    pub favorite: bool,
    /// The desktop's colour name (`red`, `blue`…), empty for none.
    pub color: String,
    pub tags: Vec<String>,
    /// Its secret came along.
    pub has_secret: bool,
    /// Watched on the dashboard.
    pub watched: bool,
}

/// The synchronised connections, by folder then name.
pub fn connections(code: String, data_dir: String) -> Result<Vec<Connection>> {
    let (_, key) = open(&code)?;
    let items = Local::new(&data_dir, key).load_items()?;
    let monitor = MonitorView::read(&items);
    Ok(items::profiles(&items)
        .into_iter()
        .map(|view| connection(view, &monitor))
        .collect())
}

/// The watched servers, in the order of the dashboard.
pub fn watched_servers(code: String, data_dir: String) -> Result<Vec<Connection>> {
    let (_, key) = open(&code)?;
    let items = Local::new(&data_dir, key).load_items()?;
    let monitor = MonitorView::read(&items);
    let mut by_id: BTreeMap<String, ProfileView> = items::profiles(&items)
        .into_iter()
        .map(|view| (view.id.clone(), view))
        .collect();
    Ok(monitor
        .watched
        .iter()
        .filter_map(|id| by_id.remove(id))
        .map(|view| connection(view, &monitor))
        .collect())
}

fn connection(view: ProfileView, monitor: &MonitorView) -> Connection {
    Connection {
        title: view.title(),
        watched: monitor.watched.contains(&view.id),
        id: view.id,
        protocol: view.protocol,
        host: view.endpoint,
        port: view.port,
        user: view.user,
        region: view.region,
        initial_path: view.initial_path,
        folder: view.folder,
        favorite: view.favorite,
        color: view.color,
        tags: view.tags,
        has_secret: view.has_secret,
    }
}

/// Unpairs: forgets everything kept in the data folder.
pub fn forget(data_dir: String) -> Result<()> {
    crate::local::forget(&data_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads, as the phone, what a computer wrote: `S3V_TEST_PAIRING` is
    /// the pairing code of a store the desktop synchronised into (for
    /// instance a script run with `S3V_DEV_SYNC`).
    #[test]
    #[ignore]
    fn a_store_written_by_the_desktop_reads_here() {
        let code = std::env::var("S3V_TEST_PAIRING").expect("S3V_TEST_PAIRING=farfile://pair#…");
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().to_str().unwrap().to_owned();
        let report = sync_now(
            code.clone(),
            data_dir.clone(),
            "Test phone".to_owned(),
            "android".to_owned(),
        )
        .unwrap();
        assert!(report.connections > 0, "the computer's connections arrive");
        let list = connections(code.clone(), data_dir.clone()).unwrap();
        assert_eq!(list.len() as u32, report.connections);
        assert!(list.iter().all(|connection| !connection.title.is_empty()));
        eprintln!(
            "{} connections, {} items, devices: {:?}",
            list.len(),
            report.changed,
            report
                .devices
                .iter()
                .map(|d| (&d.name, &d.platform))
                .collect::<Vec<_>>()
        );
        // A second round changes nothing.
        let again = sync_now(
            code,
            data_dir,
            "Test phone".to_owned(),
            "android".to_owned(),
        )
        .unwrap();
        assert_eq!((again.changed, again.uploaded), (0, false));
    }

    /// The settings kept in a folder of an SFTP server rather than a
    /// bucket: `S3V_TEST_MOBILE_SSH=user:password@host:port` (a throwaway
    /// linuxserver/openssh-server container).
    #[test]
    #[ignore]
    fn an_sftp_store_synchronises() {
        use farfile_core::crypto::SyncKey;
        use farfile_core::doc::{Doc, Entry};
        use farfile_core::store::StoreSpec;

        let spec = std::env::var("S3V_TEST_MOBILE_SSH")
            .expect("S3V_TEST_MOBILE_SSH=user:password@host:port");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let store = StoreSpec::Sftp {
            host: host.to_owned(),
            port: port.parse().unwrap(),
            user: user.to_owned(),
            password: password.to_owned(),
            private_key: String::new(),
            host_key: String::new(),
            path: format!("farfile-mobile-{}", doc::new_device_id()),
        };
        let key = SyncKey::generate().unwrap();
        let mut seeded = Doc::new();
        seeded.items.insert(
            "profile/p1".to_owned(),
            Entry {
                at: 1,
                by: "pc".to_owned(),
                value: Some(serde_json::json!({"name": "Lords", "protocol": "sftp", "endpoint": "lords.example.com"})),
            },
        );
        Store::open(store.clone(), provider(), "test")
            .unwrap()
            .write_doc(&key, &seeded)
            .unwrap();

        let code = Pairing::new("PC".to_owned(), store.clone(), &key, None).encode();
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().to_str().unwrap().to_owned();
        let report = sync_now(
            code.clone(),
            data_dir.clone(),
            "Test phone".to_owned(),
            "android".to_owned(),
        )
        .unwrap();
        assert_eq!(
            (report.changed, report.connections, report.uploaded),
            (1, 1, true)
        );
        assert_eq!(connections(code, data_dir).unwrap()[0].title, "Lords");
        // The phone wrote itself into the document on the server.
        let written = Store::open(store, provider(), "test")
            .unwrap()
            .read_doc(&key)
            .unwrap()
            .unwrap();
        assert!(written
            .devices
            .values()
            .any(|device| device.platform == "android"));
    }
}
