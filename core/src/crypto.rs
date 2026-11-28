//! The key shared by a user's devices, and the envelope it seals.
//!
//! A computer draws the key (256 random bits) when synchronisation is set
//! up, and hands it to each phone inside the pairing code. Nothing derives
//! it from a password, so there is nothing to guess. Each use has a key of
//! its own, derived from it with HMAC-SHA-256 and a label: the synchronised
//! document, the alerts, the name of the ntfy topic and the key's short id.
//!
//! The envelope, integers in little-endian:
//!
//! | bytes | content                                          |
//! |-------|--------------------------------------------------|
//! | 8     | `FARFILE\0`                                      |
//! | 1     | format version, [`VERSION`]                      |
//! | 1     | what it holds, a [`Purpose`]                     |
//! | 8     | the short id of the key it was sealed with       |
//! | 12    | nonce                                            |
//! | rest  | the content, AES-256-GCM, then its 16-byte tag   |
//!
//! The header is authenticated with the content (as associated data). The
//! key id tells a file sealed with another key (a device paired with an
//! older setup) from a damaged one.

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, Payload};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

pub const KEY_LEN: usize = 32;

/// Decrypted bytes, wiped from memory when dropped.
pub type Plain = Zeroizing<Vec<u8>>;
const MAGIC: &[u8; 8] = b"FARFILE\0";
/// The version this build writes, and the newest it reads.
pub const VERSION: u8 = 1;
const ID_LEN: usize = 8;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const HEADER_LEN: usize = MAGIC.len() + 1 + 1 + ID_LEN + NONCE_LEN;

/// What an envelope holds. Each has its own derived key, so that one can
/// never be passed off as another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Purpose {
    /// The synchronised document ([`crate::doc::Doc`]).
    Document = 1,
    /// An alert ([`crate::push::Alert`]).
    Alert = 2,
    /// What a device keeps of the synchronised items between two rounds,
    /// on its own storage (a phone's copy, secrets included).
    LocalCopy = 3,
}

impl Purpose {
    fn label(self) -> &'static str {
        match self {
            Self::Document => "sync document",
            Self::Alert => "alert",
            Self::LocalCopy => "local copy",
        }
    }
}

/// Why an envelope could not be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not an envelope of Farfile at all.
    NotOurs,
    /// Written by a newer version.
    TooNew(u8),
    /// Sealed with another key: this device was paired with another setup.
    OtherKey,
    /// Cut short, changed, or of another purpose.
    Damaged,
    /// The system gave no random numbers.
    NoRandomness,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotOurs => f.write_str("not a file of Farfile"),
            Self::TooNew(version) => write!(
                f,
                "written by a newer version of Farfile (format {version})"
            ),
            Self::OtherKey => f.write_str("sealed with another key"),
            Self::Damaged => f.write_str("damaged or changed"),
            Self::NoRandomness => f.write_str("no source of randomness"),
        }
    }
}

impl std::error::Error for Error {}

/// The key of a user's devices.
#[derive(Clone)]
pub struct SyncKey(Zeroizing<[u8; KEY_LEN]>);

impl std::fmt::Debug for SyncKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SyncKey({})", self.id_hex())
    }
}

impl SyncKey {
    pub fn generate() -> Result<Self, Error> {
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        getrandom::fill(key.as_mut_slice()).map_err(|_| Error::NoRandomness)?;
        Ok(Self(key))
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        key.copy_from_slice(bytes.get(..KEY_LEN).filter(|_| bytes.len() == KEY_LEN)?);
        Some(Self(key))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Base64 (URL alphabet, no padding), as in the pairing code.
    pub fn to_text(&self) -> String {
        data_encoding::BASE64URL_NOPAD.encode(self.0.as_slice())
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let bytes = Zeroizing::new(
            data_encoding::BASE64URL_NOPAD
                .decode(text.trim().as_bytes())
                .ok()?,
        );
        Self::from_bytes(&bytes)
    }

    /// The key of one use, never the key itself.
    pub fn derive(&self, label: &str) -> Zeroizing<[u8; KEY_LEN]> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(self.0.as_slice())
            .expect("HMAC takes any key length");
        mac.update(b"farfile/");
        mac.update(label.as_bytes());
        let mut out = Zeroizing::new([0u8; KEY_LEN]);
        out.copy_from_slice(&mac.finalize().into_bytes());
        out
    }

    /// A short name of the key, safe to show or store anywhere.
    pub fn id(&self) -> [u8; ID_LEN] {
        let mut id = [0u8; ID_LEN];
        id.copy_from_slice(&self.derive("key id")[..ID_LEN]);
        id
    }

