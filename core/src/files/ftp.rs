//! FTP folders, with explicit TLS (FTPS) when the connection asks for it,
//! over one control connection driven by the files runtime
//! ([`super::runtime`]). As on the desktop: binary transfers, the machine
//! listing (`MLSD`) when the server has it, and passive connections back to
//! the address connected to (servers behind NAT announce another one).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use suppaftp::list::ListParser;
use suppaftp::tokio::{AsyncRustlsConnector, AsyncRustlsFtpStream};
use suppaftp::types::FileType;
use suppaftp::{FtpError, Status};

use super::{Entry, Error, Kind, Progress, Remote};

pub const DEFAULT_PORT: u16 = 21;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Servers close idle connections: one unused this long is checked first.
const IDLE: Duration = Duration::from_secs(30);

pub struct FtpRemote {
    stream: Option<AsyncRustlsFtpStream>,
    host: String,
    port: u16,
    user: String,
    password: String,
    tls: Option<Arc<rustls::ClientConfig>>,
    mlsd: bool,
    used: Instant,
}

/// The server's words, or [`Error::NotFound`] for a 550.
fn explain(error: FtpError, path: &str) -> anyhow::Error {
    match error {
        FtpError::UnexpectedResponse(response) => {
            let text = String::from_utf8_lossy(&response.body).trim().to_owned();
            if response.status == Status::FileUnavailable {
                return anyhow::Error::new(Error::NotFound(path.to_owned())).context(text);
            }
            if text.is_empty() {
                anyhow!("the server refused ({})", response.status)
            } else {
                anyhow!("{text}")
            }
        }
        FtpError::ConnectionError(error) => anyhow!("connection lost: {error}"),
        FtpError::SecureError(error) => anyhow!("TLS failed: {error}"),
        other => anyhow!("{other}"),
    }
}

impl FtpRemote {
    pub fn connect(
        host: &str,
        port: u16,
        user: &str,
        password: &str,
        tls: bool,
        provider: Arc<rustls::crypto::CryptoProvider>,
    ) -> Result<Self> {
        let tls = if tls {
            let mut roots = rustls::RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .context("TLS versions")?
                .with_root_certificates(roots)
                .with_no_client_auth();
            Some(Arc::new(config))
        } else {
            None
        };
        let mut remote = Self {
            stream: None,
            host: host.trim().to_owned(),
            port: if port == 0 { DEFAULT_PORT } else { port },
            user: user.trim().to_owned(),
            password: password.to_owned(),
            tls,
            mlsd: false,
            used: Instant::now(),
        };
        remote.stream = Some(super::runtime().block_on(remote.open())?);
        Ok(remote)
    }

    async fn open(&mut self) -> Result<AsyncRustlsFtpStream> {
        let address = (self.host.as_str(), self.port);
        let mut ftp = tokio::time::timeout(CONNECT_TIMEOUT, AsyncRustlsFtpStream::connect(address))
            .await
            .map_err(|_| anyhow!("{} does not answer", self.host))?
            .map_err(|error| explain(error, "/"))?;
        if let Some(config) = &self.tls {
            let connector = tokio_rustls::TlsConnector::from(config.clone());
            ftp = ftp
                .into_secure(AsyncRustlsConnector::from(connector), &self.host)
                .await
                .map_err(|error| explain(error, "/"))?;
        }
        let (user, password) = if self.user.is_empty() {
            ("anonymous", "anonymous@")
        } else {
            (self.user.as_str(), self.password.as_str())
        };
        ftp.login(user, password)
            .await
            .map_err(|_| anyhow::Error::new(Error::LoginRefused))?;
        ftp.set_passive_nat_workaround(true);
        ftp.transfer_type(FileType::Binary)
            .await
            .map_err(|error| explain(error, "/"))?;
        if let Ok(features) = ftp.feat().await {
            self.mlsd = features
                .keys()
                .any(|name| name.eq_ignore_ascii_case("MLST") || name.eq_ignore_ascii_case("MLSD"));
        }
        Ok(ftp)
    }

    /// The control connection, opened again when the server let it go.
    async fn ftp(&mut self) -> Result<&mut AsyncRustlsFtpStream> {
        let stale = self.used.elapsed() > IDLE;
        self.used = Instant::now();
        let alive = match self.stream.as_mut() {
            Some(stream) if stale => stream.noop().await.is_ok(),
            Some(_) => true,
            None => false,
        };
        if !alive {
            let stream = self.open().await?;
            self.stream = Some(stream);
        }
        Ok(self.stream.as_mut().expect("opened above"))
    }

