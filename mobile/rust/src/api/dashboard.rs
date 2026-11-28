//! The phone's dashboard: the figures of a watched server, read over SSH
//! with what the computer synchronised (password, key file, identity), and
//! the host keys trusted here (see [`crate::dashboard`]).

use anyhow::Result;

use crate::dashboard::{self as board, Reach};
use crate::local::{open, Local};

/// A figure that thresholds apply to: a share in percent, or the load per
/// core.
pub struct Figure {
    pub value: f32,
    /// `ok`, `warning`, `critical`, or `off` when not watched.
    pub level: String,
    pub warning: f32,
    pub critical: f32,
}

pub struct DiskFigure {
    pub mount: String,
    pub device: String,
    /// In bytes.
    pub size: u64,
    pub used: u64,
    pub available: u64,
    pub percent: f32,
    pub level: String,
    /// Where its warning starts, in percent; 0 when disks are not watched.
    pub warning: f32,
}

/// One reading of a server, or why there is none.
pub struct ServerReading {
    pub id: String,
    /// `ok`, `unsupported` (not a Linux server) or `error`.
    pub state: String,
    /// With `error`: `unreachable`, `login`, `host_key`, `jump`, `agent`,
    /// `no_credentials`, `not_ssh`, `missing` or `other`.
    pub error_kind: String,
    /// The error in a few words (English), for `other` mostly.
    pub error: String,
    /// With `host_key`: the key trusted, and the one the server shows.
    pub expected_key: String,
    pub seen_key: String,
    pub host: String,
    /// The distribution, or the kernel.
    pub system: String,
    pub uptime_seconds: Option<f64>,
    pub cpu: Option<Figure>,
    pub memory: Option<Figure>,
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    pub swap: Option<Figure>,
    pub swap_used: Option<u64>,
    pub swap_total: Option<u64>,
    /// Per core, over 5 minutes.
    pub load: Option<Figure>,
    /// 1, 5 and 15 minutes; empty when unknown.
    pub load_average: Vec<f64>,
    pub cores: Option<u32>,
    /// The root first, then the fullest.
    pub disks: Vec<DiskFigure>,
    /// Bytes per second.
    pub received_per_second: Option<f64>,
    pub sent_per_second: Option<f64>,
    /// When it was read (ms since 1970).
    pub at: i64,
}

impl ServerReading {
    fn empty(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            state: "error".to_owned(),
            error_kind: String::new(),
            error: String::new(),
            expected_key: String::new(),
            seen_key: String::new(),
            host: String::new(),
            system: String::new(),
            uptime_seconds: None,
            cpu: None,
            memory: None,
            memory_used: None,
            memory_total: None,
            swap: None,
            swap_used: None,
            swap_total: None,
            load: None,
            load_average: Vec::new(),
            cores: None,
            disks: Vec::new(),
            received_per_second: None,
            sent_per_second: None,
            at: farfile_core::now_ms(),
        }
    }

    fn failed(id: &str, kind: &str, error: String) -> Self {
        Self {
            error_kind: kind.to_owned(),
            error,
            ..Self::empty(id)
        }
    }
}

