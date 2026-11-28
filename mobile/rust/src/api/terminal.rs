//! The phone's SSH terminal: a shell on a synchronised SSH connection, its
//! output streamed to the screen, keys and sizes sent back (see
//! `farfile_core::terminal`). Several can run at once, each named by the id
//! the app gives it.

use farfile_core::terminal::{Ended, Terminal};

use crate::api::files::FilesFailure;
use crate::frb_generated::StreamSink;
use crate::remote;

/// What a terminal says: what the shell printed, or how it ended.
#[derive(Clone)]
pub struct TerminalEvent {
    pub output: Vec<u8>,
    /// None while it runs; then `exited` (with `status`), `closed` or
    /// `failed` (with `message`).
    pub ended: Option<String>,
    pub status: Option<u32>,
    pub message: String,
}

/// Logs in to the connection `id` and starts a shell of `cols` × `rows`,
/// named `terminal_id`. Fails at once when the server cannot be reached or
/// refuses the login; afterwards everything comes through `sink`.
pub fn terminal_open(
    code: String,
    data_dir: String,
    id: String,
    terminal_id: String,
    cols: u32,
    rows: u32,
    sink: StreamSink<TerminalEvent>,
) -> Result<(), FilesFailure> {
    let items = remote::items(&code, &data_dir)?;
    let target = remote::ssh_target(&items, &data_dir, &id)?;
    // The banner comes before the end of this call; the size and keys the
    // screen sends back meanwhile are kept until then.
    remote::start_terminal(&terminal_id);
    let output = sink.clone();
    let ended_sink = sink;
    let name = terminal_id.clone();
    let terminal = remote::with_trust(
        &items,
        &data_dir,
        target,
        |target| {
            let output = output.clone();
            let ended_sink = ended_sink.clone();
            let name = name.clone();
            Terminal::open(
                target,
                cols,
                rows,
                move |bytes| {
                    let _ = output.add(TerminalEvent {
                        output: bytes,
                        ended: None,
                        status: None,
                        message: String::new(),
                    });
                },
                move |end| {
                    let (ended, status, message) = match end {
                        Ended::Exited(status) => ("exited", status, String::new()),
                        Ended::Closed => ("closed", None, String::new()),
                        Ended::Failed(message) => ("failed", None, message),
                    };
                    let _ = ended_sink.add(TerminalEvent {
                        output: Vec::new(),
                        ended: Some(ended.to_owned()),
                        status,
                        message,
                    });
                    remote::forget_terminal(&name);
                },
            )
        },
        |terminal| terminal.host_key().to_owned(),
    );
    match terminal {
        Ok(terminal) => {
            remote::add_terminal(terminal_id, terminal);
            Ok(())
        }
        Err(failed) => {
            remote::forget_terminal(&terminal_id);
            Err(failed.into())
        }
    }
}

/// Keys or a paste, as bytes (UTF-8 text, escape sequences).
#[flutter_rust_bridge::frb(sync)]
pub fn terminal_write(terminal_id: String, data: Vec<u8>) {
    remote::write_terminal(&terminal_id, &data);
}

#[flutter_rust_bridge::frb(sync)]
pub fn terminal_resize(terminal_id: String, cols: u32, rows: u32) {
    remote::resize_terminal(&terminal_id, cols, rows);
}

/// Ends the shell and its connection.
#[flutter_rust_bridge::frb(sync)]
pub fn terminal_close(terminal_id: String) {
    remote::remove_terminal(&terminal_id);
}
