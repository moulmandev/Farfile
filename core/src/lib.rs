//! What Farfile's desktop and mobile apps share.
//!
//! - [`doc`]: the synchronisation of connections and settings between a
//!   user's devices, item by item, through one encrypted file;
//! - [`store`] and [`s3`]: where that file lives, a place of the user's own
//!   (a bucket, a folder of an SFTP server);
//! - [`crypto`]: the key every paired device holds, and what it seals;
//! - [`pairing`]: the code a computer shows as a QR code, which gives a
//!   phone the place, the key and where alerts come from;
//! - [`push`]: alerts sent to phones through an ntfy server, encrypted so
//!   that the server only ever sees opaque text;
//! - [`items`]: the names of the synchronised items, and what a phone reads
//!   of a connection;
//! - [`stats`]: the script that reads a Linux server's figures, and its
//!   output; [`ssh`] (feature `ssh`) runs it, and reaches SFTP stores.
//!
//! Nothing here draws anything or needs an async runtime, and the HTTPS
//! code takes the TLS provider of the app ([`http::agent`]).

pub mod crypto;
#[cfg(feature = "db")]
pub mod db;
pub mod doc;
#[cfg(feature = "files")]
pub mod files;
pub mod history;
pub mod http;
pub mod items;
pub mod pairing;
pub mod push;
pub mod s3;
#[cfg(feature = "ssh")]
pub mod ssh;
pub mod stats;
pub mod store;
#[cfg(feature = "ssh")]
pub mod terminal;

/// Milliseconds since 1970, the clock of every timestamp here.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}
