//! SSH for what the apps share: the synchronisation's SFTP store, and the
//! phone's dashboard, which runs the script of [`crate::stats`] on the
//! watched servers.
//!
//! The calls block: each [`Session`] runs its own small Tokio runtime, so
//! that the callers (a thread of the desktop, a worker of the phone) need
//! none. Logging in takes a private key (OpenSSH text, as synchronised from
//! the computer) or a password; there is no agent on a phone.
//!
//! The server's key is checked against the one expected ([`HostKey`]): the
//! one the computer trusts, travelling with the settings. Without one, the
//! key is accepted and told ([`Session::host_key`]), for the caller to
//! remember (trust on first use, like OpenSSH).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use russh::client;
use russh::keys::{self, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};

pub const DEFAULT_PORT: u16 = 22;
const KEEPALIVE: Duration = Duration::from_secs(30);

/// Where to log in, and how.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    /// 0 for [`DEFAULT_PORT`].
    pub port: u16,
    pub user: String,
    pub password: String,
    /// The private key itself, in OpenSSH (or PEM) text.
    pub private_key: String,
    pub passphrase: String,
    pub host_key: HostKey,
}

impl Target {
    pub fn port(&self) -> u16 {
        if self.port == 0 {
            DEFAULT_PORT
        } else {
            self.port
        }
    }
}

/// The server's key, as a SHA-256 fingerprint (`SHA256:…`, as OpenSSH
/// prints it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum HostKey {
    /// Accept the key seen, and tell it.
    #[default]
    Learn,
    /// Refuse any other.
    Expect(String),
}

/// What went wrong, for the apps to word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SshError {
    /// The server shows another key than the one trusted: a reinstalled
    /// server, or someone in between.
    HostKeyChanged { expected: String, seen: String },
    /// No key nor password was accepted.
    LoginRefused,
    /// The server could not be reached in time.
    Unreachable(String),
}

impl std::fmt::Display for SshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HostKeyChanged { expected, seen } => {
                write!(f, "the server's key changed: {seen} instead of {expected}")
            }
            Self::LoginRefused => f.write_str("the server refused the login"),
            Self::Unreachable(why) => write!(f, "server out of reach: {why}"),
        }
    }
}

impl std::error::Error for SshError {}

pub(crate) struct Check {
    expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Check {
    type Error = anyhow::Error;

    async fn check_server_key(&mut self, server_key: &PublicKeyOrCertificate) -> Result<bool> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = server_key else {
            bail!("host certificates are not supported");
        };
        let seen = key.fingerprint(HashAlg::Sha256).to_string();
        *self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(seen.clone());
        match &self.expected {
            Some(expected) if *expected != seen => Err(SshError::HostKeyChanged {
                expected: expected.clone(),
                seen,
            }
            .into()),
            _ => Ok(true),
        }
    }
}

/// A logged-in connection.
pub struct Session {
    runtime: tokio::runtime::Runtime,
    handle: client::Handle<Check>,
    host_key: String,
}

/// Connects and logs in, within `timeout` for each.
pub fn connect(target: &Target, timeout: Duration) -> Result<Session> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("starting the SSH runtime")?;
    let (handle, host_key) = runtime.block_on(connect_async(target, timeout))?;
    Ok(Session {
        runtime,
        handle,
        host_key,
    })
}

/// A logged-in connection living on the caller's runtime: what the
/// database client tunnels through (see `crate::db`).
pub(crate) type Handle = client::Handle<Check>;

