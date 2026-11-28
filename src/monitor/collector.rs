//! What a watched server keeps for Farfile while Farfile is away, when the
//! user asks for it: a short script that cron runs once a minute. It writes
//! one line on the processor, memory, load and network of the server, and
//! its disks every quarter of an hour, in a folder of the account, for
//! eight days at most. Nothing stays running between two runs and nothing
//! is sent: on every new connection the watch reads the lines it has not
//! seen yet ([`probe`]) and adds them to the history ([`backfill`]), so
//! that the charts have no gap where Farfile was closed.
//!
//! The lines hold the counters as the kernel gives them, not shares: the
//! script stays simple, and what they mean is worked out here, with the
//! same arithmetic as the live readings.
//!
//! Each script here goes to `sh` on its standard input ([`SHELL`]), so that
//! no quoting depends on the login shell. Installing adds one line to the
//! account's crontab and leaves every other line as it was.
//!
//! When the phone gets the dashboard's alerts (see `crate::sync::phone`),
//! the script also checks the thresholds of the server on every run and
//! sends its own alerts to the phone ([`AlertConfig`]), so that they come
//! with the computer switched off. They are sealed with the `openssl`
//! command under two keys derived for the server's alerts alone
//! (`farfile_core::push::server_keys`), kept in a file only the account
//! reads, and posted to the ntfy topic with `curl` or `wget`. While a
//! computer watches the server, it writes the time in a file at each
//! reading ([`MARK`]) and tells the phone itself: the script then keeps
//! following the levels without sending, so that it neither repeats the
//! computer's alerts nor sends stale ones once the computer leaves.

use std::collections::BTreeMap;

use farfile_core::crypto::SyncKey;

use super::alerts::{Rules, Threshold};
use super::history::Point;
use crate::ssh_power::stats::{self, CpuTimes, Disk};

/// Changes when what the script writes, or how, changes: a server running
/// another version gets this one at its next connection.
pub const VERSION: u32 = 2;

/// What a server's collector needs to send its own alerts to the phone.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertConfig {
    /// The connection the server is, by id, and its name: in each alert.
    pub server_id: String,
    pub name: String,
    pub rules: Rules,
    /// Also tell when an alert ends.
    pub recoveries: bool,
    /// The topic's address on the ntfy server.
    pub url: String,
    /// The two keys of the server's alerts, in hexadecimal.
    pub encryption: String,
    pub authentication: String,
    /// The short id of the pairing's key: pairing anew changes it, and so
    /// the script's header, which installs the new keys.
    pub key_id: String,
}

impl AlertConfig {
    /// None when the ntfy server's address holds characters the
    /// configuration file could not keep safely.
    pub fn new(server_id: &str, name: &str, rules: &Rules, recoveries: bool, key: &SyncKey, server: &str) -> Option<Self> {
        let keys = farfile_core::push::server_keys(key);
        let url = farfile_core::push::topic_url(server, &keys.topic);
        let safe = (url.starts_with("https://") || url.starts_with("http://"))
            && url.bytes().all(|byte| byte.is_ascii_alphanumeric() || b":/._~%+@-".contains(&byte));
        safe.then(|| Self {
            server_id: server_id.to_owned(),
            name: name.to_owned(),
            rules: rules.clone(),
            recoveries,
            url,
            encryption: keys.encryption,
            authentication: keys.authentication,
            key_id: key.id_hex(),
        })
    }

    /// The thresholds as the script reads them: `metric:on:warning:critical:minutes`.
    fn rules_text(&self) -> String {
        let rule = |name: &str, threshold: &Threshold| {
            format!(
                "{name}:{}:{}:{}:{}",
                u8::from(threshold.enabled),
                threshold.warning,
                threshold.critical,
                threshold.minutes
            )
        };
        let rules = &self.rules;
        [
            rule("disk", &rules.disk),
            rule("memory", &rules.memory),
            rule("cpu", &rules.cpu),
            rule("swap", &rules.swap),
            rule("load", &rules.load),
        ]
        .join(" ")
    }
}

/// Run after the reading of a watch while the phone gets alerts: tells
/// the script that a computer watches, and sends the alerts itself. Writes
/// nothing where the server's alerts are not set up.
pub const MARK: &str = "sh -c 'exec 2>/dev/null; d=\"$HOME/.local/share/farfile\"; \
    if [ -f \"$d/alerts.conf\" ]; then date +%s >\"$d/watched\"; fi; exit 0'";

/// The command that runs the scripts below, read from its standard input
/// and followed by their arguments.
pub const SHELL: &str = "env LC_ALL=C sh -s --";

/// Lines asked for from before the last one known, in case the two clocks
/// disagree: what the history already has is left out afterwards.
const MARGIN: i64 = 3600;
/// Two lines further apart than this are not compared: what happened in
/// between is not known.
const LONGEST_STEP: i64 = 300;
/// Past this without a new line, the script is not running any more.
const STALE: i64 = 5 * 60;

/// What the user asked of the collector of a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Install,
    /// Cron first, with the package manager of the server, then the
    /// collector.
    InstallWithCron,
    Remove,
}

/// Whether the account can have a crontab, which runs the collector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cron {
    #[default]
    Usable,
    /// There is no `crontab` on the server; how Farfile could install it,
    /// when it can.
    Missing(Option<Setup>),
    /// `crontab` refuses this account: `cron.deny`, or a `crontab` that is
    /// not allowed to write for others (BusyBox without its setuid bit).
    Denied,
}

/// The package managers that can install cron.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manager {
    Apt,
    Dnf,
    Yum,
    Zypper,
    Pacman,
}

impl Manager {
    fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "apt-get" => Manager::Apt,
            "dnf" => Manager::Dnf,
            "yum" => Manager::Yum,
            "zypper" => Manager::Zypper,
            "pacman" => Manager::Pacman,
            _ => return None,
        })
    }

    /// What it runs, in short, to show before it does.
    pub fn command(self) -> &'static str {
        match self {
            Manager::Apt => "apt-get install cron",
            Manager::Dnf => "dnf install cronie",
            Manager::Yum => "yum install cronie",
            Manager::Zypper => "zypper install cronie",
            Manager::Pacman => "pacman -S cronie",
        }
    }
}

/// How cron could be installed: with this package manager, as root or
/// through `sudo` (which must not ask for a password: that is only known
/// when trying, since asking leaves a line in the server's logs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub manager: Manager,
    pub sudo: bool,
}

impl Setup {
    fn parse(line: &str) -> Option<Self> {
        let (manager, how) = line.split_once(' ')?;
        let sudo = match how {
            "root" => false,
            "sudo" => true,
            _ => return None,
        };
        Some(Setup {
            manager: Manager::parse(manager)?,
            sudo,
        })
    }

    /// `apt-get install cron`, or `sudo apt-get install cron`.
    pub fn command(self) -> String {
        format!("{}{}", if self.sudo { "sudo " } else { "" }, self.manager.command())
    }
}

