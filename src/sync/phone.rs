//! The dashboard's alerts, sent to the paired phones through ntfy (see
//! `farfile_core::push`), by a thread of their own so that a slow server
//! never holds up a watch.
//!
//! The window says where to send them ([`configure`]) whenever the
//! preferences or the pairing change; the watches hand over each alert
//! they tell the user about ([`send`]). Nothing is sent from tests or
//! script runs, as no notification is shown from them either.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use farfile_core::crypto::SyncKey;
use farfile_core::push::{self, Alert};

use crate::monitor::alerts::{Level, Metric};
use crate::monitor::{self, Happening};

/// Where alerts go.
#[derive(Clone)]
pub struct Target {
    pub key: SyncKey,
    pub server: String,
    /// This computer's name, in each alert.
    pub device: String,
}

static TARGET: Mutex<Option<Target>> = Mutex::new(None);
static QUEUE: OnceLock<Sender<Alert>> = OnceLock::new();

/// Sending tries this many times, waiting longer each time.
const TRIES: u32 = 3;

pub fn configure(target: Option<Target>) {
    *lock() = target;
}

pub fn is_on() -> bool {
    lock().is_some()
}

/// Where alerts go now, if phones get them: what a server's collector is
/// given to send its own (see `farfile_core::push::server_keys`).
pub fn target() -> Option<Target> {
    lock().clone()
}

fn lock() -> std::sync::MutexGuard<'static, Option<Target>> {
    TARGET.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Sends an alert the dashboard told the user about, if phones get them.
pub fn send(alert: &monitor::Alert) {
    if cfg!(test) || crate::dev::active() || !is_on() {
        return;
    }
    let device = lock().as_ref().map(|target| target.device.clone()).unwrap_or_default();
    queue(convert(alert, &device));
}

/// Queues an alert for the sending thread, started on first use.
fn queue(alert: Alert) {
    let sender = QUEUE.get_or_init(|| {
        let (sender, alerts) = channel::<Alert>();
        let _ = std::thread::Builder::new().name("phone-alerts".to_owned()).spawn(move || {
            let agent = farfile_core::http::agent(super::provider(), super::USER_AGENT);
            for alert in alerts {
                for attempt in 0..TRIES {
                    let Some(target) = lock().clone() else { break };
                    match push::publish(&agent, &target.server, &target.key, &alert) {
                        Ok(()) => break,
                        Err(error) => {
                            eprintln!("phone alert not sent ({}/{TRIES}): {error:#}", attempt + 1);
                            std::thread::sleep(Duration::from_secs(5 << attempt));
                        }
                    }
                }
            }
        });
        sender
    });
    let _ = sender.send(alert);
}

/// The alert as phones read it. The text is the one shown here, in this
/// computer's language; the other fields let a phone write its own.
pub fn convert(alert: &monitor::Alert, device: &str) -> Alert {
    let (metric, level, value) = match &alert.happening {
        Happening::Changed(change) => (
            metric_name(&change.metric),
            match change.to {
                Some(Level::Critical) => "critical",
                Some(Level::Warning) => "warning",
                None => "ok",
            },
            Some(change.value),
        ),
        Happening::Refused(_) => ("refused".to_owned(), "critical", None),
    };
    Alert {
        id: Alert::new_id(),
        at: alert.at.timestamp_millis(),
        server_id: alert.profile_id.clone(),
        server: alert.name.clone(),
        metric,
        level: level.to_owned(),
        title: alert.name.clone(),
        body: alert.text(),
        value,
        limit: None,
        from: device.to_owned(),
    }
}

fn metric_name(metric: &Metric) -> String {
    match metric {
        Metric::Disk(mount) => format!("disk:{mount}"),
        Metric::Memory => "memory".to_owned(),
        Metric::Cpu => "cpu".to_owned(),
        Metric::Swap => "swap".to_owned(),
        Metric::Load => "load".to_owned(),
        Metric::Offline => "offline".to_owned(),
    }
}

/// The alert of the "send a test" button.
pub fn test_alert(device: &str) -> Alert {
    Alert {
        id: Alert::new_id(),
        at: farfile_core::now_ms(),
        metric: "test".to_owned(),
        level: "info".to_owned(),
        title: tr!("Alerte de test").to_owned(),
        body: tr!("Envoyée par {device} : les alertes du tableau de bord arriveront ici.", device),
        from: device.to_owned(),
        ..Alert::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::alerts::Change;

    #[test]
    fn an_alert_becomes_what_phones_read() {
        let alert = monitor::Alert {
            profile_id: "p1".to_owned(),
            name: "LordsHelper".to_owned(),
            happening: Happening::Changed(Change {
                metric: Metric::Disk("/var".to_owned()),
                from: Some(Level::Warning),
                to: Some(Level::Critical),
                value: 96.0,
            }),
            at: chrono::Local::now(),
            told: true,
        };
        let sent = convert(&alert, "THEO-PC");
        assert_eq!((sent.metric.as_str(), sent.level.as_str()), ("disk:/var", "critical"));
        assert_eq!((sent.server_id.as_str(), sent.server.as_str(), sent.from.as_str()), ("p1", "LordsHelper", "THEO-PC"));
        assert_eq!(sent.value, Some(96.0));
        assert!(!sent.body.is_empty());

        let refused = monitor::Alert {
            happening: Happening::Refused("denied".to_owned()),
            ..alert
        };
        assert_eq!(convert(&refused, "x").level, "critical");
    }

    /// Through the sending thread to a real ntfy and back:
    /// `S3V_TEST_NTFY=http://127.0.0.1:port` (a throwaway
    /// binwiederhier/ntfy container).
    #[test]
    #[ignore]
    fn a_queued_alert_reaches_a_live_ntfy() {
        let server = std::env::var("S3V_TEST_NTFY").expect("S3V_TEST_NTFY=http://127.0.0.1:port");
        let key = SyncKey::generate().unwrap();
        configure(Some(Target {
            key: key.clone(),
            server: server.clone(),
            device: "TEST-PC".to_owned(),
        }));
        let alert = monitor::Alert {
            profile_id: "p1".to_owned(),
            name: "LordsHelper".to_owned(),
            happening: Happening::Changed(Change {
                metric: Metric::Memory,
                from: None,
                to: Some(Level::Warning),
                value: 91.0,
            }),
            at: chrono::Local::now(),
            told: true,
        };
        queue(convert(&alert, "TEST-PC"));

        let agent = farfile_core::http::agent(crate::sync::provider(), "test");
        let url = format!("{}/json?poll=1", push::topic_url(&server, &push::topic(&key)));
        let mut received = None;
        for _ in 0..50 {
            let text = agent.get(&url).call().unwrap().body_mut().read_to_string().unwrap();
            received = text
                .lines()
                .filter_map(push::parse_ntfy_line)
                .find_map(|message| push::open(&key, &message.message));
            if received.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        configure(None);
        let received = received.expect("the alert came through");
        assert_eq!((received.server.as_str(), received.metric.as_str(), received.level.as_str()), ("LordsHelper", "memory", "warning"));
        assert_eq!(received.from, "TEST-PC");
    }
}
