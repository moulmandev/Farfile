//! Checks an alert sealed by the `openssl` command, as a server's script
//! does: `server_alert keys <key>` prints the keys a server gets;
//! `server_alert open <key> <message>` prints the alert, or fails.

use farfile_core::crypto::SyncKey;
use farfile_core::push;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let key = SyncKey::from_text(args.get(1).map_or("", String::as_str)).expect("a key, as text");
    match args.first().map(String::as_str) {
        Some("keys") => {
            let keys = push::server_keys(&key);
            println!("{} {} {}", keys.encryption, keys.authentication, keys.topic);
        }
        Some("open") => match push::open(&key, args.get(2).map_or("", String::as_str)) {
            Some(alert) => println!("{alert:?}"),
            None => {
                eprintln!("not an alert of this key");
                std::process::exit(1);
            }
        },
        _ => eprintln!("usage: server_alert keys <key> | open <key> <message>"),
    }
}