/// Reads the watched server `id`. Its session stays open for the next
/// reading (a minute at most without one): call every few seconds while
/// the dashboard shows. Failures to reach the server come back in the
/// reading; an error is only for a pairing or a data folder that cannot be
/// read.
pub fn read_server(code: String, data_dir: String, id: String) -> Result<ServerReading> {
    let (_, key) = open(&code)?;
    let items = Local::new(&data_dir, key).load_items()?;
    board::close_idle(false);
    let mut target = match board::reach(&items, &id) {
        Some(Reach::Login(target)) => target,
        Some(Reach::Jump) => return Ok(ServerReading::failed(&id, "jump", String::new())),
        Some(Reach::AgentOnly) => return Ok(ServerReading::failed(&id, "agent", String::new())),
        Some(Reach::NotSsh) => return Ok(ServerReading::failed(&id, "not_ssh", String::new())),
        Some(Reach::NoCredentials) => {
            return Ok(ServerReading::failed(&id, "no_credentials", String::new()))
        }
        None => return Ok(ServerReading::failed(&id, "missing", String::new())),
    };
    let address = board::address(&target);
    let trusted = board::Trusted::new(&data_dir);
    let expected = board::expected_key(&items, &trusted, &address);
    target.host_key = match &expected {
        Some(print) => farfile_core::ssh::HostKey::Expect(print.clone()),
        None => farfile_core::ssh::HostKey::Learn,
    };
    let slot = board::slot(&id);
    let mut result = board::read(&slot, &target);
    if let Err(error) = &result {
        // A key that changed here but that the computer already trusts:
        // the server was reinstalled and the computer told the user.
        if let (_, Some((_, seen))) = board::kind_of(error) {
            if board::computer_key(&items, &address).as_deref() == Some(seen.as_str()) {
                trusted.set(&address, &seen)?;
                target.host_key = farfile_core::ssh::HostKey::Expect(seen);
                result = board::read(&slot, &target);
            }
        }
    }
    let reading = match result {
        Ok(reading) => reading,
        Err(error) => {
            let (kind, keys) = board::kind_of(&error);
            let (expected_key, seen_key) = keys.unwrap_or_default();
            return Ok(ServerReading {
                expected_key,
                seen_key,
                ..ServerReading::failed(&id, kind, format!("{error:#}"))
            });
        }
    };
    if expected.is_none() && !reading.host_key.is_empty() {
        // First visit: remember the key, so that a change is caught.
        trusted.set(&address, &reading.host_key)?;
    }
    crate::history::record(&id, live_figures(&reading));
    Ok(figures(&id, &board::rules_for(&items, &id), reading))
}

/// A reading as the charts keep it.
fn live_figures(reading: &board::Reading) -> farfile_core::history::Figures {
    let sample = &reading.sample;
    let memory = sample.memory.filter(|memory| memory.total > 0);
    farfile_core::history::Figures {
        at: crate::history::now(),
        cpu: reading.cpu,
        memory: memory.map(|memory| memory.used() as f32 / memory.total as f32),
        disk: farfile_core::stats::fullest(&sample.disks).map(|disk| disk.fraction()),
        load: match (sample.load, sample.cores.filter(|cores| *cores > 0)) {
            (Some([_, five, _]), Some(cores)) => Some((five / f64::from(cores)) as f32),
            _ => None,
        },
        rx: reading.network.map(|(received, _)| received as f32),
        tx: reading.network.map(|(_, sent)| sent as f32),
    }
}

/// One moment of a chart. Shares in percent, the load per core, the
/// network in bytes a second.
pub struct HistoryPoint {
    /// Unix seconds.
    pub at: i64,
    pub cpu: Option<f32>,
    pub memory: Option<f32>,
    /// The fullest disk.
    pub disk: Option<f32>,
    pub load: Option<f32>,
    pub received: Option<f32>,
    pub sent: Option<f32>,
}

/// What a server's charts draw over a range.
pub struct ServerHistory {
    pub points: Vec<HistoryPoint>,
    /// Some came from the server's collector, which kept them while
    /// nobody watched; otherwise they start with this phone's readings.
    pub from_collector: bool,
    /// The width of a point, in seconds: a gap wider than a few of them
    /// is a time nobody read the server.
    pub step_seconds: i64,
}

/// The figures of the server `id` over the last `range_seconds`: what the
/// phone read, and what the server's collector kept, when it has one (read
/// over the dashboard's session: call after [`read_server`]).
pub fn server_history(id: String, range_seconds: i64) -> ServerHistory {
    let range = range_seconds.clamp(60, 8 * 24 * 3600);
    let slot = board::slot(&id);
    {
        let kept = slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::history::fetch(&id, kept.as_ref(), range);
    }
    let (points, from_collector, step_seconds) = crate::history::view(&id, range);
    let percent = |share: Option<f32>| share.map(|share| share * 100.0);
    ServerHistory {
        points: points
            .into_iter()
            .map(|figures| HistoryPoint {
                at: figures.at,
                cpu: percent(figures.cpu),
                memory: percent(figures.memory),
                disk: percent(figures.disk),
                load: figures.load,
                received: figures.rx,
                sent: figures.tx,
            })
            .collect(),
        from_collector,
        step_seconds,
    }
}

