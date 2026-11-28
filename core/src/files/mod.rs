//! Files on the user's servers, for the phone: S3 buckets, SFTP and FTP (or
//! FTPS) folders, behind one blocking interface ([`Remote`]).
//!
//! Paths are written the same way for all three: absolute, with `/`.
//! On S3 the root lists the buckets, and `/bucket/some/prefix` is a
//! "folder" (a prefix ending at a `/`); on SFTP and FTP they are the
//! server's own paths.
//!
//! Every call blocks. S3 goes over [`ureq`]; SFTP over the session's own
//! runtime (see [`crate::ssh`]); FTP over one small runtime shared by every
//! FTP connection ([`runtime`]), never one per call.
//!
//! Long transfers report their progress to a callback, which stops them by
//! returning `false` ([`Error::Cancelled`]).

use std::path::Path;
use std::sync::{Arc, OnceLock};

use anyhow::Result;

pub mod ftp;
pub mod s3;
pub mod sftp;

/// What an entry of a folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
    /// A symbolic link (SFTP, FTP); followed when opened.
    Link,
}

/// One entry of a listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// Its full path, as the other calls take it.
    pub path: String,
    pub kind: Kind,
    /// In bytes; none for folders and when the server does not say.
    pub size: Option<u64>,
    /// Unix seconds.
    pub modified: Option<i64>,
    /// `rwxr-xr-x`, when the server gives them.
    pub permissions: Option<String>,
}

/// Why a call failed, beyond the server's own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The progress callback asked to stop.
    Cancelled,
    /// No such file or folder.
    NotFound(String),
    /// Not allowed to the account.
    Denied(String),
    /// The server refused the user name or password (FTP; SFTP says so
    /// with [`crate::ssh::SshError::LoginRefused`]).
    LoginRefused,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("cancelled"),
            Self::NotFound(path) => write!(f, "{path}: no such file or folder"),
            Self::Denied(path) => write!(f, "{path}: permission denied"),
            Self::LoginRefused => f.write_str("the server refused the login"),
        }
    }
}

impl std::error::Error for Error {}

/// Told of a transfer's progress: bytes done, and the total when known.
/// Returning `false` stops the transfer.
pub type Progress<'a> = &'a mut dyn FnMut(u64, Option<u64>) -> bool;

/// A connection to a place that holds files.
pub trait Remote: Send {
    /// Where to start: the account's home on SFTP and FTP, the list of
    /// buckets (`/`) on S3, or the bucket the connection names.
    fn home(&mut self) -> Result<String>;

    /// The entries of a folder, folders first then by name.
    fn list(&mut self, path: &str) -> Result<Vec<Entry>>;

    /// What is at `path`.
    fn stat(&mut self, path: &str) -> Result<Entry>;

    /// Copies a file to `local`, replacing it.
    fn download(&mut self, path: &str, local: &Path, progress: Progress<'_>) -> Result<()>;

    /// Copies `local` to `path`, replacing it.
    fn upload(&mut self, local: &Path, path: &str, progress: Progress<'_>) -> Result<()>;

    /// Renames or moves, on the same connection.
    fn rename(&mut self, from: &str, to: &str) -> Result<()>;

    /// Deletes a file, or a folder with everything in it.
    fn delete(&mut self, path: &str, kind: Kind) -> Result<()>;

    fn create_folder(&mut self, path: &str) -> Result<()>;

    /// A link anyone can open for `seconds`, when the protocol has such a
    /// thing (S3); None otherwise.
    fn share_link(&mut self, path: &str, seconds: u64) -> Result<Option<String>>;
}

/// The runtime of the FTP connections.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("farfile-files")
            .enable_all()
            .build()
            .expect("starting the files runtime")
    })
}

/// Where a connection goes, and how to log in.
#[derive(Clone, Debug)]
pub enum Spec {
    S3 {
        endpoint: String,
        region: String,
        access_key: String,
        secret_key: String,
        path_style: bool,
    },
    Sftp(crate::ssh::Target),
    Ftp {
        host: String,
        /// 0 for 21.
        port: u16,
        /// Empty for an anonymous session.
        user: String,
        password: String,
        /// Explicit TLS (`AUTH TLS`).
        tls: bool,
    },
}

