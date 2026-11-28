//! What the Flutter side calls. Every call takes the pairing code (kept by
//! the app in the system's secure storage) and, where needed, the app's
//! data folder: nothing is held between calls, so the same functions serve
//! the app and its background service, each in its own isolate.

pub mod alerts;
pub mod dashboard;
pub mod database;
pub mod files;
pub mod sync;
pub mod terminal;

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
    // The process's TLS provider, for the database client's drivers,
    // which take rustls's default (each isolate calls this: the first
    // one wins, the others change nothing).
    let _ = rustls::crypto::ring::default_provider().install_default();
}
