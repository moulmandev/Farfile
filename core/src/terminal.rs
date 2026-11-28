//! An interactive shell over SSH, for the phone's terminal: a PTY
//! (`xterm-256color`), what it prints handed to a callback, keys and new
//! sizes sent to it.
//!
//! Each terminal runs on a thread of its own, which owns its SSH session and
//! drives it for as long as the shell lives (see [`crate::ssh`]); the calls
//! here only post to it, and never block.

use std::thread::JoinHandle;

use anyhow::{Result, anyhow};
use russh::ChannelMsg;
use tokio::sync::mpsc;

use crate::ssh::{self, Session};

const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

enum Input {
    Data(Vec<u8>),
    Resize { cols: u32, rows: u32 },
    Close,
}

/// How a shell ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// It exited, with its status when the server told it.
    Exited(Option<u32>),
    /// The connection broke, or the shell could not start.
    Failed(String),
    /// [`Terminal::close`] was called.
    Closed,
}

/// A running shell.
pub struct Terminal {
    input: mpsc::UnboundedSender<Input>,
    host_key: String,
    thread: Option<JoinHandle<()>>,
}

impl Terminal {
    /// Logs in, then starts a shell of `cols` × `rows` on a thread of its
    /// own. What it prints goes to `output`; how it ended to `ended`, once.
    /// Fails right away when the server cannot be reached or refuses the
    /// login, so that the caller can say why.
    pub fn open(
        target: &ssh::Target,
        cols: u32,
        rows: u32,
        mut output: impl FnMut(Vec<u8>) + Send + 'static,
        ended: impl FnOnce(Ended) + Send + 'static,
    ) -> Result<Self> {
        let session = ssh::connect(target, CONNECT_TIMEOUT)?;
        let host_key = session.host_key().to_owned();
        let (input, mut inbox) = mpsc::unbounded_channel();
        let thread = std::thread::Builder::new()
            .name("farfile-terminal".to_owned())
            .spawn(move || {
                let end = match run(&session, cols, rows, &mut inbox, &mut output) {
                    Ok(end) => end,
                    Err(error) => Ended::Failed(format!("{error:#}")),
                };
                drop(session);
                ended(end);
            })
            .map_err(|error| anyhow!("starting the terminal: {error}"))?;
        Ok(Self {
            input,
            host_key,
            thread: Some(thread),
        })
    }

    /// The fingerprint of the server's key (`SHA256:…`).
    pub fn host_key(&self) -> &str {
        &self.host_key
    }

    /// Sends keys (or a paste) to the shell.
    pub fn write(&self, bytes: &[u8]) {
        let _ = self.input.send(Input::Data(bytes.to_vec()));
    }

    /// The screen changed size.
    pub fn resize(&self, cols: u32, rows: u32) {
        let _ = self.input.send(Input::Resize { cols, rows });
    }

    /// Ends the shell and the connection.
    pub fn close(&self) {
        let _ = self.input.send(Input::Close);
    }

    /// Whether the shell still runs.
    pub fn is_running(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.input.send(Input::Close);
        // Not joined: the thread ends on its own once the channel closes.
        self.thread.take();
    }
}

fn run(
    session: &Session,
    cols: u32,
    rows: u32,
    inbox: &mut mpsc::UnboundedReceiver<Input>,
    output: &mut (impl FnMut(Vec<u8>) + Send),
) -> Result<Ended> {
    session.block_on(async {
        let channel = session.handle().channel_open_session().await?;
        channel
            .request_pty(false, "xterm-256color", cols.max(1), rows.max(1), 0, 0, &[])
            .await?;
        channel.request_shell(false).await?;
        let (mut reader, writer) = channel.split();
        let mut status = None;
        loop {
            tokio::select! {
                message = reader.wait() => match message {
                    Some(ChannelMsg::Data { data }) => output(data.to_vec()),
                    Some(ChannelMsg::ExtendedData { data, .. }) => output(data.to_vec()),
                    Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(exit_status),
                    Some(ChannelMsg::Close) | None => return Ok(Ended::Exited(status)),
                    _ => {}
                },
                input = inbox.recv() => match input {
                    Some(Input::Data(bytes)) => writer.data(&bytes[..]).await?,
                    Some(Input::Resize { cols, rows }) => writer.window_change(cols.max(1), rows.max(1), 0, 0).await?,
                    Some(Input::Close) | None => {
                        let _ = writer.close().await;
                        return Ok(Ended::Closed);
                    }
                },
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::*;

    /// Against a throwaway SSH server: `S3V_TEST_SFTP=user:password@host:port`.
    #[test]
    #[ignore]
    fn a_live_shell_runs_commands() {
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
        let printed = Arc::new(Mutex::new(Vec::new()));
        let (end_tx, end_rx) = std::sync::mpsc::channel();
        let sink = printed.clone();
        let terminal = Terminal::open(
            &target,
            80,
            24,
            move |bytes| sink.lock().unwrap().extend(bytes),
            move |end| {
                let _ = end_tx.send(end);
            },
        )
        .unwrap();
        assert!(terminal.host_key().starts_with("SHA256:"));
        let wait_for = |needle: &str| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(15) {
                if String::from_utf8_lossy(&printed.lock().unwrap()).contains(needle) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        terminal.write(b"echo farfile-$((6*7))\n");
        assert!(
            wait_for("farfile-42"),
            "{}",
            String::from_utf8_lossy(&printed.lock().unwrap())
        );
        terminal.resize(120, 40);
        terminal.write(b"stty size\n");
        assert!(wait_for("40 120"));
        terminal.write(b"exit 3\n");
        let end = end_rx.recv_timeout(Duration::from_secs(15)).unwrap();
        assert_eq!(end, Ended::Exited(Some(3)));
        assert!(
            !terminal.is_running() || {
                std::thread::sleep(Duration::from_millis(200));
                !terminal.is_running()
            }
        );
    }
}