fn figures(id: &str, rules: &board::Rules, reading: board::Reading) -> ServerReading {
    let sample = reading.sample;
    let figure = |threshold: &board::Threshold, value: f32| Figure {
        value,
        level: threshold.level(value).to_owned(),
        warning: threshold.warning,
        critical: threshold.critical.max(threshold.warning),
    };
    let memory = sample.memory.filter(|memory| memory.total > 0);
    let load = match (sample.load, sample.cores.filter(|cores| *cores > 0)) {
        (Some([_, five, _]), Some(cores)) => {
            Some(figure(&rules.load, (five / f64::from(cores)) as f32))
        }
        _ => None,
    };
    ServerReading {
        state: if sample.is_useful() {
            "ok"
        } else {
            "unsupported"
        }
        .to_owned(),
        host: sample.host.clone().unwrap_or_default(),
        system: sample.system.clone().unwrap_or_default(),
        uptime_seconds: sample.uptime,
        cpu: reading.cpu.map(|cpu| figure(&rules.cpu, cpu * 100.0)),
        memory: memory.map(|memory| {
            figure(
                &rules.memory,
                memory.used() as f32 / memory.total as f32 * 100.0,
            )
        }),
        memory_used: memory.map(|memory| memory.used()),
        memory_total: memory.map(|memory| memory.total),
        swap: memory.filter(|memory| memory.swap_total > 0).map(|memory| {
            figure(
                &rules.swap,
                memory.swap_used() as f32 / memory.swap_total as f32 * 100.0,
            )
        }),
        swap_used: memory.map(|memory| memory.swap_used()),
        swap_total: memory.map(|memory| memory.swap_total),
        load,
        load_average: sample.load.map(|load| load.to_vec()).unwrap_or_default(),
        cores: sample.cores,
        disks: sample
            .disks
            .iter()
            .map(|disk| {
                let percent = disk.fraction() * 100.0;
                DiskFigure {
                    mount: disk.mount.clone(),
                    device: disk.device.clone(),
                    size: disk.size,
                    used: disk.used,
                    available: disk.available,
                    percent,
                    level: rules.disk.level(percent).to_owned(),
                    warning: if rules.disk.enabled {
                        rules.disk.warning
                    } else {
                        0.0
                    },
                }
            })
            .collect(),
        received_per_second: reading.network.map(|(received, _)| received),
        sent_per_second: reading.network.map(|(_, sent)| sent),
        error_kind: String::new(),
        ..ServerReading::empty(id)
    }
}

/// Trusts the key a server now shows, after the user saw both: the next
/// reading expects it.
pub fn trust_host_key(
    code: String,
    data_dir: String,
    id: String,
    fingerprint: String,
) -> Result<()> {
    let (_, key) = open(&code)?;
    let items = Local::new(&data_dir, key).load_items()?;
    let Some(Reach::Login(target)) = board::reach(&items, &id) else {
        anyhow::bail!("not a server this phone logs in to");
    };
    board::Trusted::new(&data_dir).set(&board::address(&target), fingerprint.trim())?;
    // The session of the old key, if any, goes.
    *board::slot(&id)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    Ok(())
}

/// Closes every session: the dashboard is off screen. The figures read
/// stay for the charts.
pub fn close_dashboard() {
    board::close_idle(true);
}

/// Forgets the figures read: the phone was unpaired.
pub fn forget_history() {
    crate::history::clear();
}

#[cfg(test)]
mod tests {
    use farfile_core::crypto::SyncKey;
    use farfile_core::doc::Items;
    use farfile_core::pairing::Pairing;
    use farfile_core::store::StoreSpec;
    use serde_json::json;

    use super::*;

    /// A phone paired with a key, its items as given.
    fn phone(items: &[(&str, serde_json::Value)]) -> (String, tempfile::TempDir) {
        let key = SyncKey::generate().unwrap();
        let code = Pairing::new(
            "PC".to_owned(),
            StoreSpec::S3 {
                endpoint: "http://127.0.0.1:1".to_owned(),
                region: String::new(),
                bucket: "b".to_owned(),
                prefix: String::new(),
                access_key: "a".to_owned(),
                secret_key: "s".to_owned(),
                path_style: true,
            },
            &key,
            None,
        )
        .encode();
        let dir = tempfile::tempdir().unwrap();
        let items: Items = items
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect();
        Local::new(dir.path().to_str().unwrap(), key)
            .save_items(&items)
            .unwrap();
        (code, dir)
    }

    #[test]
    fn what_cannot_be_reached_says_why_without_connecting() {
        let (code, dir) = phone(&[
            (
                "profile/j",
                json!({"protocol": "sftp", "endpoint": "h", "jump": "bastion"}),
            ),
            (
                "profile/a",
                json!({"protocol": "sftp", "endpoint": "h", "auth": "agent"}),
            ),
        ]);
        let data = dir.path().to_str().unwrap().to_owned();
        for (id, kind) in [("j", "jump"), ("a", "agent"), ("gone", "missing")] {
            let reading = read_server(code.clone(), data.clone(), id.to_owned()).unwrap();
            assert_eq!(
                (reading.state.as_str(), reading.error_kind.as_str()),
                ("error", kind)
            );
        }
    }