    async fn list_dir(&mut self, path: &str) -> Result<Vec<Entry>> {
        let mlsd = self.mlsd;
        let ftp = self.ftp().await?;
        // Listing the working folder avoids quoting trouble with names that
        // contain spaces.
        ftp.cwd(path).await.map_err(|error| explain(error, path))?;
        let lines = if mlsd {
            ftp.mlsd(None).await
        } else {
            ftp.list(None).await
        }
        .map_err(|error| explain(error, path))?;
        let mut entries = Vec::new();
        for line in lines {
            let parsed = if mlsd {
                ListParser::parse_mlsd(&line)
            } else {
                ListParser::parse_posix(&line).or_else(|_| ListParser::parse_dos(&line))
            };
            let Ok(file) = parsed else { continue };
            let name = file.name().to_owned();
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let kind = if file.is_directory() {
                Kind::Folder
            } else if file.is_symlink() {
                Kind::Link
            } else {
                Kind::File
            };
            entries.push(Entry {
                path: super::join(path, &name),
                name,
                kind,
                size: (kind != Kind::Folder).then_some(file.size() as u64),
                modified: file
                    .modified()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .map(|elapsed| elapsed.as_secs() as i64)
                    .filter(|seconds| *seconds > 0),
                permissions: posix_permissions(&line),
            });
        }
        super::sort(&mut entries);
        Ok(entries)
    }

    async fn remove_tree(&mut self, path: &str) -> Result<()> {
        let mut folders = vec![path.to_owned()];
        let mut order = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in self.list_dir(&folder).await? {
                if entry.kind == Kind::Folder {
                    folders.push(entry.path);
                } else {
                    let ftp = self.ftp().await?;
                    ftp.rm(&entry.path)
                        .await
                        .map_err(|error| explain(error, &entry.path))?;
                }
            }
            order.push(folder);
        }
        let ftp = self.ftp().await?;
        // Out of the folders first: some servers refuse to remove the
        // working one.
        let _ = ftp.cwd("/").await;
        for folder in order.into_iter().rev() {
            ftp.rmdir(&folder)
                .await
                .map_err(|error| explain(error, &folder))?;
        }
        Ok(())
    }
}

/// `rwxr-xr-x` from a Unix `LIST` line (`-rw-r--r-- 1 user group …`).
fn posix_permissions(line: &str) -> Option<String> {
    let bits = line.get(1..10)?;
    bits.chars()
        .all(|c| matches!(c, 'r' | 'w' | 'x' | '-' | 's' | 'S' | 't' | 'T'))
        .then(|| bits.to_owned())
}

impl Remote for FtpRemote {
    fn home(&mut self) -> Result<String> {
        super::runtime().block_on(async {
            let ftp = self.ftp().await?;
            ftp.pwd().await.map_err(|error| explain(error, "."))
        })
    }

    fn list(&mut self, path: &str) -> Result<Vec<Entry>> {
        super::runtime().block_on(self.list_dir(path))
    }

    fn stat(&mut self, path: &str) -> Result<Entry> {
        super::runtime().block_on(async {
            let parent = super::parent(path);
            let name = super::name_of(path).to_owned();
            if path.trim_end_matches('/').is_empty() {
                return Ok(Entry {
                    name: "/".to_owned(),
                    path: "/".to_owned(),
                    kind: Kind::Folder,
                    size: None,
                    modified: None,
                    permissions: None,
                });
            }
            self.list_dir(&parent)
                .await?
                .into_iter()
                .find(|entry| entry.name == name)
                .ok_or_else(|| Error::NotFound(path.to_owned()).into())
        })
    }

    fn download(&mut self, path: &str, local: &Path, progress: Progress<'_>) -> Result<()> {
        super::runtime().block_on(async {
            let ftp = self.ftp().await?;
            let total = ftp.size(path).await.ok().map(|size| size as u64);
            let mut stream = ftp
                .retr_as_stream(path)
                .await
                .map_err(|error| explain(error, path))?;
            let saved = super::save(&mut stream, local, total, progress).await;
            match saved {
                Ok(()) => stream.finish().await.map_err(|error| explain(error, path)),
                Err(error) => {
                    // The server may still be sending: this connection goes.
                    drop(stream);
                    self.stream = None;
                    Err(error)
                }
            }
        })
    }