/// Connects (and logs in, for SFTP and FTP).
pub fn open(
    spec: &Spec,
    provider: Arc<rustls::crypto::CryptoProvider>,
    user_agent: &str,
) -> Result<Box<dyn Remote>> {
    Ok(match spec {
        Spec::S3 {
            endpoint,
            region,
            access_key,
            secret_key,
            path_style,
        } => Box::new(s3::S3Remote::new(
            crate::http::agent(provider, user_agent),
            endpoint,
            region,
            access_key,
            secret_key,
            *path_style,
        )),
        Spec::Sftp(target) => Box::new(sftp::SftpRemote::connect(target)?),
        Spec::Ftp {
            host,
            port,
            user,
            password,
            tls,
        } => Box::new(ftp::FtpRemote::connect(
            host, *port, user, password, *tls, provider,
        )?),
    })
}

/// `folder/name`, with one slash between.
pub fn join(folder: &str, name: &str) -> String {
    if folder.ends_with('/') {
        format!("{folder}{name}")
    } else {
        format!("{folder}/{name}")
    }
}

/// The folder holding `path` (`/` for a path at the root).
pub fn parent(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(at) => trimmed[..at].to_owned(),
    }
}

/// The last part of `path`.
pub fn name_of(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
}

/// Folders first, then by name, ignoring case.
pub(crate) fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        (a.kind != Kind::Folder)
            .cmp(&(b.kind != Kind::Folder))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// `rwxr-xr-x` from Unix mode bits.
pub(crate) fn permissions(mode: u32) -> String {
    let mut text = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 7;
        text.push(if bits & 4 != 0 { 'r' } else { '-' });
        text.push(if bits & 2 != 0 { 'w' } else { '-' });
        text.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    text
}

/// Copies `reader` to `local`, telling `progress`: shared by the SFTP and
/// FTP downloads.
pub(crate) async fn save<R>(
    reader: &mut R,
    local: &Path,
    total: Option<u64>,
    progress: Progress<'_>,
) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    if let Some(dir) = local.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let partial = local.with_extension("part");
    let mut file = tokio::fs::File::create(&partial).await?;
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    loop {
        let read = reader.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).await?;
        done += read as u64;
        if !progress(done, total) {
            drop(file);
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(Error::Cancelled.into());
        }
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&partial, local).await?;
    Ok(())
}

/// Copies `local` to `writer`, telling `progress`.
pub(crate) async fn send<W>(local: &Path, writer: &mut W, progress: Progress<'_>) -> Result<()>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut file = tokio::fs::File::open(local).await?;
    let total = file.metadata().await.ok().map(|metadata| metadata.len());
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        writer.write_all(&buffer[..read]).await?;
        done += read as u64;
        if !progress(done, total) {
            return Err(Error::Cancelled.into());
        }
    }
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_split_and_join() {
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("/a", "b"), "/a/b");
        assert_eq!(join("/a/", "b"), "/a/b");
        assert_eq!(parent("/a/b"), "/a");
        assert_eq!(parent("/a/b/"), "/a");
        assert_eq!(parent("/a"), "/");
        assert_eq!(parent("/"), "/");
        assert_eq!(name_of("/a/b/"), "b");
        assert_eq!(name_of("/a/b.txt"), "b.txt");
        assert_eq!(permissions(0o755), "rwxr-xr-x");
        assert_eq!(permissions(0o640), "rw-r-----");
    }

    #[test]
    fn folders_come_first() {
        let entry = |name: &str, kind| Entry {
            name: name.to_owned(),
            path: join("/", name),
            kind,
            size: None,
            modified: None,
            permissions: None,
        };
        let mut entries = vec![
            entry("b.txt", Kind::File),
            entry("Zeta", Kind::Folder),
            entry("a.txt", Kind::File),
            entry("alpha", Kind::Folder),
        ];
        sort(&mut entries);
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Zeta", "a.txt", "b.txt"]);
    }
}
