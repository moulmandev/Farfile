//! What the phone's charts draw: each watched server's recent figures, from
//! two sources merged by the second.
//!
//! - The phone's own readings, every few seconds while the dashboard shows
//!   ([`record`]).
//! - The lines the server's collector kept while nobody watched, when the
//!   computer installed one (`farfile_core::history`). They are read over the
//!   session the dashboard already has open: the range asked for the first
//!   time, then what is new at most once a minute ([`fetch`]).
//!
//! Kept in memory only, for eight days at most: the collector has the rest.
//!
//! Kept out of [`crate::api`], which flutter_rust_bridge turns into Dart.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use farfile_core::history::{self, Figures};

use crate::dashboard::{Kept, COMMAND_TIMEOUT};

/// What is kept of a server.
const KEPT: i64 = 8 * 24 * 3600;
/// Between two reads of what the collector wrote.
const FETCH_EVERY: Duration = Duration::from_secs(60);
/// Points handed to a chart, at most.
pub const MAX_POINTS: usize = 240;

#[derive(Default)]
struct Archive {
    /// By Unix second, on the phone's clock.
    points: BTreeMap<i64, Figures>,
    /// The oldest moment the collector was asked about (phone's clock).
    covered_from: Option<i64>,
    /// The newest line read, on the server's clock.
    newest_line: Option<i64>,
    fetched: Option<Instant>,
    /// The server has a collector that wrote something.
    collector: bool,
}

fn archives() -> &'static Mutex<HashMap<String, Archive>> {
    static ARCHIVES: OnceLock<Mutex<HashMap<String, Archive>>> = OnceLock::new();
    ARCHIVES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn now() -> i64 {
    farfile_core::now_ms() / 1000
}

/// Adds a reading of the phone's own.
pub fn record(id: &str, figures: Figures) {
    let mut archives = lock(archives());
    let archive = archives.entry(id.to_owned()).or_default();
    archive.points.insert(figures.at, figures);
    let oldest = figures.at - KEPT;
    archive.points.retain(|at, _| *at >= oldest);
}

/// Reads what the collector of the server wrote, over the session the
/// dashboard keeps: back to `range` seconds ago the first time a range
/// reaches that far, otherwise only what is new, once a minute. Nothing
/// happens without a session (the next reading opens one).
pub fn fetch(id: &str, kept: Option<&Kept>, range: i64) {
    let Some(kept) = kept else { return };
    let now = now();
    let wanted_from = now - range;
    let since = {
        let archives = lock(archives());
        let archive = archives.get(id);
        let back = archive
            .and_then(|archive| archive.covered_from)
            .is_none_or(|covered| covered > wanted_from + 60);
        let fresh = archive
            .and_then(|archive| archive.fetched)
            .is_some_and(|at| at.elapsed() < FETCH_EVERY);
        match (back, archive.and_then(|archive| archive.newest_line)) {
            // Lines are asked for on the server's clock: a little earlier,
            // in case the clocks disagree.
            (true, _) => wanted_from - 300,
            (false, Some(newest)) if !fresh => newest,
            (false, None) if !fresh => wanted_from - 300,
            _ => return,
        }
    };
    let Ok(output) = kept
        .session
        .exec(&history::read_command(since), COMMAND_TIMEOUT)
    else {
        return;
    };
    let (lines, server_now) = history::parse_read(&output);
    let offset = server_now.map_or(0, |server_now| now - server_now);
    let newest = lines
        .iter()
        .map(|line| match line {
            history::Line::Counters(counters) => counters.at,
            history::Line::Disk { at, .. } => *at,
        })
        .max();
    let points = history::backfill(&lines, offset, i64::MIN, now);

    let mut archives = lock(archives());
    let archive = archives.entry(id.to_owned()).or_default();
    for (figures, _) in points {
        archive.points.entry(figures.at).or_insert(figures);
    }
    archive.collector |= newest.is_some();
    archive.newest_line = archive.newest_line.max(newest);
    archive.covered_from = Some(
        archive
            .covered_from
            .map_or(wanted_from, |covered| covered.min(wanted_from)),
    );
    archive.fetched = Some(Instant::now());
}

/// The figures of the last `range` seconds, averaged into at most
/// [`MAX_POINTS`] steps; whether some came from the collector; the step.
pub fn view(id: &str, range: i64) -> (Vec<Figures>, bool, i64) {
    let now = now();
    let start = now - range;
    let step = (range / MAX_POINTS as i64).max(5);
    let archives = lock(archives());
    let Some(archive) = archives.get(id) else {
        return (Vec::new(), false, step);
    };
    let mut buckets: BTreeMap<i64, Sums> = BTreeMap::new();
    for (at, figures) in archive.points.range(start..=now) {
        buckets.entry((at - start) / step).or_default().add(figures);
    }
    let points = buckets.into_values().map(|sums| sums.mean()).collect();
    (points, archive.collector, step)
}

