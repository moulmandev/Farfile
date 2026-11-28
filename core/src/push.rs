//! Alerts sent to phones through ntfy (<https://ntfy.sh>, or a server of
//! the user's own).
//!
//! Every paired device derives the same topic name from the key, long and
//! random enough that nobody else finds it. A message is an [`Alert`] as
//! JSON, sealed with the key ([`crate::crypto`]) and written as
//! `ff1:` + base64url: the ntfy server, and anyone subscribed to the topic
//! without the key, only see opaque text, and cannot send alerts that a
//! phone would show.
//!
//! The desktop publishes the alerts of its dashboard while it runs; the
//! collector left on a server can publish its own, so that they come with
//! the computer switched off. The phone listens to the topic's stream
//! (`/<topic>/json`), or asks for what came since its last message
//! (`?poll=1&since=<id>`) when it cannot keep a connection open.
//!
//! A server never gets the key: only [`ServerKeys`], two keys derived for
//! its alerts alone, which can neither open the synchronised settings nor
//! read the alerts of the computers. Its script seals with the `openssl`
//! command, which has no AES-GCM: AES-256-CTR under a random IV, then
//! HMAC-SHA-256 over the IV (as its 32 hexadecimal digits) and the
//! ciphertext, written `ff2:<iv hex>:<mac hex>:<ciphertext base64>`.

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::crypto::{Purpose, SyncKey};

pub const DEFAULT_SERVER: &str = "https://ntfy.sh";
const PREFIX: &str = "ff1:";
const SERVER_PREFIX: &str = "ff2:";
/// ntfy keeps longer messages as attachments.
const MAX_MESSAGE: usize = 4096;

/// The topic of a key's alerts: `ff` and 24 base32 characters (120 bits).
pub fn topic(key: &SyncKey) -> String {
    let derived = key.derive("ntfy topic");
    let encoded = data_encoding::BASE32_NOPAD
        .encode(&derived[..15])
        .to_lowercase();
    format!("ff{encoded}")
}

/// What an alert says. The text comes written in the sender's language;
/// the other fields let the phone write its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alert {
    /// Unique, to drop the same alert received twice.
    pub id: String,
    /// When it happened ([`crate::now_ms`]).
    pub at: i64,
    /// The connection it is about, by id; empty for none (a test).
    pub server_id: String,
    /// Its name when the alert was sent.
    pub server: String,
    /// `cpu`, `memory`, `swap`, `load`, `disk:<mount point>`, `offline`,
    /// or `test`.
    pub metric: String,
    /// `warning`, `critical`, `ok` (back to normal) or `info`.
    pub level: String,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<f32>,
    /// Who saw it: a device's name, or `server` for a collector.
    pub from: String,
}

impl Alert {
    pub fn new_id() -> String {
        crate::doc::new_device_id()
    }
}

/// The text of a message.
pub fn seal(key: &SyncKey, alert: &Alert) -> Result<String> {
    let json = serde_json::to_vec(alert)?;
    let sealed = key.seal(Purpose::Alert, &json)?;
    let text = format!("{PREFIX}{}", data_encoding::BASE64URL_NOPAD.encode(&sealed));
    if text.len() > MAX_MESSAGE {
        bail!("alert too long for ntfy ({} bytes)", text.len());
    }
    Ok(text)
}

/// Reads the text of a message, from a computer or a server; None when it
/// is not an alert of this key (someone else's message, a damaged one).
pub fn open(key: &SyncKey, text: &str) -> Option<Alert> {
    let text = text.trim();
    if let Some(body) = text.strip_prefix(SERVER_PREFIX) {
        return open_from_server(key, body);
    }
    let body = text.strip_prefix(PREFIX)?;
    let sealed = data_encoding::BASE64URL_NOPAD
        .decode(body.as_bytes())
        .ok()?;
    let plain = key.open(Purpose::Alert, &sealed).ok()?;
    serde_json::from_slice(&plain).ok()
}

/// What a server's collector holds to send alerts: two keys of its own,
/// in hexadecimal as `openssl` takes them, and the topic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerKeys {
    pub encryption: String,
    pub authentication: String,
    pub topic: String,
}

pub fn server_keys(key: &SyncKey) -> ServerKeys {
    ServerKeys {
        encryption: data_encoding::HEXLOWER
            .encode(key.derive("server alerts encryption").as_slice()),
        authentication: data_encoding::HEXLOWER
            .encode(key.derive("server alerts authentication").as_slice()),
        topic: topic(key),
    }
}

type Aes256Ctr = ctr::Ctr128BE<aes::Aes256>;

