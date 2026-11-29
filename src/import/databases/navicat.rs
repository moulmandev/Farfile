//! Navicat on Windows: one registry key per connection under
//! `HKCU\Software\PremiumSoft\<product>\Servers`, one product per kind of
//! server, the passwords encrypted with Navicat's own fixed keys.

use blowfish::Blowfish;
use blowfish::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use farfile_core::db::Tls;

use super::{Found, Kept, Tunnel};
use crate::import::crypto;
use crate::import::registry::{self, Tree};
use crate::profiles::Protocol;

pub fn registry() -> Vec<Found> {
    let mut found = Vec::new();
    for (product, protocol) in [
        ("Navicat", Protocol::MySql),
        ("NavicatMARIADB", Protocol::MySql),
        ("NavicatPG", Protocol::Postgres),
        ("NavicatMONGODB", Protocol::Mongo),
    ] {
        let path = format!(r"Software\PremiumSoft\{product}\Servers");
        if let Some(servers) = registry::read(&path, &|depth, _| depth == 0) {
            found.extend(servers.keys.iter().filter_map(|(name, values)| server(name, values, protocol)));
        }
    }
    found
}

fn server(name: &str, values: &Tree, protocol: Protocol) -> Option<Found> {
    let host = values.text("Host");
    if host.is_empty() {
        return None;
    }
    let stored = values.text("Pwd");
    let password = decrypt(&stored);
    let kept = (password.is_none() && !stored.is_empty()).then_some(Kept::By("Navicat"));
    let tunnel = (values.flag("UseSSH") == Some(true)).then(|| Tunnel {
        host: values.text("SSH_Host"),
        port: values.number("SSH_Port").and_then(|port| u16::try_from(port).ok()).unwrap_or(0),
        user: values.text("SSH_UserName"),
        password: decrypt(&values.text("SSH_Password")),
        key_path: values.text("SSH_PrivateKey"),
    });
    let database = [values.text("InitialDatabase"), values.text("Database")]
        .into_iter()
        .find(|database| !database.is_empty())
        .unwrap_or_default();
    Some(Found {
        name: name.to_owned(),
        protocol,
        host,
        port: values.number("Port").and_then(|port| u16::try_from(port).ok()).unwrap_or(0),
        user: values.text("UserName"),
        password,
        database,
        tls: if values.flag("UseSSL") == Some(true) { Tls::Require } else { Tls::default() },
        tunnel,
        kept,
        ..Found::default()
    })
}

/// Navicat 12 onwards: AES-128-CBC with fixed key and IV.
const AES_KEY: &[u8; 16] = b"libcckeylibcckey";
const AES_IV: &[u8; 16] = b"libcciv libcciv ";
/// Before: Blowfish under the SHA-1 of "3DC5CA39", chained its own way.
const BLOWFISH_KEY: [u8; 20] = [
    0x42, 0xce, 0xb2, 0x71, 0xa5, 0xe4, 0x58, 0xb7, 0x4a, 0xea, 0x93, 0x94, 0x79, 0x22, 0x35, 0x43, 0x91, 0x87, 0x33, 0x40,
];

/// A password in hex, in either scheme: nothing marks which, so the one
/// that gives text wins.
fn decrypt(stored: &str) -> Option<String> {
    let bytes = crypto::hex(stored).filter(|bytes| !bytes.is_empty())?;
    if bytes.len() % 16 == 0
        && let Some(password) = crypto::aes_cbc(AES_KEY, AES_IV, &bytes).and_then(crypto::password)
    {
        return Some(password);
    }
    crypto::password(blowfish(&bytes)?)
}

fn blowfish(sealed: &[u8]) -> Option<Vec<u8>> {
    let cipher: Blowfish = Blowfish::new_from_slice(&BLOWFISH_KEY).ok()?;
    let encrypt = |block: &mut [u8; 8]| cipher.encrypt_block(block.into());
    let mut chain = [0xffu8; 8];
    encrypt(&mut chain);
    let mut plain = Vec::with_capacity(sealed.len());
    let (blocks, rest) = sealed.as_chunks::<8>();
    for block in blocks {
        let mut work = *block;
        cipher.decrypt_block((&mut work).into());
        plain.extend(work.iter().zip(chain).map(|(byte, key)| byte ^ key));
        chain.iter_mut().zip(block).for_each(|(key, byte)| *key ^= byte);
    }
    if !rest.is_empty() {
        encrypt(&mut chain);
        plain.extend(rest.iter().zip(chain).map(|(byte, key)| byte ^ key));
    }
    Some(plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::registry::Value;

    #[test]
    fn both_schemes_are_decrypted() {
        // The examples of HyperSine's study of Navicat's encryption.
        assert_eq!(decrypt("0EA71F51DD37BFB60CCBA219BE3A").as_deref(), Some("This is a test"));
        assert_eq!(decrypt("B75D320B6211468D63EB3B67C9E85933").as_deref(), Some("This is a test"));
        assert_eq!(decrypt("54033D3C").as_deref(), Some("p4ss"));
        // 16 bytes in the old scheme: AES gives no text, Blowfish does.
        assert_eq!(decrypt("DF34CD8F7F6EE5003870640812EE329F").as_deref(), Some("Secret 16 bytes!"));
        assert_eq!(decrypt("3BE1DEEA2BEA48CC903F7200F27B72D276").as_deref(), Some("Sécret 16 bytes!"));
        assert!(decrypt("").is_none() && decrypt("xyz").is_none());
    }

    #[test]
    fn servers_are_read() {
        let mut values = Tree::default();
        for (name, value) in [
            ("Host", Value::Text("db.example".into())),
            ("Port", Value::Number(5433)),
            ("UserName", Value::Text("app".into())),
            ("Pwd", Value::Text("54033D3C".into())),
            ("UseSSH", Value::Number(1)),
            ("SSH_Host", Value::Text("bastion.example".into())),
            ("SSH_Port", Value::Number(22)),
            ("SSH_UserName", Value::Text("ops".into())),
            ("SSH_Password", Value::Text("0EA71F51DD37BFB60CCBA219BE3A".into())),
            ("InitialDatabase", Value::Text("shop".into())),
        ] {
            values.set(name, value);
        }
        let found = server("Shop", &values, Protocol::Postgres).unwrap();
        assert_eq!((found.host.as_str(), found.port, found.user.as_str()), ("db.example", 5433, "app"));
        assert_eq!((found.password.as_deref(), found.database.as_str()), (Some("p4ss"), "shop"));
        let tunnel = found.tunnel.unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.password.as_deref()), ("bastion.example", Some("This is a test")));
        assert!(server("Empty", &Tree::default(), Protocol::MySql).is_none());
    }
}
