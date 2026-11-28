//! The phone's file browser: S3 buckets, SFTP and FTP folders of the
//! synchronised connections (see [`crate::remote`]). Browsing keeps one
//! connection per server; each transfer opens its own, and reports its
//! progress through a stream until it ends.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use farfile_core::files::{self, Kind};

use crate::frb_generated::StreamSink;
use crate::remote::{self, Failed};

/// Why a call failed: the kind the screens word, the details, and both keys
/// when a server's key changed.
#[derive(Clone, Debug, Default)]
pub struct FilesFailure {
    /// `host_key`, `login`, `unreachable`, `not_found`, `denied`,
    /// `cancelled`, `jump`, `agent`, `no_credentials`, `not_supported`,
    /// `missing` or `other`.
    pub kind: String,
    pub message: String,
    pub expected_key: String,
    pub seen_key: String,
}

impl From<Failed> for FilesFailure {
    fn from(failed: Failed) -> Self {
        Self {
            kind: failed.kind,
            message: failed.message,
            expected_key: failed.expected_key,
            seen_key: failed.seen_key,
        }
    }
}

/// An entry of a folder.
pub struct FileEntry {
    pub name: String,
    /// Its full path, as the other calls take it.
    pub path: String,
    /// `folder`, `file` or `link`.
    pub kind: String,
    /// In bytes; none for folders.
    pub size: Option<u64>,
    /// Unix seconds.
    pub modified: Option<i64>,
    /// `rwxr-xr-x`, when the server gives them.
    pub permissions: Option<String>,
}

fn entry(entry: files::Entry) -> FileEntry {
    FileEntry {
        name: entry.name,
        path: entry.path,
        kind: match entry.kind {
            Kind::Folder => "folder",
            Kind::File => "file",
            Kind::Link => "link",
        }
        .to_owned(),
        size: entry.size,
        modified: entry.modified,
        permissions: entry.permissions,
    }
}

fn kind(name: &str) -> Kind {
    match name {
        "folder" => Kind::Folder,
        "link" => Kind::Link,
        _ => Kind::File,
    }
}

/// Where the browser of a connection starts: the folder it names, else the
/// server's home (the list of buckets on S3).
pub fn files_start(code: String, data_dir: String, id: String) -> Result<String, FilesFailure> {
    let items = remote::items(&code, &data_dir)?;
    let named = remote::start_path(&items, &id);
    if !named.is_empty() {
        return Ok(if named.starts_with('/') {
            named
        } else {
            format!("/{named}")
        });
    }
    Ok(remote::browse(&code, &data_dir, &id, |remote| {
        remote.home()
    })?)
}

/// The entries of a folder, folders first then by name.
pub fn files_list(
    code: String,
    data_dir: String,
    id: String,
    path: String,
) -> Result<Vec<FileEntry>, FilesFailure> {
    let entries = remote::browse(&code, &data_dir, &id, |remote| remote.list(&path))?;
    Ok(entries.into_iter().map(entry).collect())
}

pub fn files_stat(
    code: String,
    data_dir: String,
    id: String,
    path: String,
) -> Result<FileEntry, FilesFailure> {
    Ok(entry(remote::browse(&code, &data_dir, &id, |remote| {
        remote.stat(&path)
    })?))
}

pub fn files_rename(
    code: String,
    data_dir: String,
    id: String,
    from: String,
    to: String,
) -> Result<(), FilesFailure> {
    Ok(remote::browse(&code, &data_dir, &id, |remote| {
        remote.rename(&from, &to)
    })?)
}

/// Deletes a file, or a folder with everything in it.
pub fn files_delete(
    code: String,
    data_dir: String,
    id: String,
    path: String,
    kind_name: String,
) -> Result<(), FilesFailure> {
    Ok(remote::browse(&code, &data_dir, &id, |remote| {
        remote.delete(&path, kind(&kind_name))
    })?)
}

pub fn files_create_folder(
    code: String,
    data_dir: String,
    id: String,
    path: String,
) -> Result<(), FilesFailure> {
    Ok(remote::browse(&code, &data_dir, &id, |remote| {
        remote.create_folder(&path)
    })?)
}

/// A link anyone can open for `seconds` (S3 only; none elsewhere).
pub fn files_share_link(
    code: String,
    data_dir: String,
    id: String,
    path: String,
    seconds: u64,
) -> Result<Option<String>, FilesFailure> {
    Ok(remote::browse(&code, &data_dir, &id, |remote| {
        remote.share_link(&path, seconds)
    })?)
}

/// Forgets the browsing connection of a server (none: all of them).
pub fn files_close(id: Option<String>) {
    remote::close(id.as_deref());
}

/// How far a transfer is.
pub struct TransferProgress {
    pub done: u64,
    /// None when the server does not say.
    pub total: Option<u64>,
}

