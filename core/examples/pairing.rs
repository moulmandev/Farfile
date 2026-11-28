//! Prints a new pairing code, for trying the apps against test servers:
//!
//! ```sh
//! cargo run --example pairing -- http://127.0.0.1:9000 devaccess devsecret123 bucket farfile http://127.0.0.1:8080
//! ```
//!
//! The arguments: S3 endpoint, access key, secret key, bucket, folder, and
//! optionally the ntfy server of the alerts.

use farfile_core::crypto::SyncKey;
use farfile_core::pairing::{Pairing, PushSpec};
use farfile_core::store::StoreSpec;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 5 {
        eprintln!(
            "usage: pairing <endpoint> <access key> <secret key> <bucket> <folder> [ntfy server]"
        );
        std::process::exit(2);
    }
    let store = StoreSpec::S3 {
        endpoint: args[0].clone(),
        region: String::new(),
        bucket: args[3].clone(),
        prefix: args[4].clone(),
        access_key: args[1].clone(),
        secret_key: args[2].clone(),
        path_style: true,
    };
    let push = args.get(5).map(|server| PushSpec {
        server: server.clone(),
    });
    let key = SyncKey::generate().expect("randomness");
    println!(
        "{}",
        Pairing::new("test".to_owned(), store, &key, push).encode()
    );
}
