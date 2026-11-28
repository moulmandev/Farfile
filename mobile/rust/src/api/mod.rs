//! What the Flutter side calls. Every call takes the pairing code (kept by
//! the app in the system's secure storage) and, where needed, the app's
//! data folder: nothing is held between calls, so the same functions serve
//! the app and its background service, each in its own isolate.

pub mod alerts;
pub mod dashboard;
pub mod files;
pub mod sync;
pub mod terminal;

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}
