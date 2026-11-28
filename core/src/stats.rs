//! Reading a Linux server's figures over SSH: the script the desktop's
//! overview and dashboard run, and what its output means. Shared with the
//! phone's dashboard. Nothing here connects: see [`crate::ssh`].

use std::collections::HashMap;

/// The script read on every refresh. Run through `sh`, whatever the login
/// shell, in the C locale, with errors silenced: a missing piece is simply
/// absent from the output. Sections start with `@@name` lines.
pub const COMMAND: &str = "env LC_ALL=C sh -c 'exec 2>/dev/null; \
    echo @@host; uname -n; echo @@system; uname -sr; \
    echo @@os; grep -m 1 PRETTY_NAME= /etc/os-release; \
    echo @@stat; head -n 1 /proc/stat; echo @@cpus; nproc; \
    echo @@loadavg; cat /proc/loadavg; echo @@meminfo; cat /proc/meminfo; \
    echo @@uptime; cat /proc/uptime; echo @@net; cat /proc/net/dev; \
    echo @@df; df -P -k; echo @@load; uptime'";

/// Processor time since boot, in ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// In bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    /// What programs can still get without swapping.
    pub available: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

impl Memory {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn swap_used(&self) -> u64 {
        self.swap_total.saturating_sub(self.swap_free)
    }
}

/// Bytes through the network interfaces since boot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
}

/// A mounted file system, in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Disk {
    pub device: String,
    pub mount: String,
    pub size: u64,
    pub used: u64,
    pub available: u64,
}

impl Disk {
    /// How full it is, as `df` counts: the space reserved for the system
    /// is not part of what is left.
    pub fn fraction(&self) -> f32 {
        let usable = self.used + self.available;
        if usable == 0 {
            0.0
        } else {
            self.used as f32 / usable as f32
        }
    }
}

/// One reading of the server, as far as it could be understood.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub host: Option<String>,
    /// The distribution, or else the kernel.
    pub system: Option<String>,
    pub cpu: Option<CpuTimes>,
    pub cores: Option<u32>,
    pub load: Option<[f64; 3]>,
    pub memory: Option<Memory>,
    /// Seconds since boot.
    pub uptime: Option<f64>,
    pub traffic: Option<Traffic>,
    /// The real file systems: the root first, then the fullest.
    pub disks: Vec<Disk>,
}

impl Sample {
    /// Whether the figures that matter are there: this is a Linux server.
    pub fn is_useful(&self) -> bool {
        self.cpu.is_some() || self.memory.is_some()
    }
}

/// The lines of each `@@name` section of the script's output.
fn sections(output: &str) -> HashMap<&str, Vec<&str>> {
    let mut sections: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut current = None;
    for line in output.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(name) = line.strip_prefix("@@") {
            current = Some(name.trim());
            sections.entry(name.trim()).or_default();
        } else if let Some(name) = current {
            sections.entry(name).or_default().push(line);
        }
    }
    sections
}

/// Reads what [`COMMAND`] printed.
pub fn parse(output: &str) -> Sample {
    let sections = sections(output);
    let lines = |name: &str| sections.get(name).map(Vec::as_slice).unwrap_or_default();
    let first = |name: &str| {
        lines(name)
            .iter()
            .map(|line| line.trim())
            .find(|line| !line.is_empty())
    };

    let os = first("os")
        .and_then(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|name| name.trim_matches('"').to_owned())
        .filter(|name| !name.is_empty());
    Sample {
        host: first("host").map(str::to_owned),
        system: os.or_else(|| first("system").map(str::to_owned)),
        cpu: first("stat").and_then(parse_cpu),
        cores: first("cpus").and_then(|line| line.parse().ok()),
        load: first("loadavg")
            .and_then(parse_loadavg)
            .or_else(|| first("load").and_then(parse_uptime_load)),
        memory: parse_meminfo(lines("meminfo")),
        uptime: first("uptime")
            .and_then(|line| line.split_whitespace().next())
            .and_then(|seconds| seconds.parse().ok()),
        traffic: parse_net(lines("net")),
        disks: parse_df(lines("df")),
    }
}

