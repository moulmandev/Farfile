//! The history a server's collector keeps (one line a minute in
//! `~/.local/share/farfile`, see the desktop's `monitor::collector`), read
//! back as figures: what the desktop's charts and the phone's draw while
//! nobody was watching. The script itself, and installing it, stay with the
//! desktop.

use std::collections::BTreeMap;

use crate::stats::{self, CpuTimes, Disk};

/// Two lines further apart than this are not compared: what happened in
/// between is not known.
pub const LONGEST_STEP: i64 = 300;

/// What the phone runs to read the lines after `since` (the server's
/// clock), then the server's clock.
pub fn read_command(since: i64) -> String {
    // The inner shell reads the awk program in double quotes: its `$2` is
    // escaped for it.
    format!(
        r#"env LC_ALL=C sh -c 'd=$HOME/.local/share/farfile; echo @@lines; cat "$d"/[0-7] 2>/dev/null | awk -v s={since} "\$2 > s"; echo @@now; date +%s'"#
    )
}

/// The figures of one moment, as the charts draw them: shares from 0 to 1,
/// the load per core, rates in bytes a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures {
    /// Unix seconds.
    pub at: i64,
    pub cpu: Option<f32>,
    pub memory: Option<f32>,
    /// The fullest disk.
    pub disk: Option<f32>,
    pub load: Option<f32>,
    pub rx: Option<f32>,
    pub tx: Option<f32>,
}

/// The counters of one `c` line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counters {
    /// Unix seconds, on the server's clock.
    pub at: i64,
    pub cpu: CpuTimes,
    /// Total and available, in KiB.
    pub memory: Option<(u64, u64)>,
    /// Over 5 minutes.
    pub load: Option<f64>,
    pub cores: Option<u32>,
    /// Bytes received and sent since boot.
    pub traffic: Option<(u64, u64)>,
}

/// A line written by the script.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Counters(Counters),
    /// How full a disk was, in KiB.
    Disk {
        at: i64,
        used: u64,
        available: u64,
        mount: String,
    },
}

pub fn parse_line(line: &str) -> Option<Line> {
    let words: Vec<&str> = line.splitn(5, ' ').collect();
    match words[..] {
        ["d", at, used, available, mount] if !mount.is_empty() => Some(Line::Disk {
            at: at.parse().ok()?,
            used: used.parse().ok()?,
            available: available.parse().ok()?,
            mount: mount.to_owned(),
        }),
        ["c", ..] => {
            let words: Vec<&str> = line.split(' ').collect();
            let [
                _,
                at,
                busy,
                total,
                memory,
                available,
                load,
                cores,
                received,
                sent,
            ] = words[..]
            else {
                return None;
            };
            let number = |word: &str| word.parse::<u64>().ok();
            let memory = number(memory)
                .filter(|total| *total > 0)
                .zip(number(available));
            Some(Line::Counters(Counters {
                at: at.parse().ok()?,
                cpu: CpuTimes {
                    busy: number(busy)?,
                    total: number(total)?,
                },
                memory,
                load: load.parse().ok().filter(|load: &f64| load.is_finite()),
                cores: cores.parse().ok().filter(|cores| *cores > 0),
                traffic: number(received).zip(number(sent)),
            }))
        }
        _ => None,
    }
}

/// What [`read_command`] printed: the lines, and the server's clock.
pub fn parse_read(output: &str) -> (Vec<Line>, Option<i64>) {
    let (mut lines, mut now, mut section) = (Vec::new(), None, "");
    for line in output.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(name) = line.strip_prefix("@@") {
            section = name.trim();
            continue;
        }
        match section {
            "lines" => lines.extend(parse_line(line)),
            "now" => now = line.trim().parse().ok(),
            _ => {}
        }
    }
    (lines, now)
}

/// The readings to add to the history: those after `after` and not after
/// `until`, on this computer's clock (the server's plus `offset`), oldest
/// first, each with the disks read at the same time.
pub fn backfill(lines: &[Line], offset: i64, after: i64, until: i64) -> Vec<(Figures, Vec<Disk>)> {
    let mut counters: Vec<&Counters> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Counters(counters) => Some(counters),
            Line::Disk { .. } => None,
        })
        .collect();
    counters.sort_by_key(|counters| counters.at);
    counters.dedup_by_key(|counters| counters.at);
    let mut groups: BTreeMap<i64, Vec<Disk>> = BTreeMap::new();
    for line in lines {
        if let Line::Disk {
            at,
            used,
            available,
            mount,
        } = line
        {
            let group = groups.entry(*at).or_default();
            if group.iter().all(|disk| disk.mount != *mount) {
                group.push(Disk {
                    device: String::new(),
                    mount: mount.clone(),
                    size: (used + available).saturating_mul(1024),
                    used: used.saturating_mul(1024),
                    available: available.saturating_mul(1024),
                });
            }
        }
    }

    let mut groups = groups.into_iter().peekable();
    let mut fullest: Option<f32> = None;
    let mut previous: Option<&Counters> = None;
    let mut points = Vec::new();
    for current in counters {
        let mut disks = Vec::new();
        while let Some((at, _)) = groups.peek() {
            if *at > current.at {
                break;
            }
            let Some((at, group)) = groups.next() else {
                break;
            };
            fullest = stats::fullest(&group).map(Disk::fraction);
            if at == current.at {
                disks = group;
            }
        }
        let before =
            previous.filter(|before| (1..=LONGEST_STEP).contains(&(current.at - before.at)));
        previous = Some(current);
        let at = current.at + offset;
        if at <= after || at > until {
            continue;
        }
        let cpu = before.and_then(|before| stats::cpu_usage(before.cpu, current.cpu));
        let seconds = before.map_or(0, |before| current.at - before.at) as f64;
        let rate = |from: u64, to: u64| {
            to.checked_sub(from)
                .map(|bytes| (bytes as f64 / seconds) as f32)
        };
        let rates = before.and_then(|before| {
            let ((received_before, sent_before), (received, sent)) =
                before.traffic.zip(current.traffic)?;
            rate(received_before, received).zip(rate(sent_before, sent))
        });
        let point = Figures {
            at,
            cpu,
            memory: current
                .memory
                .map(|(total, available)| (total - available.min(total)) as f32 / total as f32),
            disk: fullest,
            load: current
                .load
                .zip(current.cores)
                .map(|(load, cores)| (load / f64::from(cores)) as f32),
            rx: rates.map(|(received, _)| received),
            tx: rates.map(|(_, sent)| sent),
        };
        points.push((point, disks));
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_phone_reads_comes_back_as_figures() {
        let output = "@@lines\nc 1000 100 1000 2000000 1000000 0.5 2 100 200\nd 1000 30 70 /\nc 1060 160 1100 2000000 500000 1.0 2 700 500\n@@now\n1065\n";
        let (lines, now) = parse_read(output);
        assert_eq!((lines.len(), now), (3, Some(1065)));
        let points = backfill(&lines, 5, 0, i64::MAX);
        assert_eq!(points.len(), 2);
        let (second, _) = points[1];
        assert_eq!(second.at, 1065);
        assert_eq!(second.cpu, Some(0.6));
        assert_eq!(second.memory, Some(0.75));
        assert_eq!(second.disk, Some(0.3));
        assert_eq!(second.load, Some(0.5));
        assert_eq!((second.rx, second.tx), (Some(10.0), Some(5.0)));
        assert!(read_command(1234).contains("s=1234"));
    }
}