/// [`connect`] on the current runtime: the connection and the fingerprint
/// of the server's key.
pub(crate) async fn connect_async(target: &Target, timeout: Duration) -> Result<(Handle, String)> {
    let seen = Arc::new(Mutex::new(None));
    let check = Check {
        expected: match &target.host_key {
            HostKey::Learn => None,
            HostKey::Expect(print) => Some(print.trim().to_owned()),
        },
        seen: seen.clone(),
    };
    let config = Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE),
        nodelay: true,
        ..client::Config::default()
    });
    let address = (target.host.trim(), target.port());
    let mut handle = tokio::time::timeout(timeout, client::connect(config, address, check))
        .await
        .map_err(|_| anyhow::Error::new(SshError::Unreachable("no answer".to_owned())))?
        .map_err(|error| match error.downcast::<SshError>() {
            Ok(problem) => anyhow::Error::new(problem),
            Err(error) => match error.downcast_ref::<std::io::Error>() {
                Some(io) => anyhow::Error::new(SshError::Unreachable(io.to_string())),
                None => error,
            },
        })?;
    tokio::time::timeout(timeout, log_in(&mut handle, target))
        .await
        .map_err(|_| anyhow::Error::new(SshError::Unreachable("no answer to the login".to_owned())))??;
    let host_key = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_default();
    Ok((handle, host_key))
}

async fn log_in(handle: &mut client::Handle<Check>, target: &Target) -> Result<()> {
    if !target.private_key.trim().is_empty() {
        let passphrase = Some(target.passphrase.as_str()).filter(|phrase| !phrase.is_empty());
        let key = keys::decode_secret_key(&target.private_key, passphrase)
            .map_err(|error| anyhow!("the private key cannot be read: {error}"))?;
        let hash = if matches!(key.algorithm(), keys::Algorithm::Rsa { .. }) {
            handle.best_supported_rsa_hash().await?.flatten()
        } else {
            None
        };
        let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
        if handle
            .authenticate_publickey(&target.user, key)
            .await?
            .success()
        {
            return Ok(());
        }
    }
    if !target.password.is_empty()
        && handle
            .authenticate_password(&target.user, &target.password)
            .await?
            .success()
    {
        return Ok(());
    }
    Err(SshError::LoginRefused.into())
}

/// Past this, what a command prints is dropped.
const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

impl Session {
    /// The fingerprint of the server's key, `SHA256:…`.
    pub fn host_key(&self) -> &str {
        &self.host_key
    }

    /// Runs a command and returns what it printed (standard output).
    pub fn exec(&self, command: &str, timeout: Duration) -> Result<String> {
        self.runtime.block_on(async {
            tokio::time::timeout(timeout, async {
                let mut channel = self.handle.channel_open_session().await?;
                channel.exec(true, command).await?;
                let mut out = Vec::new();
                while let Some(message) = channel.wait().await {
                    match message {
                        russh::ChannelMsg::Data { data } => {
                            let room = OUTPUT_LIMIT.saturating_sub(out.len());
                            out.extend_from_slice(&data[..data.len().min(room)]);
                        }
                        russh::ChannelMsg::Failure => {
                            bail!("the server refused to run the command")
                        }
                        russh::ChannelMsg::Close => break,
                        _ => {}
                    }
                }
                Ok(String::from_utf8_lossy(&out).into_owned())
            })
            .await
            .map_err(|_| anyhow!("the command took too long"))?
        })
    }

    async fn sftp(&self) -> Result<russh_sftp::client::SftpSession> {
        let channel = self.handle.channel_open_session().await?;
        channel.request_subsystem(true, "sftp").await?;
        russh_sftp::client::SftpSession::new(channel.into_stream())
            .await
            .map_err(|error| anyhow!("SFTP: {error}"))
    }

    /// A file's content, None when there is none. Relative paths start
    /// in the account's home.
    pub fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>> {
        self.runtime.block_on(async {
            let sftp = self.sftp().await?;
            if !sftp
                .try_exists(path)
                .await
                .map_err(|error| anyhow!("SFTP: {error}"))?
            {
                return Ok(None);
            }
            let bytes = sftp
                .read(path)
                .await
                .map_err(|error| anyhow!("SFTP: reading {path}: {error}"))?;
            Ok(Some(bytes))
        })
    }