/// What is known of the collector on a server.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Found {
    /// Not looked at yet: the server has not been reached.
    #[default]
    Unknown,
    /// Not there; `cron` tells whether it could be.
    Absent { cron: Cron },
    /// There. `scheduled`: its line is in the crontab. `last`: its latest
    /// line, `checked`: when the server was asked, in Unix seconds on this
    /// computer's clock.
    Installed {
        scheduled: bool,
        last: Option<i64>,
        checked: i64,
    },
}

impl Found {
    /// Installed, in the crontab, and writing.
    pub fn is_running(&self) -> bool {
        match self {
            Found::Installed {
                scheduled: true,
                last: Some(last),
                checked,
            } => checked - last <= STALE,
            _ => false,
        }
    }

    pub fn is_installed(&self) -> bool {
        matches!(self, Found::Installed { .. })
    }
}

/// The collector of a watched server, as the dashboard shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Collector {
    pub found: Found,
    /// What is being done to it.
    pub busy: Option<Job>,
    /// Why the last thing asked of it failed.
    pub error: Option<String>,
    /// Minutes of history it gave at the last connection.
    pub recovered: Option<u32>,
    /// The second line of the script on the server: its version.
    pub header: Option<String>,
    /// What the server has for sending its own alerts to the phone.
    pub alerts: Option<ServerAlerts>,
}

