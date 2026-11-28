//! The pairing code: everything a phone needs to join, in one line that a
//! computer shows as a QR code.
//!
//! `farfile://pair#` then base64url of a JSON [`Pairing`]: where the
//! synchronised document lives (credentials included), the key, and the
//! ntfy server alerts come through. It is a secret: whoever reads it can
//! read the settings and passwords. The computer only shows it on demand,
//! and the phone keeps it in the system's secure storage.

use serde::{Deserialize, Serialize};

use crate::crypto::SyncKey;
use crate::store::StoreSpec;

pub const SCHEME: &str = "farfile://pair#";
/// The version this build writes, and the newest it reads.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    pub v: u32,
    /// The name of the computer that made it, to show on the phone.
    #[serde(default)]
    pub from: String,
    pub store: StoreSpec,
    /// The [`SyncKey`], as text.
    pub key: String,
    /// Alerts come through this ntfy server; None when they are off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<PushSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSpec {
    /// The server's address, e.g. `https://ntfy.sh`.
    pub server: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairingError {
    /// Not a pairing code of Farfile.
    NotACode,
    /// Made by a newer version.
    TooNew(u32),
    /// Cut short or mistyped.
    Damaged,
}

impl std::fmt::Display for PairingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotACode => f.write_str("not a pairing code of Farfile"),
            Self::TooNew(version) => {
                write!(f, "made by a newer version of Farfile (version {version})")
            }
            Self::Damaged => f.write_str("incomplete or mistyped"),
        }
    }
}

impl std::error::Error for PairingError {}

impl Pairing {
    pub fn new(from: String, store: StoreSpec, key: &SyncKey, push: Option<PushSpec>) -> Self {
        Self {
            v: VERSION,
            from,
            store,
            key: key.to_text(),
            push,
        }
    }

    pub fn key(&self) -> Option<SyncKey> {
        SyncKey::from_text(&self.key)
    }

    /// The code, as shown in the QR code.
    pub fn encode(&self) -> String {
        let json = serde_json::to_vec(self).expect("a pairing is always JSON");
        format!("{SCHEME}{}", data_encoding::BASE64URL_NOPAD.encode(&json))
    }

    /// Reads a code, with or without its `farfile://pair#` start, and
    /// whatever spaces or line breaks came with a copy.
    pub fn decode(text: &str) -> Result<Self, PairingError> {
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let body = match text.strip_prefix(SCHEME) {
            Some(body) => body,
            None if text.starts_with("farfile:") => return Err(PairingError::Damaged),
            None if text.len() > 40
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
            {
                text.as_str()
            }
            None => return Err(PairingError::NotACode),
        };
        let json = data_encoding::BASE64URL_NOPAD
            .decode(body.trim_end_matches('=').as_bytes())
            .map_err(|_| PairingError::Damaged)?;
        let value: serde_json::Value =
            serde_json::from_slice(&json).map_err(|_| PairingError::Damaged)?;
        let version = value
            .get("v")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        if version > u64::from(VERSION) {
            return Err(PairingError::TooNew(
                u32::try_from(version).unwrap_or(u32::MAX),
            ));
        }
        let pairing: Self = serde_json::from_value(value).map_err(|_| PairingError::Damaged)?;
        if pairing.key().is_none() {
            return Err(PairingError::Damaged);
        }
        Ok(pairing)
    }

    /// The ntfy topic of its alerts, when they are on.
    pub fn topic(&self) -> Option<String> {
        self.push.as_ref()?;
        Some(crate::push::topic(&self.key()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Pairing {
        Pairing::new(
            "THEO-PC".to_owned(),
            StoreSpec::S3 {
                endpoint: "s3.eu-west-2.wasabisys.com".to_owned(),
                region: String::new(),
                bucket: "cdn.example.com".to_owned(),
                prefix: "farfile".to_owned(),
                access_key: "AKEXAMPLE".to_owned(),
                secret_key: "secret/with+chars".to_owned(),
                path_style: true,
            },
            &SyncKey::generate().unwrap(),
            Some(PushSpec {
                server: "https://ntfy.sh".to_owned(),
            }),
        )
    }

    #[test]
    fn a_code_reads_back() {
        let pairing = sample();
        let code = pairing.encode();
        assert!(code.starts_with(SCHEME));
        // Small enough for a QR code a phone reads off a screen.
        assert!(code.len() < 600, "{} characters", code.len());
        assert_eq!(Pairing::decode(&code).unwrap(), pairing);
        let wrapped: String = code
            .chars()
            .enumerate()
            .flat_map(|(i, c)| [c].into_iter().chain((i % 60 == 59).then_some('\n')))
            .collect();
        assert_eq!(Pairing::decode(&format!("  {wrapped} ")).unwrap(), pairing);
        assert_eq!(Pairing::decode(&code[SCHEME.len()..]).unwrap(), pairing);
        assert_eq!(pairing.topic().unwrap().len(), 26);
    }

    #[test]
    fn bad_codes_are_told_apart() {
        assert_eq!(
            Pairing::decode("hello").unwrap_err(),
            PairingError::NotACode
        );
        assert_eq!(
            Pairing::decode("https://example.com").unwrap_err(),
            PairingError::NotACode
        );
        let code = sample().encode();
        assert_eq!(
            Pairing::decode(&code[..code.len() - 30]).unwrap_err(),
            PairingError::Damaged
        );
        let mut newer = sample();
        newer.v = VERSION + 1;
        assert_eq!(
            Pairing::decode(&newer.encode()).unwrap_err(),
            PairingError::TooNew(VERSION + 1)
        );
        let mut no_key = sample();
        no_key.key = "abc".to_owned();
        assert_eq!(
            Pairing::decode(&no_key.encode()).unwrap_err(),
            PairingError::Damaged
        );
    }
}