/// The first line of `/proc/stat`: `cpu user nice system idle iowait irq
/// softirq steal guest guest_nice`. Guest time is already counted in user.
fn parse_cpu(line: &str) -> Option<CpuTimes> {
    let mut words = line.split_whitespace();
    if words.next() != Some("cpu") {
        return None;
    }
    let values: Vec<u64> = words.map_while(|word| word.parse().ok()).collect();
    if values.len() < 4 {
        return None;
    }
    let at = |index: usize| values.get(index).copied().unwrap_or(0);
    let idle = at(3) + at(4);
    let busy = at(0) + at(1) + at(2) + at(5) + at(6) + at(7);
    Some(CpuTimes {
        busy,
        total: busy + idle,
    })
}

/// `/proc/loadavg`: `0.31 0.25 0.20 1/123 4567`.
fn parse_loadavg(line: &str) -> Option<[f64; 3]> {
    let values: Vec<f64> = line
        .split_whitespace()
        .take(3)
        .filter_map(|word| word.parse().ok())
        .collect();
    values.try_into().ok()
}

/// What `uptime` prints elsewhere: `… load average: 0.00, 0.01, 0.05` on
/// Linux, `… load averages: 1.52 1.61 1.69` on macOS and the BSDs.
fn parse_uptime_load(line: &str) -> Option<[f64; 3]> {
    let (_, values) = line.split_once("load average")?;
    let values = values
        .trim_start_matches('s')
        .trim_start()
        .strip_prefix(':')?;
    let values: Vec<f64> = values
        .split([',', ' '])
        .filter(|word| !word.is_empty())
        .take(3)
        .filter_map(|word| word.parse().ok())
        .collect();
    values.try_into().ok()
}

/// `/proc/meminfo`, whose values are in kibibytes.
fn parse_meminfo(lines: &[&str]) -> Option<Memory> {
    let values: HashMap<&str, u64> = lines
        .iter()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            let kib: u64 = value.split_whitespace().next()?.parse().ok()?;
            Some((key.trim(), kib * 1024))
        })
        .collect();
    let total = *values.get("MemTotal")?;
    // Kernels before 3.14 do not say what is available: estimate it.
    let available = values.get("MemAvailable").copied().unwrap_or_else(|| {
        ["MemFree", "Buffers", "Cached"]
            .iter()
            .filter_map(|key| values.get(key))
            .sum()
    });
    Some(Memory {
        total,
        available: available.min(total),
        swap_total: values.get("SwapTotal").copied().unwrap_or(0),
        swap_free: values.get("SwapFree").copied().unwrap_or(0),
    })
}

/// Interfaces whose traffic also goes through another one, or that never
/// leave the machine: counting them would count bytes twice.
pub const VIRTUAL_INTERFACES: [&str; 22] = [
    "lo",
    "veth",
    "docker",
    "br",
    "vmbr",
    "virbr",
    "cni",
    "flannel",
    "cali",
    "vxlan",
    "kube",
    "tunl",
    "dummy",
    "lxc",
    "vnet",
    "tap",
    "tun",
    "wg",
    "tailscale",
    "zt",
    "ifb",
    "bond",
];