fn server_mac(key: &SyncKey, iv_hex: &str, ciphertext: &[u8]) -> hmac::Hmac<sha2::Sha256> {
    use hmac::{KeyInit, Mac};
    let mut mac = <hmac::Hmac<sha2::Sha256> as KeyInit>::new_from_slice(
        key.derive("server alerts authentication").as_slice(),
    )
    .expect("HMAC takes any key length");
    mac.update(iv_hex.as_bytes());
    mac.update(ciphertext);
    mac
}

fn open_from_server(key: &SyncKey, body: &str) -> Option<Alert> {
    use ctr::cipher::{KeyIvInit, StreamCipher};
    use hmac::Mac;
    let mut parts = body.splitn(3, ':');
    let (iv_hex, mac_hex, encoded) = (parts.next()?, parts.next()?, parts.next()?);
    let iv_hex = iv_hex.to_ascii_lowercase();
    let iv = data_encoding::HEXLOWER.decode(iv_hex.as_bytes()).ok()?;
    let tag = data_encoding::HEXLOWER_PERMISSIVE
        .decode(mac_hex.as_bytes())
        .ok()?;
    let encoded: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let mut plain = data_encoding::BASE64.decode(encoded.as_bytes()).ok()?;
    if iv.len() != 16 {
        return None;
    }
    server_mac(key, &iv_hex, &plain).verify_slice(&tag).ok()?;
    let mut cipher =
        Aes256Ctr::new_from_slices(key.derive("server alerts encryption").as_slice(), &iv).ok()?;
    cipher.apply_keystream(&mut plain);
    let plain = zeroize::Zeroizing::new(plain);
    serde_json::from_slice(&plain).ok()
}

/// Seals an alert the way a server's script does, from its JSON and an
/// IV: for tests, here and in the desktop's tests of the script.
pub fn seal_like_a_server(key: &SyncKey, json: &str, iv: [u8; 16]) -> String {
    use ctr::cipher::{KeyIvInit, StreamCipher};
    use hmac::Mac;
    let mut data = json.as_bytes().to_vec();
    let mut cipher =
        Aes256Ctr::new_from_slices(key.derive("server alerts encryption").as_slice(), &iv)
            .expect("key and IV lengths");
    cipher.apply_keystream(&mut data);
    let iv_hex = data_encoding::HEXLOWER.encode(&iv);
    let tag = server_mac(key, &iv_hex, &data).finalize().into_bytes();
    format!(
        "{SERVER_PREFIX}{iv_hex}:{}:{}",
        data_encoding::HEXLOWER.encode(&tag),
        data_encoding::BASE64.encode(&data)
    )
}

/// The address of a topic on a server.
pub fn topic_url(server: &str, topic: &str) -> String {
    let server = server.trim().trim_end_matches('/');
    let server = if server.is_empty() {
        DEFAULT_SERVER
    } else {
        server
    };
    if server.contains("://") {
        format!("{server}/{topic}")
    } else {
        format!("https://{server}/{topic}")
    }
}

/// Sends an alert.
pub fn publish(agent: &ureq::Agent, server: &str, key: &SyncKey, alert: &Alert) -> Result<()> {
    let text = seal(key, alert)?;
    let mut response = agent
        .post(&topic_url(server, &topic(key)))
        // Kept by the server for phones that were away, as ntfy does by
        // default; said here in case a server of the user's own does not.
        .header("Cache", "yes")
        .send(text.as_bytes())
        .map_err(|error| anyhow!("{}", crate::http::describe(&error)))?;
    match response.status().as_u16() {
        200..=299 => Ok(()),
        429 => bail!("the ntfy server refuses more messages for now (HTTP 429)"),
        status => {
            let said = response.body_mut().read_to_string().unwrap_or_default();
            let said = said.trim();
            if said.is_empty() {
                bail!("the ntfy server answered HTTP {status}")
            }
            bail!(
                "the ntfy server answered HTTP {status}: {}",
                said.chars().take(200).collect::<String>()
            )
        }
    }
}

/// A message of ntfy's JSON stream, or of a poll.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NtfyMessage {
    /// ntfy's id, to ask for what came after it.
    pub id: String,
    /// Seconds since 1970.
    pub time: i64,
    pub message: String,
}

