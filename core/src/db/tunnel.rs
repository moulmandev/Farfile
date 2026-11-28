//! The SSH tunnel of a database that only listens on its server: a listener
//! on this computer's 127.0.0.1, each connection to it carried to the
//! database's host and port as the SSH server sees them (a `direct-tcpip`
//! channel, as `ssh -L` opens). It lives as long as the session.

use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::{CONNECT_TIMEOUT, DbError, Result};
use crate::ssh;

pub(crate) struct Tunnel {
    port: u16,
    host_key: String,
    accept: JoinHandle<()>,
    /// Kept for the channels, and closed with the tunnel.
    handle: Arc<ssh::Handle>,
}

impl Tunnel {
    /// Logs in to `via` and listens for the driver; checks at once that the
    /// SSH server can reach `host:port`, so that a wrong address says so
    /// rather than looking like a database that does not answer.
    pub(crate) async fn open(via: &ssh::Target, host: &str, port: u16) -> Result<Self> {
        let (handle, host_key) = ssh::connect_async(via, CONNECT_TIMEOUT)
            .await
            .map_err(|error| DbError::from_ssh(&error))?;
        let handle = Arc::new(handle);
        let host = if host.is_empty() { "127.0.0.1".to_owned() } else { host.to_owned() };

        let probe = handle
            .channel_open_direct_tcpip(host.clone(), u32::from(port), "127.0.0.1", 0)
            .await
            .map_err(|error| DbError::TunnelRefused(format!("{host}:{port}: {error}")))?;
        drop(probe);

        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| DbError::Other(format!("no local port for the tunnel: {error}")))?;
        let local = listener
            .local_addr()
            .map_err(|error| DbError::Other(format!("no local port for the tunnel: {error}")))?
            .port();
        let channels = handle.clone();
        let accept = tokio::spawn(async move {
            while let Ok((mut socket, peer)) = listener.accept().await {
                let channels = channels.clone();
                let host = host.clone();
                tokio::spawn(async move {
                    let opened = channels
                        .channel_open_direct_tcpip(host, u32::from(port), peer.ip().to_string(), u32::from(peer.port()))
                        .await;
                    if let Ok(channel) = opened {
                        let mut stream = channel.into_stream();
                        let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
                    }
                });
            }
        });
        Ok(Self {
            port: local,
            host_key,
            accept,
            handle,
        })
    }

    /// The local end the driver connects to.
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn host_key(&self) -> &str {
        &self.host_key
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.accept.abort();
        let handle = self.handle.clone();
        super::runtime().spawn(async move {
            let _ = handle.disconnect(russh::Disconnect::ByApplication, "", "").await;
        });
    }
}
