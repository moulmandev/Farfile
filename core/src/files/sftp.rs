//! SFTP folders, over one SSH session ([`crate::ssh`]) and its own runtime.
//! Symbolic links are followed to tell folders from files.

use std::path::Path;

use anyhow::{Result, anyhow};
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::{FileType, StatusCode};

use super::{Entry, Error, Kind, Progress, Remote};
use crate::ssh::{self, Session};

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

pub struct SftpRemote {
    // Dropped before the session it runs on.
    sftp: SftpSession,
    session: Session,
}

/// The server's words, or [`Error::NotFound`] and [`Error::Denied`].
fn explain(error: SftpError, path: &str) -> anyhow::Error {
    match &error {
        SftpError::Status(status) if status.status_code == StatusCode::NoSuchFile => {
            Error::NotFound(path.to_owned()).into()
        }
        SftpError::Status(status) if status.status_code == StatusCode::PermissionDenied => {
            Error::Denied(path.to_owned()).into()
        }
        _ => anyhow!("SFTP: {error}"),
    }
}

impl SftpRemote {
    pub fn connect(target: &ssh::Target) -> Result<Self> {
        let session = ssh::connect(target, TIMEOUT)?;
        let sftp = session.block_on(async {
            let channel = session.handle().channel_open_session().await?;
            channel.request_subsystem(true, "sftp").await?;
            SftpSession::new(channel.into_stream())
                .await
                .map_err(|error| anyhow!("SFTP: {error}"))
        })?;
        Ok(Self { sftp, session })
    }

    /// The fingerprint of the server's key (`SHA256:…`).
    pub fn host_key(&self) -> &str {
        self.session.host_key()
    }

    fn entry(
        path: &str,
        name: String,
        attributes: &russh_sftp::protocol::FileAttributes,
        kind: Kind,
    ) -> Entry {
        Entry {
            name,
            path: path.to_owned(),
            kind,
            size: if kind == Kind::Folder {
                None
            } else {
                attributes.size
            },
            modified: attributes.mtime.map(i64::from),
            permissions: attributes.permissions.map(super::permissions),
        }
    }

    fn kind_of(file_type: FileType) -> Kind {
        match file_type {
            FileType::Dir => Kind::Folder,
            FileType::Symlink => Kind::Link,
            _ => Kind::File,
        }
    }

    async fn remove_tree(sftp: &SftpSession, path: &str) -> Result<()> {
        let mut folders = vec![path.to_owned()];
        let mut order = Vec::new();
        while let Some(folder) = folders.pop() {
            let entries = sftp
                .read_dir(folder.as_str())
                .await
                .map_err(|error| explain(error, &folder))?;
            for entry in entries {
                let name = entry.file_name();
                if name == "." || name == ".." {
                    continue;
                }
                let child = super::join(&folder, &name);
                if entry.file_type() == FileType::Dir {
                    folders.push(child);
                } else {
                    sftp.remove_file(child.as_str())
                        .await
                        .map_err(|error| explain(error, &child))?;
                }
            }
            order.push(folder);
        }
        // The deepest first.
        for folder in order.into_iter().rev() {
            sftp.remove_dir(folder.as_str())
                .await
                .map_err(|error| explain(error, &folder))?;
        }
        Ok(())
    }
}

impl Remote for SftpRemote {
    fn home(&mut self) -> Result<String> {
        let sftp = &self.sftp;
        self.session
            .block_on(async { sftp.canonicalize(".").await })
            .map_err(|error| explain(error, "."))
    }

    fn list(&mut self, path: &str) -> Result<Vec<Entry>> {
        let sftp = &self.sftp;
        let mut entries = self.session.block_on(async {
            let listing = sftp
                .read_dir(path)
                .await
                .map_err(|error| explain(error, path))?;
            let mut entries = Vec::new();
            for item in listing {
                let name = item.file_name();
                if name == "." || name == ".." {
                    continue;
                }
                let full = super::join(path, &name);
                let attributes = item.metadata();
                let mut kind = Self::kind_of(item.file_type());
                if kind == Kind::Link {
                    // Where it leads tells whether it opens as a folder.
                    if let Ok(target) = sftp.metadata(full.as_str()).await {
                        kind = if target.file_type() == FileType::Dir {
                            Kind::Folder
                        } else {
                            Kind::Link
                        };
                    }
                }
                entries.push(Self::entry(&full, name, &attributes, kind));
            }
            Ok::<_, anyhow::Error>(entries)
        })?;
        super::sort(&mut entries);
        Ok(entries)
    }

    fn stat(&mut self, path: &str) -> Result<Entry> {
        let sftp = &self.sftp;
        let attributes = self
            .session
            .block_on(async { sftp.metadata(path).await })
            .map_err(|error| explain(error, path))?;
        let kind = Self::kind_of(attributes.file_type());
        Ok(Self::entry(
            path,
            super::name_of(path).to_owned(),
            &attributes,
            kind,
        ))
    }