/// Forgets every server: unpaired.
pub fn clear() {
    lock(archives()).clear();
}

#[derive(Default)]
struct Sums {
    at: i64,
    count: i64,
    values: [(f32, u32); 6],
}

impl Sums {
    fn add(&mut self, figures: &Figures) {
        self.at += figures.at;
        self.count += 1;
        let values = [
            figures.cpu,
            figures.memory,
            figures.disk,
            figures.load,
            figures.rx,
            figures.tx,
        ];
        for (sum, value) in self.values.iter_mut().zip(values) {
            if let Some(value) = value {
                sum.0 += value;
                sum.1 += 1;
            }
        }
    }

    fn mean(&self) -> Figures {
        let mean = |index: usize| {
            let (sum, count) = self.values[index];
            (count > 0).then(|| sum / count as f32)
        };
        Figures {
            at: self.at / self.count.max(1),
            cpu: mean(0),
            memory: mean(1),
            disk: mean(2),
            load: mean(3),
            rx: mean(4),
            tx: mean(5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_averaged_into_steps() {
        let id = "history-test";
        let now = now();
        for second in 0..600 {
            record(
                id,
                Figures {
                    at: now - 600 + second,
                    cpu: Some(if second % 2 == 0 { 0.2 } else { 0.4 }),
                    memory: (second < 300).then_some(0.5),
                    ..Figures::default()
                },
            );
        }
        let (points, collector, step) = view(id, 600);
        assert!(!collector);
        assert_eq!(step, 5);
        assert!(
            points.len() <= MAX_POINTS && points.len() >= 100,
            "{}",
            points.len()
        );
        assert!(points
            .iter()
            .all(|point| (point.cpu.unwrap() - 0.3).abs() < 0.05));
        assert_eq!(points.first().unwrap().memory, Some(0.5));
        assert_eq!(
            points.last().unwrap().memory,
            None,
            "a figure missing is not made up"
        );
        let (wider, _, step) = view(id, 7 * 24 * 3600);
        assert_eq!(step, 7 * 24 * 3600 / MAX_POINTS as i64);
        assert!(wider.len() <= 2);
        lock(archives()).remove(id);
    }

    /// The lines of a server's collector, read over a session:
    /// `S3V_TEST_SFTP=user:password@host:port` (a throwaway
    /// linuxserver/openssh-server: the test writes the lines itself).
    #[test]
    #[ignore]
    fn a_live_collector_fills_the_charts() {
        use farfile_core::ssh;
        let spec = std::env::var("S3V_TEST_SFTP").expect("S3V_TEST_SFTP=user:password@host:port");
        let (credentials, address) = spec.rsplit_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (host, port) = address.rsplit_once(':').unwrap();
        let target = ssh::Target {
            host: host.to_owned(),
            port: port.parse().unwrap(),
            user: user.to_owned(),
            password: password.to_owned(),
            ..ssh::Target::default()
        };
        let session = ssh::connect(&target, Duration::from_secs(20)).unwrap();
        // Two hours of lines, one a minute, ending now on the server's
        // clock, as the collector writes them.
        let server_now: i64 = session
            .exec("date +%s", Duration::from_secs(20))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut lines = String::new();
        for minute in (0..=120i64).rev() {
            let at = server_now - minute * 60;
            let tick = 120 - minute;
            lines.push_str(&format!(
                "c {at} {} {} 2000000 1000000 0.5 2 {} {}\n",
                tick * 50,
                tick * 100,
                tick * 6000,
                tick * 3000
            ));
            if minute % 15 == 0 {
                lines.push_str(&format!("d {at} 30 70 /\n"));
            }
        }
        session
            .write_file(".local/share/farfile/0", lines.as_bytes())
            .unwrap();
        let kept = Kept {
            session,
            address: String::new(),
            previous: None,
            used: Instant::now(),
        };
        let id = "live-history-test";
        fetch(id, Some(&kept), 3600);
        let (points, collector, _) = view(id, 3600);
        assert!(collector, "the collector's lines were read");
        assert!(points.len() >= 50, "{} points over the hour", points.len());
        let last = points.last().unwrap();
        assert_eq!(last.memory, Some(0.5));
        assert_eq!(last.disk, Some(0.3));
        assert!(last.cpu.is_some() && last.rx.is_some());
        // Asking for more reads further back.
        fetch(id, Some(&kept), 2 * 3600);
        assert!(view(id, 2 * 3600).0.len() > points.len());
        let _ = kept
            .session
            .exec("rm -rf $HOME/.local/share/farfile", Duration::from_secs(20));
        lock(archives()).remove(id);
    }
}