    pub fn id_hex(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.id())
    }

    /// Encrypts `plain` for `purpose`.
    pub fn seal(&self, purpose: Purpose, plain: &[u8]) -> Result<Vec<u8>, Error> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| Error::NoRandomness)?;
        let mut out = Vec::with_capacity(HEADER_LEN + plain.len() + TAG_LEN);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.push(purpose as u8);
        out.extend_from_slice(&self.id());
        out.extend_from_slice(&nonce);
        let key = self.derive(purpose.label());
        let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| Error::Damaged)?;
        let nonce = aes_gcm::aead::Nonce::<Aes256Gcm>::from(nonce);
        let sealed = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plain,
                    aad: &out,
                },
            )
            .map_err(|_| Error::Damaged)?;
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    /// Decrypts what [`SyncKey::seal`] wrote for the same `purpose`.
    pub fn open(&self, purpose: Purpose, sealed: &[u8]) -> Result<Plain, Error> {
        if sealed.get(..MAGIC.len()) != Some(MAGIC.as_slice()) {
            return Err(Error::NotOurs);
        }
        let version = *sealed.get(MAGIC.len()).ok_or(Error::Damaged)?;
        if version > VERSION {
            return Err(Error::TooNew(version));
        }
        if version == 0 || sealed.len() < HEADER_LEN + TAG_LEN {
            return Err(Error::Damaged);
        }
        if sealed[MAGIC.len() + 1] != purpose as u8 {
            return Err(Error::Damaged);
        }
        let id_at = MAGIC.len() + 2;
        if sealed[id_at..id_at + ID_LEN] != self.id() {
            return Err(Error::OtherKey);
        }
        let (aad, content) = sealed.split_at(HEADER_LEN);
        let nonce = aes_gcm::aead::Nonce::<Aes256Gcm>::try_from(&aad[id_at + ID_LEN..])
            .map_err(|_| Error::Damaged)?;
        let key = self.derive(purpose.label());
        let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| Error::Damaged)?;
        cipher
            .decrypt(&nonce, Payload { msg: content, aad })
            .map(Zeroizing::new)
            .map_err(|_| Error::Damaged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_opens_with_the_same_key_only() {
        let key = SyncKey::generate().unwrap();
        let sealed = key.seal(Purpose::Document, b"hello").unwrap();
        assert_eq!(
            key.open(Purpose::Document, &sealed).unwrap().as_slice(),
            b"hello"
        );
        assert_eq!(
            SyncKey::generate()
                .unwrap()
                .open(Purpose::Document, &sealed)
                .unwrap_err(),
            Error::OtherKey
        );
        // Another purpose is refused, never decrypted with the wrong key.
        assert_eq!(
            key.open(Purpose::Alert, &sealed).unwrap_err(),
            Error::Damaged
        );
    }

    #[test]
    fn any_change_is_caught() {
        let key = SyncKey::generate().unwrap();
        let sealed = key.seal(Purpose::Alert, b"disk full").unwrap();
        for at in 0..sealed.len() {
            let mut changed = sealed.clone();
            changed[at] ^= 0x01;
            assert!(key.open(Purpose::Alert, &changed).is_err(), "byte {at}");
        }
        assert_eq!(
            key.open(Purpose::Alert, &sealed[..20]).unwrap_err(),
            Error::Damaged
        );
        assert_eq!(
            key.open(Purpose::Alert, b"PK\x03\x04 a zip").unwrap_err(),
            Error::NotOurs
        );
        let mut newer = sealed.clone();
        newer[8] = VERSION + 1;
        assert_eq!(
            key.open(Purpose::Alert, &newer).unwrap_err(),
            Error::TooNew(VERSION + 1)
        );
    }

    #[test]
    fn the_key_goes_through_text() {
        let key = SyncKey::generate().unwrap();
        let text = key.to_text();
        assert_eq!(text.len(), 43);
        assert_eq!(
            SyncKey::from_text(&text).unwrap().as_bytes(),
            key.as_bytes()
        );
        assert!(SyncKey::from_text("short").is_none());
    }

    #[test]
    fn derived_keys_are_stable_and_distinct() {
        let key = SyncKey::from_bytes(&[7u8; KEY_LEN]).unwrap();
        assert_eq!(key.derive("alert"), key.derive("alert"));
        assert_ne!(key.derive("alert"), key.derive("sync document"));
        assert_ne!(key.derive("alert").as_slice(), key.as_bytes());
        assert_eq!(key.id_hex().len(), 16);
    }
}