/// The script left on the server, before its header. `{INTERFACES}` and the
/// end are filled in by [`script`]. The awk program writes one `c` line:
/// time, busy and total processor ticks, memory total and available (KiB),
/// load over 5 minutes, cores, bytes received and sent; and `d` lines:
/// time, KiB used and available, mount point, named as Farfile named it
/// (`@ /srv` comes before what `df` says of it: BusyBox names a file
/// mounted on its own after another mount of the same disk). A file per
/// day of the week holds them, emptied when it comes round again.
const BODY: &str = r##"# Farfile: once a minute, one line on this machine's processor, memory,
# load and network, and its disks every quarter of an hour, kept eight
# days in this folder. Farfile reads them over SSH when it connects again,
# to fill its charts. Nothing listens, nothing runs in between, and nothing
# is sent unless the alerts to the phone below are on. To remove it: from
# Farfile, or delete the farfile/collect line of `crontab -e`, then this
# folder.
LC_ALL=C
export LC_ALL
case $0 in */*) d=${0%/*} ;; *) d=. ;; esac
a=$1
t=$(date +%s) || exit 1
p='
FILENAME == "/proc/stat" {
	if ($1 == "cpu") { busy = $2 + $3 + $4 + $7 + $8 + $9; total = busy + $5 + $6 }
	else if ($1 ~ /^cpu[0-9]/) cores++
	next
}
FILENAME == "/proc/meminfo" { m[$1] = $2; next }
FILENAME == "/proc/loadavg" { load = $2; next }
FILENAME == "/proc/net/dev" {
	i = index($0, ":")
	if (i == 0) next
	name = substr($0, 1, i - 1)
	sub(/^[ \t]+/, "", name)
	if (name ~ /[.@ |]/ || name ~ /^({INTERFACES})/) next
	split(substr($0, i + 1), x, " ")
	rx += x[1]; tx += x[9]; net = 1
	next
}
/^@ / { mount = substr($0, 3); next }
{
	n = split($0, w, " ")
	for (i = 5; i <= n; i++)
		if (w[i] ~ /^[0-9]+%$/ && w[i - 1] ~ /^[0-9]+$/ && w[i - 2] ~ /^[0-9]+$/ && w[i - 3] ~ /^[0-9]+$/) break
	if (i > n || mount == "" || seen[mount]++) next
	disks[++nd] = "d " t " " w[i - 2] " " w[i - 1] " " mount
}
function put(line) {
	if (fresh) print line > f
	else print line >> f
}
END {
	if (!total) exit 1
	avail = ("MemAvailable:" in m) ? m["MemAvailable:"] : m["MemFree:"] + m["Buffers:"] + m["Cached:"]
	day = int(t / 86400)
	f = d "/" day % 8
	old = ""
	getline old < f
	close(f)
	split(old, w, " ")
	fresh = int(w[2] / 86400) != day
	put(sprintf("c %.0f %.0f %.0f %.0f %.0f %s %d %s %s", t, busy, total, m["MemTotal:"], avail,
		load == "" ? "-" : load, cores, net ? sprintf("%.0f", rx) : "-", net ? sprintf("%.0f", tx) : "-"))
	for (i = 1; i <= nd; i++) put(disks[i])
}
'
set -- /proc/stat /proc/meminfo /proc/loadavg /proc/net/dev
"##;

/// The end of the script when the disks are known: `df` runs every quarter
/// of an hour only, on them only.
const WITH_DISKS: &str = r##"if [ $((t / 60 % 15)) -ne 0 ] && [ "$a" != disks ]; then
	exec awk -v d="$d" -v t="$t" "$p" "$@"
fi
# A disk that stops answering would hold df: never a second one while one
# is stuck, and then once an hour at most.
b=0
read -r b 2>/dev/null <"$d/df"
case $b in '' | *[!0-9]*) b=0 ;; esac
if [ $((b + 3600)) -gt "$t" ]; then
	exec awk -v d="$d" -v t="$t" "$p" "$@"
fi
{
	echo "$t" >"$d/df"
	for m in {MOUNTS}; do
		echo "@ $m"
		df -P -k "$m" 2>/dev/null
	done
	echo 0 >"$d/df"
} | awk -v d="$d" -v t="$t" "$p" "$@" -
"##;

const WITHOUT_DISKS: &str = "exec awk -v d=\"$d\" -v t=\"$t\" \"$p\" \"$@\"\n";

/// The alerts to the phone, after the line of the history (which then runs
/// in a subshell of its own). `{DISKS}` reads the disks every five
/// minutes, `{RULES}` are the thresholds, `{RECOVERIES}` 1 or 0, `{ID}`
/// and `{NAME}` JSON strings quoted for `sh`.
///
/// The awk program follows the levels as the dashboard's do
/// (`super::alerts::Tracker`): a level is reached once the figure stayed
/// above for the minutes of its threshold, and left at once, with the same
/// margin. Its state: `p` with the processor counters of the last run,
/// `a` with the active and rising levels of each figure, since when it
/// rises, and its name. It prints the alerts to send: level, value, limit
/// (`null` for an end) and the name, written for JSON.
const ALERTS: &str = r##"# Alerts to the phone: the thresholds below are checked on every run, and
# an alert that starts, gets worse or ends goes, sealed, to the ntfy topic
# of the paired devices. The keys are in alerts.conf, readable by this
# account only. While a computer watches this server (it writes the time
# in "watched" at each reading) the computer tells the phone: the levels
# are still followed here, so that nothing stale goes once it leaves.
[ -r "$d/alerts.conf" ] || exit 0
command -v openssl >/dev/null 2>&1 || exit 0
k= h= u=
. "$d/alerts.conf"
case $k$h in '' | *[!0-9a-f]*) exit 0 ;; esac
[ -n "$u" ] || exit 0
w=0
read -r w 2>/dev/null <"$d/watched"
case $w in '' | *[!0-9]*) w=0 ;; esac
q=1
[ $((t - w)) -lt 180 ] && q=0
x=
{DISKS}e='
function lv(x) { return x == "critical" ? 2 : x == "warning" ? 1 : 0 }
function nm(n) { return n == 2 ? "critical" : n == 1 ? "warning" : "-" }
function js(x) { gsub(/\\/, "\\\\", x); gsub(/"/, "\\\"", x); return x }
function num(x) { return sprintf("%.1f", x) }
function tell(level, value, limit, key) {
	if (q == 1) printf "%s %s %s %s\n", level, num(value), limit == "" ? "null" : num(limit), js(key)
}
function check(key, rule, value,    margin, c, want, cur) {
	done[key] = 1
	if (on[rule] != 1) return
	cur = (key in act) ? act[key] : 0
	margin = rule == "load" ? (wa[rule] * 0.1 > 0.05 ? wa[rule] * 0.1 : 0.05) : 5
	c = cr[rule] > wa[rule] ? cr[rule] : wa[rule]
	if (value >= c || (cur == 2 && value >= c - margin)) want = 2
	else if (value >= wa[rule] || (cur > 0 && value >= wa[rule] - margin)) want = 1
	else want = 0
	if (want > cur) {
		if (!((key in ris) && ris[key] > 0)) since[key] = t
		ris[key] = want
		if (t - since[key] >= mi[rule] * 60) {
			act[key] = want
			ris[key] = 0
			tell(nm(want), value, want == 2 ? c : wa[rule], key)
		}
	} else {
		ris[key] = 0
		if (want < cur) {
			act[key] = want
			if (want == 0 && o == 1) tell("ok", value, "", key)
		}
	}
}
function rule_of(key) { return key ~ /^disk:/ ? "disk" : key }
function keep(key) {
	if (key in kept) return
	kept[key] = 1
	if (on[rule_of(key)] != 1) return
	if (key ~ /^disk:/ && read_disks && !(key in done)) return
	if (act[key] + 0 == 0 && ris[key] + 0 == 0) return
	printf "a %s %s %d %s\n", nm(act[key] + 0), nm(ris[key] + 0), since[key] + 0, key > out
}
BEGIN {
	n = split(R, rr, " ")
	for (i = 1; i <= n; i++) {
		split(rr[i], g, ":")
		on[g[1]] = g[2] + 0; wa[g[1]] = g[3] + 0; cr[g[1]] = g[4] + 0; mi[g[1]] = g[5] + 0
	}
	while ((getline line < s) > 0) {
		split(line, g, " ")
		if (g[1] == "p") { pb = g[2]; pt = g[3]; pw = g[4]; continue }
		if (g[1] != "a") continue
		key = line
		sub(/^a [^ ]+ [^ ]+ [^ ]+ /, "", key)
		act[key] = lv(g[2]); ris[key] = lv(g[3]); since[key] = g[4] + 0
	}
	close(s)
}
FILENAME == "/proc/stat" {
	if ($1 == "cpu") { busy = $2 + $3 + $4 + $7 + $8 + $9; total = busy + $5 + $6 }
	else if ($1 ~ /^cpu[0-9]/) cores++
	next
}
FILENAME == "/proc/meminfo" { m[$1] = $2; next }
FILENAME == "/proc/loadavg" { load = $2; next }
/^@ / { mount = substr($0, 3); next }
{
	nw = split($0, w, " ")
	for (i = 5; i <= nw; i++)
		if (w[i] ~ /^[0-9]+%$/ && w[i - 1] ~ /^[0-9]+$/ && w[i - 2] ~ /^[0-9]+$/ && w[i - 3] ~ /^[0-9]+$/) break
	if (i > nw || mount == "" || seen[mount]++) next
	used = w[i - 2] + 0; free = w[i - 1] + 0
	read_disks = 1
	if (used + free > 0) disk["disk:" mount] = used * 100 / (used + free)
}
END {
	if (!total) exit 1
	if (m["MemTotal:"] > 0) {
		avail = ("MemAvailable:" in m) ? m["MemAvailable:"] : m["MemFree:"] + m["Buffers:"] + m["Cached:"]
		check("memory", "memory", (m["MemTotal:"] - avail) * 100 / m["MemTotal:"])
	}
	if (m["SwapTotal:"] > 0) check("swap", "swap", (m["SwapTotal:"] - m["SwapFree:"]) * 100 / m["SwapTotal:"])
	if (pt != "" && t - pw > 0 && t - pw <= 300 && total > pt && busy >= pb)
		check("cpu", "cpu", (busy - pb) * 100 / (total - pt))
	if (cores > 0 && load != "") check("load", "load", load / cores)
	for (key in disk) check(key, "disk", disk[key])
	out = s ".new"
	printf "p %.0f %.0f %d\n", busy, total, t > out
	for (key in act) keep(key)
	for (key in ris) keep(key)
	close(out)
}
'
r=$(printf '%s\n' "$x" | awk -v t="$t" -v s="$d/alerts.state" -v q="$q" -v o={RECOVERIES} \
	-v R="{RULES}" "$e" /proc/stat /proc/meminfo /proc/loadavg -) || exit 0
mv -f "$d/alerts.state.new" "$d/alerts.state" 2>/dev/null
send() {
	if command -v curl >/dev/null 2>&1; then
		curl -fsS -m 20 --data-binary "$1" "$u" >/dev/null 2>&1
	elif command -v wget >/dev/null 2>&1; then
		wget -q -T 20 -O /dev/null --post-data="$1" "$u" >/dev/null 2>&1
	else
		return 1
	fi
}
# openssl takes a raw key only on its command line: it shows there for the
# few milliseconds it runs.
seal() {
	i=$(openssl rand -hex 16) || return 1
	printf '%s' "$1" | openssl enc -aes-256-ctr -K "$k" -iv "$i" >"$d/alert.bin" 2>/dev/null || return 1
	m=$({ printf '%s' "$i"; cat "$d/alert.bin"; } | openssl dgst -sha256 -mac HMAC -macopt "hexkey:$h" 2>/dev/null | awk '{ print $NF }')
	[ -n "$m" ] || return 1
	printf 'ff2:%s:%s:%s\n' "$i" "$m" "$(openssl base64 -A <"$d/alert.bin")"
	rm -f "$d/alert.bin"
}
f="$d/outbox"
# What could not go before, unless older than an hour.
if [ -s "$f" ]; then
	: >"$f.new"
	while read -r b n; do
		[ $((b + 3600)) -gt "$t" ] || continue
		if send "$n"; then echo "$t" >"$d/alerts.sent"; else echo "$b $n" >>"$f.new"; fi
	done <"$f"
	mv -f "$f.new" "$f"
fi
[ -n "$r" ] || exit 0
printf '%s\n' "$r" | while read -r l v n m; do
	j=$(printf '{"id":"%s","at":%s000,"server_id":%s,"server":%s,"metric":"%s","level":"%s","value":%s,"limit":%s,"from":"server"}' \
		"$(openssl rand -hex 8)" "$t" {ID} {NAME} "$m" "$l" "$v" "$n")
	b=$(seal "$j") || continue
	if send "$b"; then echo "$t" >"$d/alerts.sent"; else echo "$t $b" >>"$f"; fi
done
# Twenty at most wait for the next run.
if [ -s "$f" ]; then tail -n 20 "$f" >"$f.new" && mv -f "$f.new" "$f"; fi
exit 0
"##;

/// The alerts read the disks every five minutes, with the same guard as
/// the history against a disk that stops answering.
const ALERT_DISKS: &str = r##"if [ $((t / 60 % 5)) -eq 0 ] || [ "$a" = disks ]; then
	b=0
	read -r b 2>/dev/null <"$d/df"
	case $b in '' | *[!0-9]*) b=0 ;; esac
	if [ $((b + 3600)) -le "$t" ]; then
		echo "$t" >"$d/df"
		x=$(for m in {MOUNTS}; do echo "@ $m"; df -P -k "$m" 2>/dev/null; done)
		echo 0 >"$d/df"
	fi
fi
"##;

/// The script for a server whose disks are mounted there, with its header;
/// with the alerts to the phone when `alerts` says how.
pub fn script(mounts: &[String], alerts: Option<&AlertConfig>) -> String {
    let mut body = BODY.replace("{INTERFACES}", &stats::VIRTUAL_INTERFACES.join("|"));
    let mounts: Vec<String> = mounts
        .iter()
        .filter(|mount| mount.starts_with('/') && !mount.chars().any(char::is_control))
        .map(|mount| quote(mount))
        .collect();
    let history = if mounts.is_empty() {
        WITHOUT_DISKS.to_owned()
    } else {
        WITH_DISKS.replace("{MOUNTS}", &mounts.join(" "))
    };
    let Some(alerts) = alerts else {
        body.push_str(&history);
        return format!("#!/bin/sh\n{}\n{body}", header_for(&body));
    };
    // The line of the history first, in a subshell: its `exec` ends that
    // one only.
    body.push_str(&format!("(\n{history})\n"));
    let disks = if mounts.is_empty() {
        String::new()
    } else {
        ALERT_DISKS.replace("{MOUNTS}", &mounts.join(" "))
    };
    let json = |text: &str| quote(&serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned()));
    body.push_str(
        &ALERTS
            .replace("{DISKS}", &disks)
            .replace("{RULES}", &alerts.rules_text())
            .replace("{RECOVERIES}", if alerts.recoveries { "1" } else { "0" })
            .replace("{ID}", &json(&alerts.server_id))
            .replace("{NAME}", &json(&alerts.name)),
    );
    // Where the alerts go and with which keys is in the configuration file,
    // not the script: the fingerprint covers it all the same, by the key's
    // short id.
    let fingerprint = format!("{body}\n{} {}", alerts.url, alerts.key_id);
    format!("#!/bin/sh\n{}\n{body}", header_for(&fingerprint))
}

/// `# farfile-collector 2 9f…`: the version, and a fingerprint of the
/// rest, which changes with the disks and the alerts.
fn header_for(body: &str) -> String {
    // FNV-1a: stable from one build to the next, unlike the std hasher.
    let hash = body
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("# farfile-collector {VERSION} {hash:016x}")
}

/// The header of a script made by [`script`].
pub fn header(script: &str) -> Option<&str> {
    script.lines().nth(1)
}

/// The mount points of these disks, in a stable order.
pub fn mounts(disks: &[Disk]) -> Vec<String> {
    let mut mounts: Vec<String> = disks.iter().map(|disk| disk.mount.clone()).collect();
    mounts.sort();
    mounts.dedup();
    mounts
}

/// Quoted for `sh`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Where it lives, and how the crontab lines that are not its own are kept.
/// The header lines of old crontabs are left out: `crontab` writes them
/// again.
const SETUP: &str = r##"case $HOME in /?*) ;; *) echo "@@error home"; exit 0 ;; esac
d="$HOME/.local/share/farfile"
others() {
	printf '%s\n' "$1" | grep -v -e farfile/collect -e '^# DO NOT EDIT THIS FILE' -e '^# ([^ ]* installed on' -e '^# (Cron version'
}
"##;

/// Puts the script in place, with its crontab line unless the argument is
/// `script` (an update), and the configuration of its alerts (`{CONF}`).
/// Says `@@ok`, `@@nocron`, `@@denied` (cron refuses the account) or
/// `@@error what`. A crontab that cannot be read is never written, and a
/// first install the crontab refuses leaves nothing behind.
const INSTALL: &str = r##"case $d in *[!A-Za-z0-9/._+@,=~:-]*) echo "@@error path"; exit 0 ;; esac
if [ "$1" != script ]; then
	command -v crontab >/dev/null 2>&1 || { echo @@nocron; exit 0; }
	if ! c=$(crontab -l 2>/dev/null </dev/null); then
		case $(crontab -l 2>&1 >/dev/null </dev/null) in
		*"no crontab"* | *"No such file"* | *"can't open"*) c= ;;
		*) echo @@denied; exit 0 ;;
		esac
	fi
fi
[ -f "$d/collect" ] || first=1
mkdir -p "$d" || { echo "@@error write"; exit 0; }
cat >"$d/collect.new" <<'FARFILE_COLLECTOR_END'
{SCRIPT}FARFILE_COLLECTOR_END
mv -f "$d/collect.new" "$d/collect" || { echo "@@error write"; exit 0; }
{CONF}if [ "$1" != script ]; then
	{
		[ -n "$c" ] && others "$c"
		echo "* * * * * sh $d/collect >/dev/null 2>&1"
	} >"$d/crontab.new"
	if ! crontab "$d/crontab.new" </dev/null; then
		if [ -n "$first" ]; then rm -rf "$d"; else rm -f "$d/crontab.new"; fi
		echo "@@error crontab"
		exit 0
	fi
	rm -f "$d/crontab.new"
fi
sh "$d/collect" disks </dev/null >/dev/null 2>&1
echo @@ok
"##;

/// Takes its line out of the crontab, then its folder. Says `@@ok` or
/// `@@error what`.
const REMOVE: &str = r##"if command -v crontab >/dev/null 2>&1 && c=$(crontab -l 2>/dev/null </dev/null); then
	case $c in
	*farfile/collect*)
		mkdir -p "$d" || { echo "@@error write"; exit 0; }
		others "$c" >"$d/crontab.new"
		if grep -q '[^[:space:]]' "$d/crontab.new"; then
			crontab "$d/crontab.new" </dev/null || { echo "@@error crontab"; exit 0; }
		else
			crontab -r </dev/null || { echo "@@error crontab"; exit 0; }
		fi
		;;
	esac
fi
rm -rf "$d"
echo @@ok
"##;

/// Tells whether the server has cron and the collector, the lines written
/// after `{SINCE}`, and the time of the server last, closest to when the
/// answer arrives. The crontab is read only where the collector is: cron
/// logs every reading of it, and a server that did not ask for the
/// collector gets no line in its logs from Farfile. Without cron, says
/// which package manager could install it, and whether as root or with
/// `sudo`.
const PROBE: &str = r##"echo @@cron
if ! command -v crontab >/dev/null 2>&1; then
	echo none
	for m in apt-get dnf yum zypper pacman; do
		command -v $m >/dev/null 2>&1 || continue
		if [ "$(id -u)" = 0 ]; then echo "$m root"; elif command -v sudo >/dev/null 2>&1; then echo "$m sudo"; fi
		break
	done
elif [ -f "$d/collect" ]; then
	crontab -l 2>/dev/null </dev/null | grep -c farfile/collect
else
	echo usable
fi
if [ -f "$d/collect" ]; then
	echo @@header
	sed -n 2p "$d/collect"
	echo @@alerts
	[ -r "$d/alerts.conf" ] && echo conf
	command -v openssl >/dev/null 2>&1 && echo openssl
	if command -v curl >/dev/null 2>&1; then echo curl; elif command -v wget >/dev/null 2>&1; then echo wget; fi
	[ -s "$d/outbox" ] && echo "unsent $(wc -l <"$d/outbox")"
	read -r x 2>/dev/null <"$d/alerts.sent" && echo "sent $x"
	echo @@lines
	cat "$d"/[0-7] 2>/dev/null | awk -v s={SINCE} '$2 > s'
fi
echo @@now
date +%s
"##;

/// Installs cron when the server has none, as root or with `sudo` when it
/// asks for no password, with the package manager of the system, and
/// starts it for good. Says `@@error root`, `sudo`, `manager` or `package`
/// (after `@@detail` lines: the end of what the package manager said)
/// when it cannot.
const CRON: &str = r##"if ! command -v crontab >/dev/null 2>&1; then
	if [ "$(id -u)" = 0 ]; then
		s=
	elif command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null </dev/null; then
		s="sudo -n"
	elif command -v sudo >/dev/null 2>&1; then
		echo "@@error sudo"; exit 0
	else
		echo "@@error root"; exit 0
	fi
	if command -v apt-get >/dev/null 2>&1; then
		a="$s env DEBIAN_FRONTEND=noninteractive apt-get -q -y -o DPkg::Lock::Timeout=120"
		o=$($a install cron 2>&1 </dev/null) || o=$($a update 2>&1 </dev/null && $a install cron 2>&1 </dev/null)
		u=cron
	elif command -v dnf >/dev/null 2>&1; then
		o=$($s dnf -q -y install cronie 2>&1 </dev/null); u=crond
	elif command -v yum >/dev/null 2>&1; then
		o=$($s yum -q -y install cronie 2>&1 </dev/null); u=crond
	elif command -v zypper >/dev/null 2>&1; then
		o=$($s zypper -q -n install cronie 2>&1 </dev/null); u=cron
	elif command -v pacman >/dev/null 2>&1; then
		o=$($s pacman -S --noconfirm --needed cronie 2>&1 </dev/null); u=cronie
	else
		echo "@@error manager"; exit 0
	fi
	if ! command -v crontab >/dev/null 2>&1; then
		printf '%s\n' "$o" | grep . | tail -n 2 | sed 's/^/@@detail /'
		echo "@@error package"
		exit 0
	fi
	# Running now and at every start; without systemd, as the system has it.
	$s systemctl enable --now $u >/dev/null 2>&1 </dev/null ||
		$s service $u start >/dev/null 2>&1 </dev/null ||
		$s $u >/dev/null 2>&1 </dev/null
fi
"##;

/// What to send to install `script`, and its argument: only the script
/// when `update`, leaving the crontab alone. `alerts`: the configuration of
/// the alerts to the phone, the one `script` was made with; none takes it
/// away.
pub fn install(script: &str, update: bool, alerts: Option<&AlertConfig>) -> (String, &'static str) {
    (format!("{SETUP}{}", fill(script, alerts)), if update { "script" } else { "all" })
}

/// The same, installing cron first when the server has none.
pub fn install_with_cron(script: &str, alerts: Option<&AlertConfig>) -> (String, &'static str) {
    (format!("{SETUP}{CRON}{}", fill(script, alerts)), "all")
}

fn fill(script: &str, alerts: Option<&AlertConfig>) -> String {
    let script = if script.ends_with('\n') { script.to_owned() } else { format!("{script}\n") };
    INSTALL.replace("{SCRIPT}", &script).replace("{CONF}", &conf(alerts))
}

/// Writes the configuration of the alerts, readable by the account only,
/// and notes that a computer watches (the one installing): the first run,
/// right after, leaves the alerts of the moment to it. Without alerts,
/// takes away what they left.
fn conf(alerts: Option<&AlertConfig>) -> String {
    let Some(alerts) = alerts else {
        return "rm -f \"$d/alerts.conf\" \"$d/alerts.state\" \"$d/alerts.state.new\" \"$d/outbox\" \"$d/outbox.new\" \
                \"$d/watched\" \"$d/alerts.sent\" \"$d/alert.bin\"\n"
            .to_owned();
    };
    format!(
        "(\n\tumask 077\n\tcat >\"$d/alerts.conf.new\" <<'FARFILE_ALERTS_END'\nk={}\nh={}\nu={}\nFARFILE_ALERTS_END\n) \
         && mv -f \"$d/alerts.conf.new\" \"$d/alerts.conf\" || {{ echo \"@@error write\"; exit 0; }}\n\
         date +%s >\"$d/watched\"\n",
        alerts.encryption,
        alerts.authentication,
        quote(&alerts.url)
    )
}

pub fn remove() -> String {
    format!("{SETUP}{REMOVE}")
}

/// What to send to read the lines written after `since` (Unix seconds on
/// this computer's clock), or all of them.
pub fn probe(since: Option<i64>) -> String {
    let since = since.map_or(0, |since| (since - MARGIN).max(0));
    format!("{SETUP}{}", PROBE.replace("{SINCE}", &since.to_string()))
}

/// How a job ended, from what [`install`] or [`remove`] printed.
pub fn reply(output: &str) -> Result<(), String> {
    let last = output.lines().rev().find(|line| line.starts_with("@@")).unwrap_or_default();
    match last.split_whitespace().collect::<Vec<_>>()[..] {
        ["@@ok"] => Ok(()),
        ["@@nocron"] => Err(tr!("cron n'est pas installé sur ce serveur").to_owned()),
        ["@@denied"] => Err(tr!("cron refuse ce compte").to_owned()),
        ["@@error", "crontab"] => Err(tr!("la crontab de ce compte ne peut pas être modifiée").to_owned()),
        ["@@error", "write"] => Err(tr!("impossible d'écrire dans le dossier personnel du compte").to_owned()),
        ["@@error", "home" | "path"] => {
            Err(tr!("le dossier personnel du compte a un nom que cron lirait mal").to_owned())
        }
        ["@@error", "root"] => Err(tr!("installer cron demande d'être root, ou sudo").to_owned()),
        ["@@error", "sudo"] => {
            Err(tr!("sudo demande un mot de passe : installez cron vous-même sur le serveur").to_owned())
        }
        ["@@error", "manager"] => {
            Err(tr!("gestionnaire de paquets inconnu : installez cron vous-même sur le serveur").to_owned())
        }
        ["@@error", "package"] => {
            let detail: Vec<&str> = output.lines().filter_map(|line| line.strip_prefix("@@detail ")).collect();
            Err(if detail.is_empty() {
                tr!("l'installation de cron a échoué").to_owned()
            } else {
                tr!("l'installation de cron a échoué : {detail}", detail = detail.join(" — "))
            })
        }
        _ => Err(tr!("le serveur n'a pas répondu comme prévu").to_owned()),
    }
}

/// What an install found out about cron, when it could not go ahead: no
/// more offer to install it where trying showed it cannot be.
pub fn cron_in(output: &str) -> Option<Cron> {
    output.lines().find_map(|line| match line.trim() {
        "@@nocron" | "@@error root" | "@@error sudo" | "@@error manager" => Some(Cron::Missing(None)),
        "@@denied" => Some(Cron::Denied),
        _ => None,
    })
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

fn parse_line(line: &str) -> Option<Line> {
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
            let [_, at, busy, total, memory, available, load, cores, received, sent] = words[..] else {
                return None;
            };
            let number = |word: &str| word.parse::<u64>().ok();
            let memory = number(memory).filter(|total| *total > 0).zip(number(available));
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

/// What a server has for sending its own alerts to the phone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerAlerts {
    /// Their configuration is in place.
    pub configured: bool,
    /// What seals them.
    pub openssl: bool,
    /// What posts them: `curl` or `wget`.
    pub sender: Option<String>,
    /// Alerts that could not go yet, waiting for the next run.
    pub unsent: u32,
    /// When one last went, on the server's clock.
    pub sent: Option<i64>,
}

/// What [`probe`] found on the server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    /// The server's clock.
    pub now: Option<i64>,
    pub cron: Cron,
    /// The collector's line is in the crontab.
    pub scheduled: bool,
    /// The second line of the script; none when there is no script.
    pub header: Option<String>,
    /// Where the collector is: what it has for alerts to the phone.
    pub alerts: Option<ServerAlerts>,
    pub lines: Vec<Line>,
}

pub fn parse_probe(output: &str) -> Probe {
    let mut probe = Probe::default();
    let mut section = "";
    for line in output.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(name) = line.strip_prefix("@@") {
            section = name;
            if section == "alerts" {
                probe.alerts.get_or_insert_with(ServerAlerts::default);
            }
            continue;
        }
        match section {
            "now" => probe.now = line.trim().parse().ok(),
            "cron" => {
                let line = line.trim();
                // Whether cron refuses the account shows when installing.
                if line == "none" {
                    probe.cron = Cron::Missing(None);
                } else if let Cron::Missing(setup) = &mut probe.cron {
                    *setup = Setup::parse(line);
                } else {
                    probe.cron = Cron::Usable;
                    probe.scheduled = line.parse::<u32>().is_ok_and(|count| count > 0);
                }
            }
            "header" if probe.header.is_none() => probe.header = Some(line.to_owned()),
            "alerts" => {
                let alerts = probe.alerts.get_or_insert_with(ServerAlerts::default);
                match line.trim().split_once(' ').unwrap_or((line.trim(), "")) {
                    ("conf", _) => alerts.configured = true,
                    ("openssl", _) => alerts.openssl = true,
                    (sender @ ("curl" | "wget"), _) => alerts.sender = Some(sender.to_owned()),
                    ("unsent", count) => alerts.unsent = count.trim().parse().unwrap_or(0),
                    ("sent", at) => alerts.sent = at.trim().parse().ok(),
                    _ => {}
                }
            }
            "lines" => probe.lines.extend(parse_line(line)),
            _ => {}
        }
    }
    probe
}

impl Probe {
    /// What it says of the collector; `offset` turns the server's clock
    /// into this computer's.
    pub fn found(&self, offset: i64, now: i64) -> Found {
        if self.now.is_none() {
            return Found::Unknown;
        }
        if self.header.is_none() {
            return Found::Absent { cron: self.cron };
        }
        let last = self
            .lines
            .iter()
            .filter_map(|line| match line {
                Line::Counters(counters) => Some(counters.at + offset),
                Line::Disk { .. } => None,
            })
            .max();
        Found::Installed {
            scheduled: self.scheduled,
            last,
            checked: now,
        }
    }
}

/// The readings to add to the history: those after `after` and not after
/// `until`, on this computer's clock (the server's plus `offset`), oldest
/// first, each with the disks read at the same time.
pub fn backfill(lines: &[Line], offset: i64, after: i64, until: i64) -> Vec<(Point, Vec<Disk>)> {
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
        if let Line::Disk { at, used, available, mount } = line {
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
        let before = previous.filter(|before| (1..=LONGEST_STEP).contains(&(current.at - before.at)));
        previous = Some(current);
        let at = current.at + offset;
        if at <= after || at > until {
            continue;
        }
        let cpu = before.and_then(|before| stats::cpu_usage(before.cpu, current.cpu));
        let seconds = before.map_or(0, |before| current.at - before.at) as f64;
        let rate = |from: u64, to: u64| to.checked_sub(from).map(|bytes| (bytes as f64 / seconds) as f32);
        let rates = before.and_then(|before| {
            let ((received_before, sent_before), (received, sent)) = before.traffic.zip(current.traffic)?;
            rate(received_before, received).zip(rate(sent_before, sent))
        });
        let point = Point {
            at,
            cpu,
            memory: current
                .memory
                .map(|(total, available)| (total - available.min(total)) as f32 / total as f32),
            disk: fullest,
            load: current.load.zip(current.cores).map(|(load, cores)| (load / f64::from(cores)) as f32),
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

    fn disk(mount: &str) -> Disk {
        Disk {
            mount: mount.to_owned(),
            ..Disk::default()
        }
    }

    #[test]
    fn the_script_names_its_disks_and_changes_with_them() {
        let one = script(&mounts(&[disk("/srv"), disk("/"), disk("/srv")]), None);
        assert!(one.starts_with("#!/bin/sh\n# farfile-collector 2 "));
        assert!(one.contains("for m in '/' '/srv'; do"));
        assert!(one.contains("/^(lo|veth|docker|"), "the interfaces of the live readings are left out");
        assert!(one.ends_with("\"$p\" \"$@\" -\n"));
        assert_eq!(header(&one), header(&script(&["/".to_owned(), "/srv".to_owned()], None)));
        let other = script(&["/".to_owned()], None);
        assert_ne!(header(&one), header(&other), "a disk less is another script");

        let odd = script(&["/media/l'été".to_owned(), "relative".to_owned(), "/a\nb".to_owned()], None);
        assert!(odd.contains(r"for m in '/media/l'\''été'; do"));
        assert!(!odd.contains("relative"));

        let none = script(&[], None);
        assert!(!none.contains("df -P"));
        assert!(none.ends_with("exec awk -v d=\"$d\" -v t=\"$t\" \"$p\" \"$@\"\n"));
        // Read by sh inside single quotes: the program must not hold one.
        let program = none.split("p='").nth(1).unwrap().split("\n'\n").next().unwrap();
        assert!(!program.contains('\''));
        assert!(!none.contains("alerts.conf"), "no alerts unless asked");
    }

    fn alerts(server: &str) -> AlertConfig {
        let key = SyncKey::from_bytes(&[3u8; 32]).unwrap();
        AlertConfig::new("p1", "L'été \"prod\"", &Rules::default(), true, &key, server).unwrap()
    }

    #[test]
    fn a_script_with_alerts_holds_the_thresholds_but_not_the_keys() {
        let config = alerts("https://ntfy.sh");
        let with = script(&["/".to_owned()], Some(&config));
        assert!(with.starts_with("#!/bin/sh\n# farfile-collector 2 "));
        // The history goes first, in a subshell, then the alerts.
        assert!(with.contains("(\nif [ $((t / 60 % 15))"));
        assert!(with.contains("-v R=\"disk:1:85:95:0 memory:1:85:95:5 cpu:1:85:95:10 swap:0:85:95:5 load:1:2:4:10\""));
        assert!(with.contains("-v o=1 "));
        assert!(with.contains(r#""$t" '"p1"' '"L'\''été \"prod\""'"#), "JSON strings quoted for sh");
        assert!(with.contains("x=$(for m in '/'; do"), "the disks every five minutes");
        assert!(!with.contains(&config.encryption) && !with.contains(&config.authentication));
        assert!(!with.contains(&config.url), "where they go is in the configuration file");
        // Both awk programs are read by sh inside single quotes.
        for start in ["p='", "e='"] {
            let program = with.split(start).nth(1).unwrap().split("\n'\n").next().unwrap();
            assert!(!program.contains('\''), "{start}");
        }

        // Anything that changes what the server does changes the header.
        let base = header(&with).unwrap().to_owned();
        assert_ne!(Some(base.as_str()), header(&script(&["/".to_owned()], None)));
        let mut stricter = config.clone();
        stricter.rules.disk.warning = 70.0;
        assert_ne!(Some(base.as_str()), header(&script(&["/".to_owned()], Some(&stricter))));
        let elsewhere = alerts("https://ntfy.example.org");
        assert_ne!(Some(base.as_str()), header(&script(&["/".to_owned()], Some(&elsewhere))));
        let mut repaired = config.clone();
        repaired.key_id = "0000000000000000".to_owned();
        assert_ne!(Some(base.as_str()), header(&script(&["/".to_owned()], Some(&repaired))));
        let mut quiet = config.clone();
        quiet.recoveries = false;
        assert!(script(&["/".to_owned()], Some(&quiet)).contains("-v o=0 "));
        assert_eq!(Some(base.as_str()), header(&script(&["/".to_owned()], Some(&config))));

        let no_disks = script(&[], Some(&config));
        assert!(!no_disks.contains("df -P"));
    }

    #[test]
    fn the_keys_go_to_a_file_of_their_own() {
        let config = alerts("http://10.0.2.2:8080/");
        assert_eq!(config.url, format!("http://10.0.2.2:8080/{}", farfile_core::push::topic(&SyncKey::from_bytes(&[3u8; 32]).unwrap())));
        let body = script(&["/".to_owned()], Some(&config));
        let (sent, _) = install(&body, true, Some(&config));
        assert!(sent.contains(&format!("k={}\nh={}\nu='{}'\nFARFILE_ALERTS_END\n", config.encryption, config.authentication, config.url)));
        assert!(sent.contains("umask 077"));
        assert!(sent.contains("date +%s >\"$d/watched\""), "the computer installing watches");
        assert!(sent.find("FARFILE_COLLECTOR_END\nmv -f").unwrap() < sent.find("alerts.conf.new").unwrap());
        let (without, _) = install(&script(&["/".to_owned()], None), true, None);
        assert!(without.contains("rm -f \"$d/alerts.conf\""));
        assert!(!without.contains("FARFILE_ALERTS_END"));
        // A server address that the file could not hold safely: no alerts.
        let key = SyncKey::from_bytes(&[3u8; 32]).unwrap();
        assert!(AlertConfig::new("p", "n", &Rules::default(), true, &key, "https://x.org/'$(reboot)").is_none());
        assert!(AlertConfig::new("p", "n", &Rules::default(), true, &key, "").is_some(), "ntfy.sh by default");
    }

    #[test]
    fn what_is_sent_holds_the_script_whole() {
        let body = script(&["/".to_owned()], None);
        let (sent, argument) = install(&body, false, None);
        assert_eq!(argument, "all");
        assert!(sent.contains(&format!("<<'FARFILE_COLLECTOR_END'\n{body}FARFILE_COLLECTOR_END\n")));
        assert!(!body.contains("FARFILE_COLLECTOR_END"));
        assert_eq!(install(&body, true, None).1, "script");
        let (with_cron, argument) = install_with_cron(&body, None);
        assert_eq!(argument, "all");
        assert!(with_cron.contains("apt-get install cron") || with_cron.contains("$a install cron"));
        assert!(with_cron.find("sudo -n true").unwrap() < with_cron.find("FARFILE_COLLECTOR_END").unwrap(), "cron first");
        assert!(probe(Some(10_000)).contains("awk -v s=6400 '$2 > s'"));
        assert!(probe(Some(5)).contains("-v s=0 "));
        assert!(probe(None).contains("-v s=0 "));
        assert!(remove().contains("rm -rf \"$d\""));
    }

    #[test]
    fn replies_say_what_went_wrong() {
        assert_eq!(reply("noise\n@@ok\n"), Ok(()));
        assert!(reply("@@nocron\n").unwrap_err().contains("cron"));
        assert!(reply("@@error crontab\n").unwrap_err().contains("crontab"));
        assert!(reply("@@denied\n").unwrap_err().contains("refuse"));
        assert_eq!(cron_in("@@denied\n"), Some(Cron::Denied));
        assert_eq!(cron_in("@@nocron\n"), Some(Cron::Missing(None)));
        assert_eq!(cron_in("@@error sudo\n"), Some(Cron::Missing(None)), "no more offer");
        assert_eq!(cron_in("@@error package\n"), None, "worth another try");
        let failed = reply("@@detail E: Unable to locate package cron\n@@error package\n").unwrap_err();
        assert_eq!(failed, "l'installation de cron a échoué : E: Unable to locate package cron");
        assert!(reply("@@error sudo\n").unwrap_err().contains("mot de passe"));
        assert_eq!(cron_in("@@ok\n"), None);
        assert!(reply("").is_err());
        assert!(reply("sh: 1: syntax error").is_err());
    }

    const SAMPLE: &str = "@@now\n1795458200\n@@cron\n1\n@@header\n# farfile-collector 1 00ff\n@@alerts\nconf\nopenssl\nwget\nunsent 3\nsent 1795458100\n@@lines\n\
        c 1795458060 1000 10000 8000000 6000000 1.50 4 5000 1000\n\
        d 1795458060 600 400 /\n\
        d 1795458060 10 990 /srv data\n\
        c 1795458120 1300 10600 8000000 2000000 2.00 4 11000 1600\n\
        c 1795458180 1400 11600 0 0 - 0 - -\n\
        c broken\n";

    #[test]
    fn a_probe_reads_the_clock_the_crontab_and_the_lines() {
        let probe = parse_probe(SAMPLE);
        assert_eq!(probe.now, Some(1_795_458_200));
        assert!(probe.cron == Cron::Usable && probe.scheduled);
        assert_eq!(probe.header.as_deref(), Some("# farfile-collector 1 00ff"));
        assert_eq!(
            probe.alerts,
            Some(ServerAlerts {
                configured: true,
                openssl: true,
                sender: Some("wget".to_owned()),
                unsent: 3,
                sent: Some(1_795_458_100),
            })
        );
        let bare = parse_probe("@@header\n# farfile-collector 2 00\n@@alerts\n@@lines\n@@now\n5\n");
        assert_eq!(bare.alerts, Some(ServerAlerts::default()), "a server without any of it");
        assert_eq!(parse_probe("@@cron\nusable\n@@now\n5\n").alerts, None, "no collector, no section");
        assert_eq!(probe.lines.len(), 5, "the broken line is left out");
        assert_eq!(
            probe.lines[2],
            Line::Disk {
                at: 1_795_458_060,
                used: 10,
                available: 990,
                mount: "/srv data".to_owned()
            }
        );
        let Line::Counters(last) = &probe.lines[4] else { panic!() };
        assert_eq!((last.memory, last.load, last.cores, last.traffic), (None, None, None, None));

        let found = probe.found(100, 1_795_458_300);
        assert_eq!(
            found,
            Found::Installed {
                scheduled: true,
                last: Some(1_795_458_280),
                checked: 1_795_458_300
            }
        );
        assert!(found.is_running());
        let late = Found::Installed {
            scheduled: true,
            last: Some(1_000),
            checked: 1_000 + STALE + 1,
        };
        assert!(!late.is_running(), "cron stopped running it");

        let absent = parse_probe("@@cron\nnone\n@@now\n5\n");
        assert_eq!(absent.found(0, 5), Found::Absent { cron: Cron::Missing(None) });
        let installable = parse_probe("@@cron\nnone\napt-get root\n@@now\n5\n");
        let setup = Setup {
            manager: Manager::Apt,
            sudo: false,
        };
        assert_eq!(installable.found(0, 5), Found::Absent { cron: Cron::Missing(Some(setup)) });
        assert_eq!(setup.command(), "apt-get install cron");
        let through_sudo = parse_probe("@@cron\nnone\ndnf sudo\n@@now\n5\n");
        let Found::Absent { cron: Cron::Missing(Some(setup)) } = through_sudo.found(0, 5) else { panic!() };
        assert_eq!(setup.command(), "sudo dnf install cronie");
        let usable = parse_probe("@@cron\nusable\n@@now\n5\n");
        assert_eq!(usable.found(0, 5), Found::Absent { cron: Cron::Usable });
        assert!(!usable.scheduled);
        assert_eq!(parse_probe("sh: not found").found(0, 5), Found::Unknown);
    }

    /// Writes what is sent to the servers into `S3V_COLLECTOR_OUT`, to try
    /// them by hand on other systems: `sh -s -- all < install`.
    #[test]
    #[ignore]
    fn write_the_scripts_out() {
        let folder = std::path::PathBuf::from(std::env::var("S3V_COLLECTOR_OUT").unwrap());
        std::fs::create_dir_all(&folder).unwrap();
        let script = script(&["/".to_owned()], None);
        std::fs::write(folder.join("collect"), &script).unwrap();
        std::fs::write(folder.join("install"), install(&script, false, None).0).unwrap();
        std::fs::write(folder.join("remove"), remove()).unwrap();
        std::fs::write(folder.join("probe"), probe(None)).unwrap();
    }

    #[test]
    fn lines_become_readings_on_this_clock() {
        let probe = parse_probe(SAMPLE);
        let offset = -60;
        let points = backfill(&probe.lines, offset, 0, i64::MAX);
        assert_eq!(points.len(), 3);

        let (first, disks) = &points[0];
        assert_eq!(first.at, 1_795_458_000);
        assert_eq!((first.cpu, first.rx), (None, None), "nothing to compare with");
        assert_eq!(first.memory, Some(0.25));
        assert_eq!(first.load, Some(0.375));
        assert_eq!(first.disk, Some(0.6), "the fullest disk");
        assert_eq!(disks.len(), 2);
        assert_eq!((disks[0].used, disks[0].available, disks[0].fraction()), (600 * 1024, 400 * 1024, 0.6));

        let (second, disks) = &points[1];
        assert_eq!(second.cpu, Some(0.5), "300 ticks busy out of 600");
        assert_eq!(second.rx, Some(100.0), "6000 bytes in a minute");
        assert_eq!(second.tx, Some(10.0));
        assert_eq!(second.memory, Some(0.75));
        assert_eq!(second.disk, Some(0.6), "the disks of the last quarter of an hour");
        assert!(disks.is_empty(), "read with the first line only");

        let (third, _) = &points[2];
        assert_eq!((third.cpu, third.memory, third.load, third.rx), (Some(0.1), None, None, None));

        // What the history has already, and what would be in the future, stays out.
        let later = backfill(&probe.lines, offset, 1_795_458_000, 1_795_458_060);
        assert_eq!(later.len(), 1);
        assert_eq!(later[0].0.cpu, Some(0.5), "the line before still counts");
    }

    #[test]
    fn a_reboot_or_a_long_gap_compares_nothing() {
        let line = |at: i64, busy: u64, total: u64, received: u64| {
            Line::Counters(Counters {
                at,
                cpu: CpuTimes { busy, total },
                traffic: Some((received, received)),
                ..Counters::default()
            })
        };
        let lines = [
            line(0, 500, 1000, 9000),
            line(60, 10, 100, 100),
            line(120, 20, 200, 700),
            line(120 + LONGEST_STEP + 1, 500, 5000, 900),
        ];
        let points = backfill(&lines, 0, -1, i64::MAX);
        assert_eq!(points[1].0.cpu, None, "counters went back: a reboot");
        assert_eq!(points[1].0.rx, None);
        assert_eq!(points[2].0.cpu, Some(0.1));
        assert_eq!(points[2].0.rx, Some(10.0));
        assert_eq!((points[3].0.cpu, points[3].0.rx), (None, None), "too long ago to compare");
    }
}