/// `/proc/net/dev`: two header lines, then `name: rx_bytes … (8 receive
/// fields) tx_bytes …` for each interface.
fn parse_net(lines: &[&str]) -> Option<Traffic> {
    let mut traffic = None::<Traffic>;
    for line in lines {
        let Some((name, counters)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.contains(['.', '@', ' ', '|'])
            || VIRTUAL_INTERFACES
                .iter()
                .any(|prefix| name.starts_with(prefix))
        {
            continue;
        }
        let values: Vec<u64> = counters
            .split_whitespace()
            .filter_map(|word| word.parse().ok())
            .collect();
        let (Some(received), Some(sent)) = (values.first(), values.get(8)) else {
            continue;
        };
        let total = traffic.get_or_insert_default();
        total.received += received;
        total.sent += sent;
    }
    traffic
}

/// Mount points that hold no data of the user's.
const PSEUDO_MOUNTS: [&str; 10] = [
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/snap",
    "/boot/efi",
    "/var/lib/docker",
    "/var/lib/kubelet",
    "/var/lib/containers",
    "/System/Volumes",
];

fn is_real_disk(device: &str, mount: &str, size: u64) -> bool {
    if size == 0 {
        return false;
    }
    if mount == "/" || mount == "/System/Volumes/Data" {
        return true;
    }
    let pseudo = PSEUDO_MOUNTS.iter().any(|prefix| {
        mount == *prefix
            || mount
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    });
    // Block devices, but not the loop ones of snaps and images; ZFS
    // datasets are named `pool/dataset`.
    let device_backed = (device.starts_with("/dev/") && !device.starts_with("/dev/loop"))
        || (!device.starts_with('/') && device.contains('/') && !device.contains(':'));
    !pseudo && device_backed
}

/// `df -P -k`: a header, then `device blocks used available capacity%
/// mount`, where the device and the mount point may hold spaces.
fn parse_df(lines: &[&str]) -> Vec<Disk> {
    let mut disks: Vec<Disk> = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        // The capacity is the first word ending in `%` after three numbers.
        let Some(at) = (4..words.len()).find(|&at| {
            words[at].ends_with('%')
                && words[at - 3..at]
                    .iter()
                    .all(|word| word.parse::<u64>().is_ok())
        }) else {
            continue;
        };
        let number = |index: usize| words[index].parse::<u64>().unwrap_or(0) * 1024;
        let disk = Disk {
            device: words[..at - 3].join(" "),
            mount: words[at + 1..].join(" "),
            size: number(at - 3),
            used: number(at - 2),
            available: number(at - 1),
        };
        if disk.mount.is_empty() || !is_real_disk(&disk.device, &disk.mount, disk.size) {
            continue;
        }
        // The same file system mounted twice: keep the shorter path.
        match disks
            .iter_mut()
            .find(|known| known.device == disk.device && known.device != "overlay")
        {
            Some(known) if disk.mount.len() < known.mount.len() => *known = disk,
            Some(_) => {}
            None => disks.push(disk),
        }
    }
    disks.sort_by(|a, b| {
        (b.mount == "/")
            .cmp(&(a.mount == "/"))
            .then(b.fraction().total_cmp(&a.fraction()))
            .then_with(|| a.mount.cmp(&b.mount))
    });
    disks
}

/// The fullest of the disks, which is the one to watch; the root one, which
/// comes first, when they are as full.
pub fn fullest(disks: &[Disk]) -> Option<&Disk> {
    disks.iter().reduce(|best, disk| {
        if disk.fraction() > best.fraction() + 0.005 {
            disk
        } else {
            best
        }
    })
}

/// The share of processor time spent working between two readings.
pub fn cpu_usage(before: CpuTimes, after: CpuTimes) -> Option<f32> {
    let total = after
        .total
        .checked_sub(before.total)
        .filter(|total| *total > 0)?;
    let busy = after.busy.checked_sub(before.busy)?;
    Some((busy as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

/// Bytes per second received and sent between two readings. A counter
/// that went back (an interface reset) gives nothing.
pub fn rates(before: Traffic, after: Traffic, seconds: f64) -> Option<(f64, f64)> {
    if seconds <= 0.0 {
        return None;
    }
    let received = after.received.checked_sub(before.received)?;
    let sent = after.sent.checked_sub(before.sent)?;
    Some((received as f64 / seconds, sent as f64 / seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rest is tested with the desktop's overview, which reads it.
    #[test]
    fn the_load_is_read_from_uptime_too() {
        let linux = " 10:14:38 up 1 day,  8:11,  0 users,  load average: 0.00, 0.01, 0.05";
        assert_eq!(parse_uptime_load(linux), Some([0.0, 0.01, 0.05]));
    }
}