/// One line of the stream: a message, or None for the other events (the
/// `open` and `keepalive` ones).
pub fn parse_ntfy_line(line: &str) -> Option<NtfyMessage> {
    #[derive(Deserialize)]
    struct Line {
        event: String,
        #[serde(flatten)]
        message: Option<NtfyMessage>,
    }
    let line: Line = serde_json::from_str(line.trim()).ok()?;
    if line.event != "message" {
        return None;
    }
    line.message
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alert() -> Alert {
        Alert {
            id: Alert::new_id(),
            at: 1_764_288_000_000,
            server_id: "p1".to_owned(),
            server: "LordsHelper".to_owned(),
            metric: "disk:/".to_owned(),
            level: "critical".to_owned(),
            title: "LordsHelper : disque / à 96 %".to_owned(),
            body: "Seuil critique : 95 %".to_owned(),
            value: Some(96.2),
            limit: Some(95.0),
            from: "THEO-PC".to_owned(),
        }
    }

    #[test]
    fn an_alert_goes_through_a_message() {
        let key = SyncKey::generate().unwrap();
        let sent = alert();
        let text = seal(&key, &sent).unwrap();
        assert!(text.starts_with("ff1:"));
        assert!(!text.contains("Lords"));
        assert_eq!(open(&key, &text), Some(sent));
        assert_eq!(open(&SyncKey::generate().unwrap(), &text), None);
        assert_eq!(open(&key, "disk full!"), None);
    }

    #[test]
    fn a_server_alert_opens_and_cannot_be_forged() {
        let key = SyncKey::generate().unwrap();
        let json = r#"{"id":"s1","at":1764288000000,"server_id":"p1","server":"Lords","metric":"disk:/","level":"critical","value":96,"limit":95,"from":"server"}"#;
        let text = seal_like_a_server(&key, json, [7u8; 16]);
        assert!(text.starts_with("ff2:"));
        let alert = open(&key, &text).unwrap();
        assert_eq!(
            (alert.server.as_str(), alert.metric.as_str(), alert.value),
            ("Lords", "disk:/", Some(96.0))
        );
        // Another key, or a changed byte, opens nothing.
        assert_eq!(open(&SyncKey::generate().unwrap(), &text), None);
        let mut changed = text.clone().into_bytes();
        let last = changed.len() - 3;
        changed[last] = if changed[last] == b'A' { b'B' } else { b'A' };
        assert_eq!(open(&key, &String::from_utf8(changed).unwrap()), None);
        let keys = server_keys(&key);
        assert_eq!((keys.encryption.len(), keys.authentication.len()), (64, 64));
        assert_ne!(
            keys.encryption,
            data_encoding::HEXLOWER.encode(key.derive("alert").as_slice())
        );
        assert_eq!(keys.topic, topic(&key));
    }

    /// The vector of NIST SP 800-38A (F.5.5, CTR-AES256.Encrypt, first
    /// block): the counter mode of `openssl enc -aes-256-ctr`.
    #[test]
    fn the_stream_cipher_is_the_standard_one() {
        use ctr::cipher::{KeyIvInit, StreamCipher};
        let key = data_encoding::HEXLOWER
            .decode(b"603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4")
            .unwrap();
        let iv = data_encoding::HEXLOWER
            .decode(b"f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff")
            .unwrap();
        let mut block = data_encoding::HEXLOWER
            .decode(b"6bc1bee22e409f96e93d7e117393172a")
            .unwrap();
        Aes256Ctr::new_from_slices(&key, &iv)
            .unwrap()
            .apply_keystream(&mut block);
        assert_eq!(
            data_encoding::HEXLOWER.encode(&block),
            "601ec313775789a5b7a7f504bbf3d228"
        );
    }

    #[test]
    fn topics_are_long_and_tied_to_the_key() {
        let key = SyncKey::from_bytes(&[1u8; 32]).unwrap();
        let name = topic(&key);
        assert_eq!(name.len(), 26);
        assert!(
            name.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        );
        assert_eq!(name, topic(&key));
        assert_ne!(name, topic(&SyncKey::from_bytes(&[2u8; 32]).unwrap()));
        assert_eq!(
            topic_url("ntfy.example.org/", "t"),
            "https://ntfy.example.org/t"
        );
        assert_eq!(topic_url("", "t"), "https://ntfy.sh/t");
        assert_eq!(
            topic_url("http://10.0.2.2:8080", "t"),
            "http://10.0.2.2:8080/t"
        );
    }

    #[test]
    fn the_stream_gives_only_messages() {
        assert_eq!(
            parse_ntfy_line(r#"{"id":"a","time":1,"event":"open","topic":"t"}"#),
            None
        );
        assert_eq!(
            parse_ntfy_line(r#"{"id":"b","time":2,"event":"keepalive","topic":"t"}"#),
            None
        );
        assert_eq!(
            parse_ntfy_line(
                r#"{"id":"c","time":3,"expires":9,"event":"message","topic":"t","message":"ff1:x"}"#
            ),
            Some(NtfyMessage {
                id: "c".to_owned(),
                time: 3,
                message: "ff1:x".to_owned()
            })
        );
        assert_eq!(parse_ntfy_line("not json"), None);
    }
}