    /// Against a throwaway server: `S3V_TEST_MOBILE_SSH=user:password@host:port`,
    /// and `S3V_TEST_MOBILE_KEY` the path of a private key it accepts
    /// (linuxserver/openssh-server with `PUBLIC_KEY`).
    #[test]
    #[ignore]
    fn a_live_server_is_read_with_a_password_or_a_key() {
        let spec = std::env::var("S3V_TEST_MOBILE_SSH")
            .expect("S3V_TEST_MOBILE_SSH=user:password@host:port");
        let key_file = std::env::var("S3V_TEST_MOBILE_KEY")
            .expect("S3V_TEST_MOBILE_KEY=path of a private key");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let port: u16 = port.parse().unwrap();
        let profile =
            json!({"protocol": "sftp", "endpoint": host, "port": port, "access_key": user});
        let mut by_key = profile.clone();
        by_key["auth"] = json!("key");
        let (code, dir) = phone(&[
            ("profile/pw", profile.clone()),
            ("secret/pw", json!(password)),
            ("profile/key", by_key),
            (
                "keyfile/key",
                json!({"name": "id_ed25519", "content": std::fs::read_to_string(&key_file).unwrap()}),
            ),
            // Every disk is over 1 %: the disks are critical.
            (
                "monitor",
                json!({"watched": ["pw", "key"], "rules": {"disk": {"enabled": true, "warning": 0.5, "critical": 1.0}}}),
            ),
        ]);
        let data = dir.path().to_str().unwrap().to_owned();

        let first = read_server(code.clone(), data.clone(), "pw".to_owned()).unwrap();
        assert_eq!(first.state, "ok", "{} {}", first.error_kind, first.error);
        assert!(first.cpu.is_some(), "a first reading is taken twice");
        assert!(first.memory.is_some() && first.memory_total.unwrap() > 0);
        assert!(!first.disks.is_empty());
        assert!(first.disks.iter().all(|disk| disk.level == "critical"));
        assert_eq!(
            first.memory.as_ref().unwrap().warning,
            85.0,
            "the other thresholds keep their default"
        );
        assert_eq!(first.load_average.len(), 3);
        // The key was learnt on first use.
        let trusted = board::Trusted::new(&data);
        let learnt = trusted
            .get(&format!("{host}:{port}"))
            .expect("the key is remembered");
        assert!(learnt.starts_with("SHA256:"));

        let started = std::time::Instant::now();
        let second = read_server(code.clone(), data.clone(), "pw".to_owned()).unwrap();
        assert_eq!(second.state, "ok");
        assert!(started.elapsed() < board::FIRST_GAP, "the session was kept");

        let with_key = read_server(code.clone(), data.clone(), "key".to_owned()).unwrap();
        assert_eq!(
            with_key.state, "ok",
            "{} {}",
            with_key.error_kind, with_key.error
        );

        // Another key than the one trusted is refused, with both shown,
        // until the user trusts it.
        close_dashboard();
        trusted
            .set(&format!("{host}:{port}"), "SHA256:notthekey")
            .unwrap();
        let refused = read_server(code.clone(), data.clone(), "pw".to_owned()).unwrap();
        assert_eq!(refused.error_kind, "host_key");
        assert_eq!(
            (refused.expected_key.as_str(), refused.seen_key.as_str()),
            ("SHA256:notthekey", learnt.as_str())
        );
        trust_host_key(
            code.clone(),
            data.clone(),
            "pw".to_owned(),
            refused.seen_key.clone(),
        )
        .unwrap();
        assert_eq!(
            read_server(code.clone(), data.clone(), "pw".to_owned())
                .unwrap()
                .state,
            "ok"
        );

        // A wrong password says so.
        close_dashboard();
        let (code, dir) = phone(&[("profile/pw", profile), ("secret/pw", json!("wrong"))]);
        let refused = read_server(
            code,
            dir.path().to_str().unwrap().to_owned(),
            "pw".to_owned(),
        )
        .unwrap();
        assert_eq!(refused.error_kind, "login", "{}", refused.error);
    }
}