/// Runs `work` on a connection of its own, telling `sink` its progress (at
/// most ten times a second) and stopping when [`files_cancel`] is called.
fn transfer(
    code: &str,
    data_dir: &str,
    id: &str,
    transfer: &str,
    sink: &StreamSink<TransferProgress>,
    work: impl FnOnce(&mut dyn files::Remote, files::Progress<'_>) -> anyhow::Result<()>,
) -> Result<(), FilesFailure> {
    let stop = remote::start_transfer(transfer);
    let result = (|| {
        let items = remote::items(code, data_dir)?;
        let mut connection = remote::connect(&items, data_dir, id)?;
        let mut told = Instant::now() - Duration::from_secs(1);
        let mut progress = |done: u64, total: Option<u64>| {
            if told.elapsed() >= Duration::from_millis(100) || total == Some(done) {
                told = Instant::now();
                let _ = sink.add(TransferProgress { done, total });
            }
            !stop.load(Ordering::Relaxed)
        };
        work(connection.as_mut(), &mut progress).map_err(Failed::from)
    })();
    remote::end_transfer(transfer);
    result.map_err(FilesFailure::from)
}

/// Downloads `path` to `local` (replaced). `transfer` names it for
/// [`files_cancel`].
pub fn files_download(
    code: String,
    data_dir: String,
    id: String,
    path: String,
    local: String,
    transfer_id: String,
    sink: StreamSink<TransferProgress>,
) -> Result<(), FilesFailure> {
    transfer(
        &code,
        &data_dir,
        &id,
        &transfer_id,
        &sink,
        |remote, progress| remote.download(&path, Path::new(&local), progress),
    )
}

/// Uploads `local` to `path` (replaced).
pub fn files_upload(
    code: String,
    data_dir: String,
    id: String,
    local: String,
    path: String,
    transfer_id: String,
    sink: StreamSink<TransferProgress>,
) -> Result<(), FilesFailure> {
    transfer(
        &code,
        &data_dir,
        &id,
        &transfer_id,
        &sink,
        |remote, progress| remote.upload(Path::new(&local), &path, progress),
    )
}

/// Stops a transfer; it ends with the kind `cancelled`.
#[flutter_rust_bridge::frb(sync)]
pub fn files_cancel(transfer_id: String) {
    remote::cancel_transfer(&transfer_id);
}

/// The kind of protocol of a connection: `s3`, `sftp`, `ftp`; empty when
/// it is not one the phone browses.
pub fn connection_protocol(
    code: String,
    data_dir: String,
    id: String,
) -> Result<String, FilesFailure> {
    let items = remote::items(&code, &data_dir)?;
    Ok(remote::protocol(&items, &id).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use farfile_core::crypto::SyncKey;
    use farfile_core::doc::{Doc, Entry};
    use farfile_core::pairing::Pairing;
    use farfile_core::store::{Store, StoreSpec};

    /// For trying the file browser and the terminal on an emulator: an S3
    /// connection, an SSH one (files and terminal) and an FTP one, kept in
    /// an SFTP store on the SSH server. `S3V_DEV_FILES` = `host from here,
    /// host from the phone,s3 port,s3 access key,s3 secret,ssh port,ftp port,
    /// user,password,code file` (the SSH and FTP servers share the login).
    #[test]
    #[ignore]
    fn dev_seed_files() {
        let spec = std::env::var("S3V_DEV_FILES").expect("S3V_DEV_FILES");
        let [here, phone, s3_port, access, secret, ssh_port, ftp_port, user, password, file] =
            spec.split(',').collect::<Vec<_>>()[..]
        else {
            panic!("ten fields expected");
        };
        let ssh_port: u16 = ssh_port.parse().unwrap();
        let ftp_port: u16 = ftp_port.parse().unwrap();
        let store = |host: &str| StoreSpec::Sftp {
            host: host.to_owned(),
            port: ssh_port,
            user: user.to_owned(),
            password: password.to_owned(),
            private_key: String::new(),
            host_key: String::new(),
            path: "farfile-files".to_owned(),
        };
        let key = SyncKey::generate().unwrap();
        let mut doc = Doc::new();
        for (name, value) in [
            (
                "profile/s3",
                serde_json::json!({"id": "s3", "name": "Stockage S3", "protocol": "s3",
                    "endpoint": format!("http://{phone}:{s3_port}"), "access_key": access,
                    "path_style": true, "folder": "Test"}),
            ),
            ("secret/s3", serde_json::json!(secret)),
            (
                "profile/ssh",
                serde_json::json!({"id": "ssh", "name": "Serveur SSH", "protocol": "sftp",
                    "endpoint": phone, "port": ssh_port, "access_key": user, "folder": "Test"}),
            ),
            ("secret/ssh", serde_json::json!(password)),
            (
                "profile/ftp",
                serde_json::json!({"id": "ftp", "name": "Serveur FTP", "protocol": "ftp",
                    "endpoint": phone, "port": ftp_port, "access_key": user, "folder": "Test"}),
            ),
            ("secret/ftp", serde_json::json!(password)),
        ] {
            doc.items.insert(
                name.to_owned(),
                Entry {
                    at: farfile_core::now_ms(),
                    by: "dev".to_owned(),
                    value: Some(value),
                },
            );
        }
        Store::open(store(here), crate::local::provider(), "test")
            .unwrap()
            .write_doc(&key, &doc)
            .unwrap();
        let code = Pairing::new("DEV-PC".to_owned(), store(phone), &key, None).encode();
        std::fs::write(file, &code).unwrap();
    }
}
