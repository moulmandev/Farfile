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

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::crypto::{Purpose, SyncKey};

pub const DEFAULT_SERVER: &str = "https://ntfy.sh";
const PREFIX: &str = "ff1:";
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

/// Reads the text of a message; None when it is not an alert of this key
/// (someone else's message, a damaged one).
pub fn open(key: &SyncKey, text: &str) -> Option<Alert> {
    let body = text.trim().strip_prefix(PREFIX)?;
    let sealed = data_encoding::BASE64URL_NOPAD
        .decode(body.as_bytes())
        .ok()?;
    let plain = key.open(Purpose::Alert, &sealed).ok()?;
    serde_json::from_slice(&plain).ok()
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