    fn download(&mut self, path: &str, local: &Path, progress: Progress<'_>) -> Result<()> {
        let sftp = &self.sftp;
        self.session.block_on(async {
            let total = sftp
                .metadata(path)
                .await
                .ok()
                .and_then(|attributes| attributes.size);
            let mut file = sftp
                .open(path)
                .await
                .map_err(|error| explain(error, path))?;
            super::save(&mut file, local, total, progress).await
        })
    }

    fn upload(&mut self, local: &Path, path: &str, progress: Progress<'_>) -> Result<()> {
        let sftp = &self.sftp;
        self.session.block_on(async {
            let mut file = match sftp.create(path).await {
                Ok(file) => file,
                Err(_) => {
                    // Most likely the folder is missing: make it, then again.
                    let parent = super::parent(path);
                    let mut folder = String::new();
                    for part in parent.split('/').filter(|part| !part.is_empty()) {
                        folder.push('/');
                        folder.push_str(part);
                        let _ = sftp.create_dir(folder.as_str()).await;
                    }
                    sftp.create(path)
                        .await
                        .map_err(|error| explain(error, path))?
                }
            };
            let sent = super::send(local, &mut file, progress).await;
            drop(file);
            if sent.is_err() {
                let _ = sftp.remove_file(path).await;
            }
            sent
        })
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let sftp = &self.sftp;
        self.session
            .block_on(async { sftp.rename(from, to).await })
            .map_err(|error| explain(error, from))
    }

    fn delete(&mut self, path: &str, kind: Kind) -> Result<()> {
        let sftp = &self.sftp;
        self.session.block_on(async {
            if kind == Kind::Folder {
                Self::remove_tree(sftp, path).await
            } else {
                sftp.remove_file(path)
                    .await
                    .map_err(|error| explain(error, path))
            }
        })
    }

    fn create_folder(&mut self, path: &str) -> Result<()> {
        let sftp = &self.sftp;
        self.session
            .block_on(async { sftp.create_dir(path).await })
            .map_err(|error| explain(error, path))
    }

    fn share_link(&mut self, _path: &str, _seconds: u64) -> Result<Option<String>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against a throwaway SSH server: `S3V_TEST_SFTP=user:password@host:port`.
    #[test]
    #[ignore]
    fn a_live_server_is_browsed_and_changed() {
        let spec = std::env::var("S3V_TEST_SFTP").expect("S3V_TEST_SFTP=user:password@host:port");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let target = ssh::Target {
            host: host.to_owned(),
            port: port.parse().unwrap(),
            user: user.to_owned(),
            password: password.to_owned(),
            ..ssh::Target::default()
        };
        let mut sftp = SftpRemote::connect(&target).unwrap();
        let home = sftp.home().unwrap();
        assert!(home.starts_with('/'), "{home}");
        let root = super::super::join(&home, &format!("ffphone-{}", crate::doc::new_device_id()));
        sftp.create_folder(&root).unwrap();

        let dir =
            std::env::temp_dir().join(format!("ffphone-sftp-{}", crate::doc::new_device_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let local = dir.join("file.bin");
        let data: Vec<u8> = (0..700_000).map(|i| (i % 253) as u8).collect();
        std::fs::write(&local, &data).unwrap();

        sftp.upload(&local, &format!("{root}/sub/file.bin"), &mut |_, _| true)
            .unwrap();
        let listing = sftp.list(&root).unwrap();
        assert_eq!(listing.len(), 1);
        assert_eq!(
            (listing[0].name.as_str(), listing[0].kind),
            ("sub", Kind::Folder)
        );
        let file = sftp.stat(&format!("{root}/sub/file.bin")).unwrap();
        assert_eq!(file.size, Some(700_000));
        assert!(file.permissions.is_some());

        let back = dir.join("back.bin");
        sftp.download(&format!("{root}/sub/file.bin"), &back, &mut |_, _| true)
            .unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), data);
        let stopped = sftp.download(
            &format!("{root}/sub/file.bin"),
            &dir.join("x"),
            &mut |done, _| done < 1000,
        );
        assert!(matches!(
            stopped.unwrap_err().downcast_ref::<Error>(),
            Some(Error::Cancelled)
        ));

        sftp.rename(&format!("{root}/sub"), &format!("{root}/moved"))
            .unwrap();
        let missing = sftp.list(&format!("{root}/sub")).unwrap_err();
        assert!(
            matches!(missing.downcast_ref::<Error>(), Some(Error::NotFound(_))),
            "{missing:#}"
        );
        sftp.delete(&root, Kind::Folder).unwrap();
        assert!(sftp.stat(&root).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