    /// Writes a file whole: next to it first, then in its place, so that a
    /// reader never sees half of it. Creates its folders.
    pub fn write_file(&self, path: &str, bytes: &[u8]) -> Result<()> {
        self.runtime.block_on(async {
            let sftp = self.sftp().await?;
            let mut folder = String::new();
            let parts: Vec<&str> = path.split('/').collect();
            for (index, part) in parts.iter().enumerate().take(parts.len().saturating_sub(1)) {
                if index > 0 || path.starts_with('/') {
                    folder.push('/');
                }
                folder.push_str(part);
                // Refused when it exists already: that is fine.
                if !part.is_empty() {
                    let _ = sftp.create_dir(folder.as_str()).await;
                }
            }
            let temporary = format!("{path}.tmp");
            // `SftpSession::write` does not create the file: `create` does.
            let written = async {
                use tokio::io::AsyncWriteExt;
                let mut file = sftp.create(temporary.as_str()).await?;
                file.write_all(bytes).await?;
                file.shutdown().await?;
                Ok::<_, anyhow::Error>(())
            };
            written
                .await
                .map_err(|error| anyhow!("SFTP: writing {temporary}: {error}"))?;
            if sftp.rename(temporary.as_str(), path).await.is_err() {
                // Servers without POSIX renames refuse to replace a file.
                let _ = sftp.remove_file(path).await;
                sftp.rename(temporary.as_str(), path)
                    .await
                    .map_err(|error| anyhow!("SFTP: replacing {path}: {error}"))?;
            }
            Ok(())
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.runtime.block_on(self.handle.disconnect(
            russh::Disconnect::ByApplication,
            "",
            "",
        ));
    }
}

// For the other modules of the crate (`files`, `terminal`): the connection
// and the runtime that drives it.
impl Session {
    pub(crate) fn block_on<F: std::future::Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }

    pub(crate) fn handle(&self) -> &client::Handle<Check> {
        &self.handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against a throwaway SSH server: `S3V_TEST_SFTP=user:password@host:port`
    /// (the linuxserver/openssh-server container of `scripts/dev-run.ps1`).
    #[test]
    #[ignore]
    fn a_live_server_runs_and_keeps_files() {
        let spec = std::env::var("S3V_TEST_SFTP").expect("S3V_TEST_SFTP=user:password@host:port");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let mut target = Target {
            host: host.to_owned(),
            port: port.parse().unwrap(),
            user: user.to_owned(),
            password: password.to_owned(),
            ..Target::default()
        };
        let session = connect(&target, Duration::from_secs(20)).unwrap();
        let print = session.host_key().to_owned();
        assert!(print.starts_with("SHA256:"), "{print}");
        let sample = crate::stats::parse(
            &session
                .exec(crate::stats::COMMAND, Duration::from_secs(20))
                .unwrap(),
        );
        assert!(sample.is_useful(), "{sample:?}");

        let path = format!("farfile-test-{}/sub/file.bin", crate::doc::new_device_id());
        assert_eq!(session.read_file(&path).unwrap(), None);
        session.write_file(&path, b"one").unwrap();
        session.write_file(&path, b"two").unwrap();
        assert_eq!(
            session.read_file(&path).unwrap().as_deref(),
            Some(&b"two"[..])
        );
        drop(session);

        // The same key is accepted when expected; another is refused.
        target.host_key = HostKey::Expect(print);
        connect(&target, Duration::from_secs(20)).unwrap();
        target.host_key = HostKey::Expect("SHA256:somethingelse".to_owned());
        let error = connect(&target, Duration::from_secs(20)).err().unwrap();
        assert!(
            matches!(
                error.downcast_ref::<SshError>(),
                Some(SshError::HostKeyChanged { .. })
            ),
            "{error:#}"
        );
        target.host_key = HostKey::Learn;
        target.password = "wrong".to_owned();
        let error = connect(&target, Duration::from_secs(20)).err().unwrap();
        assert_eq!(
            error.downcast_ref::<SshError>(),
            Some(&SshError::LoginRefused),
            "{error:#}"
        );
    }
}
