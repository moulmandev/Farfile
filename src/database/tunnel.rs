//! The SSH tunnel of a database connection that goes through a saved SFTP
//! connection: a port of this computer (127.0.0.1, chosen by the system)
//! leading to the database as the SSH server sees it.
//!
//! It is opened with the desktop's own SSH code, not the shared engine's:
//! the connection logs in exactly as its terminal and files do — the SSH
//! agent, the keychain's identities, jump hosts, passphrase prompts — and
//! its host key is checked against the same known_hosts. The engine then
//! connects to this computer's end, as to a database of its own.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use tokio::io::copy_bidirectional;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::storage::ssh::{self, SshSettings};
use crate::worker::Worker;

/// An open tunnel. Dropping it closes the listener and the SSH connection,
/// and cuts what it still carries.
pub struct Tunnel {
    _stop: oneshot::Sender<()>,
}

/// A tunnel opening, as the session's thread waits for it.
pub struct Opening {
    /// The port of this computer's end, or why the SSH connection failed.
    pub port: mpsc::Receiver<Result<u16, String>>,
    /// Why the SSH server last could not reach the database, if it said.
    pub refused: Arc<Mutex<Option<String>>>,
}

/// Opens a tunnel to `host:port` as the server of `settings` reaches it.
pub fn open(worker: &Worker, settings: Arc<SshSettings>, host: String, port: u16) -> (Tunnel, Opening) {
    let (stop, stopped) = oneshot::channel::<()>();
    let (ready, port_of) = mpsc::channel();
    let refused = Arc::new(Mutex::new(None));
    let told = refused.clone();
    worker.spawn(async move {
        let handle = match ssh::connect(&settings).await {
            Ok(handle) => Arc::new(handle),
            Err(error) => {
                let _ = ready.send(Err(format!("{error:#}")));
                return;
            }
        };
        let listener = match TcpListener::bind(("127.0.0.1", 0)).await {
            Ok(listener) => listener,
            Err(error) => {
                let _ = ready.send(Err(error.to_string()));
                return;
            }
        };
        let local = listener.local_addr().map(|address| address.port()).unwrap_or(0);
        let _ = ready.send(Ok(local));
        let mut stopped = stopped;
        let mut carried = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                _ = &mut stopped => break,
                accepted = listener.accept() => {
                    let Ok((mut socket, peer)) = accepted else { continue };
                    let _ = socket.set_nodelay(true);
                    let (handle, host, told) = (handle.clone(), host.clone(), told.clone());
                    carried.spawn(async move {
                        let opened = handle
                            .channel_open_direct_tcpip(host.as_str(), u32::from(port), peer.ip().to_string(), u32::from(peer.port()))
                            .await;
                        match opened {
                            Ok(channel) => {
                                let mut stream = channel.into_stream();
                                let _ = copy_bidirectional(&mut socket, &mut stream).await;
                            }
                            Err(error) => {
                                *told.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                                    Some(format!("{host}:{port} — {error}"));
                            }
                        }
                    });
                }
                Some(_) = carried.join_next(), if !carried.is_empty() => {}
            }
        }
        carried.abort_all();
        let _ = handle.disconnect(russh::Disconnect::ByApplication, "", "").await;
    });
    (Tunnel { _stop: stop }, Opening { port: port_of, refused })
}