    fn upload(&mut self, local: &Path, path: &str, progress: Progress<'_>) -> Result<()> {
        super::runtime().block_on(async {
            let ftp = self.ftp().await?;
            let mut stream = match ftp.put_with_stream(path).await {
                Ok(stream) => stream,
                Err(FtpError::UnexpectedResponse(_)) => {
                    // Most likely the folder is missing: make it, then again.
                    let mut folder = String::new();
                    for part in super::parent(path)
                        .split('/')
                        .filter(|part| !part.is_empty())
                    {
                        folder.push('/');
                        folder.push_str(part);
                        let _ = ftp.mkdir(&folder).await;
                    }
                    ftp.put_with_stream(path)
                        .await
                        .map_err(|error| explain(error, path))?
                }
                Err(error) => return Err(explain(error, path)),
            };
            match super::send(local, &mut stream, progress).await {
                Ok(()) => stream.finish().await.map_err(|error| explain(error, path)),
                Err(error) => {
                    drop(stream);
                    self.stream = None;
                    // The half-sent file goes, through a new connection.
                    if let Ok(ftp) = self.ftp().await {
                        let _ = ftp.rm(path).await;
                    }
                    Err(error)
                }
            }
        })
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        super::runtime().block_on(async {
            let ftp = self.ftp().await?;
            ftp.rename(from, to)
                .await
                .map_err(|error| explain(error, from))
        })
    }

    fn delete(&mut self, path: &str, kind: Kind) -> Result<()> {
        super::runtime().block_on(async {
            if kind == Kind::Folder {
                return self.remove_tree(path).await;
            }
            let ftp = self.ftp().await?;
            ftp.rm(path).await.map_err(|error| explain(error, path))
        })
    }

    fn create_folder(&mut self, path: &str) -> Result<()> {
        super::runtime().block_on(async {
            let ftp = self.ftp().await?;
            ftp.mkdir(path).await.map_err(|error| explain(error, path))
        })
    }

    fn share_link(&mut self, _path: &str, _seconds: u64) -> Result<Option<String>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_come_from_unix_lines() {
        assert_eq!(
            posix_permissions("-rw-r--r--   1 ftp ftp  12 Nov 28 12:00 a.txt").as_deref(),
            Some("rw-r--r--")
        );
        assert_eq!(
            posix_permissions("drwxr-sr-x   2 ftp ftp 4096 Nov 28 12:00 dir").as_deref(),
            Some("rwxr-sr-x")
        );
        assert_eq!(
            posix_permissions("11-28-26  12:00PM       <DIR>          dir"),
            None
        );
    }

    /// Against a throwaway server: `S3V_TEST_FTP=user:password@host:port`
    /// (the alpine-ftp-server container of `scripts/dev-run.ps1`).
    #[test]
    #[ignore]
    fn a_live_server_is_browsed_and_changed() {
        let spec = std::env::var("S3V_TEST_FTP").expect("S3V_TEST_FTP=user:password@host:port");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut ftp =
            FtpRemote::connect(host, port.parse().unwrap(), user, password, false, provider)
                .unwrap();
        let home = ftp.home().unwrap();
        let root = super::super::join(&home, &format!("ffphone-{}", crate::doc::new_device_id()));
        ftp.create_folder(&root).unwrap();

        let dir = std::env::temp_dir().join(format!("ffphone-ftp-{}", crate::doc::new_device_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let local = dir.join("file.bin");
        let data: Vec<u8> = (0..300_000).map(|i| (i % 249) as u8).collect();
        std::fs::write(&local, &data).unwrap();
        ftp.upload(&local, &format!("{root}/sub/file.bin"), &mut |_, _| true)
            .unwrap();

        let listing = ftp.list(&root).unwrap();
        assert_eq!(
            (listing[0].name.as_str(), listing[0].kind),
            ("sub", Kind::Folder)
        );
        let file = ftp.stat(&format!("{root}/sub/file.bin")).unwrap();
        assert_eq!(file.size, Some(300_000));
        let back = dir.join("back.bin");
        ftp.download(&format!("{root}/sub/file.bin"), &back, &mut |_, _| true)
            .unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), data);

        ftp.rename(&format!("{root}/sub"), &format!("{root}/moved"))
            .unwrap();
        assert_eq!(ftp.list(&format!("{root}/moved")).unwrap().len(), 1);
        ftp.delete(&root, Kind::Folder).unwrap();
        assert!(ftp.stat(&root).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
