//! How the Miniserver is: diagnostics, the clock, the CAN bus and LAN
//! counters, the devices of `/data/status` with battery and signal, and the
//! log. Shared by the TUI and the web UI; it returns data.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use loxone_client::client::LoxClient;
use serde::Serialize;

use crate::util::clean;

/// `/jdev/sys/*` diagnostics. `None` = not available on this Miniserver (Gen 2
/// returns empty strings for several counters).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Diag {
    pub cpu: Option<f64>,
    pub sps: Option<f64>,
    pub heap_used_kb: Option<f64>,
    pub heap_total_kb: Option<f64>,
    pub tasks: Option<f64>,
    pub ctx_switches: Option<f64>,
    pub ints: Option<f64>,
    pub comints: Option<f64>,
    pub sd: Option<String>,
    /// `/jdev/sps/status`, e.g. `Running 100/sec`
    pub plc: Option<String>,
    /// Miniserver clock minus the true time, in seconds
    pub clock_drift: Option<f64>,
}

impl Diag {
    pub fn heap_pct(&self) -> Option<f64> {
        match (self.heap_used_kb, self.heap_total_kb) {
            (Some(u), Some(t)) if t > 0.0 => Some(u / t * 100.0),
            _ => None,
        }
    }
    /// SD card test reports an error.
    pub fn sd_error(&self) -> bool {
        self.sd.as_deref().is_some_and(|s| {
            let l = s.to_lowercase();
            l.contains("error") && !l.contains("no error")
        })
    }
    /// A number after `key` in the SD test, e.g. `Read:` in `Read: 7182kB/s`.
    pub fn sd_num(&self, key: &str) -> Option<f64> {
        let s = self.sd.as_deref()?;
        let rest = s[s.find(key)? + key.len()..].trim_start();
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    }
    /// PLC cycles per second from `Running 100/sec`.
    pub fn plc_rate(&self) -> Option<f64> {
        let s = self.plc.as_deref()?;
        let n = s.split_whitespace().find_map(|w| w.strip_suffix("/sec"))?;
        n.parse().ok()
    }
    /// PLC runs (anything but `Running …` is worth a look).
    pub fn plc_running(&self) -> Option<bool> {
        self.plc
            .as_deref()
            .map(|s| s.to_lowercase().starts_with("running"))
    }
}

/// Seconds of the day from `HH:MM:SS`.
pub fn parse_hms(v: &str) -> Option<f64> {
    let mut it = v.trim().split(':').map(|p| p.parse::<f64>().ok());
    Some(it.next()?? * 3600.0 + it.next()?? * 60.0 + it.next()??)
}

/// `+02:00:00` / `-05:30` → seconds east of UTC.
pub fn parse_tz_offset(v: &str) -> Option<f64> {
    let v = v.trim();
    let (sign, rest) = match v.strip_prefix('-') {
        Some(r) => (-1.0, r),
        None => (1.0, v.trim_start_matches('+')),
    };
    let mut it = rest.split(':').map(|p| p.parse::<f64>().ok());
    let h = it.next()??;
    let m = it.next().flatten().unwrap_or(0.0);
    Some(sign * (h * 3600.0 + m * 60.0))
}

/// Clock drift (s) of a Miniserver showing `ms_secs` (seconds of its local day)
/// at unix time `now`, `tz` seconds east of UTC; wraps around midnight.
pub fn clock_drift(ms_secs: f64, now: f64, tz: f64) -> f64 {
    let local = (now + tz).rem_euclid(86_400.0);
    (ms_secs - local + 43_200.0).rem_euclid(86_400.0) - 43_200.0
}

/// Cumulative CAN/LAN counters, in display order.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BusLan {
    pub counters: Vec<(String, Option<u64>)>,
}

/// Counters where any increase is a problem (errors, overruns, lost buffers).
pub fn is_error_counter(name: &str) -> bool {
    let l = name.to_lowercase();
    [
        "error",
        "overrun",
        "overflow",
        "underrun",
        "collision",
        "exhausted",
        "no buffer",
    ]
    .iter()
    .any(|k| l.contains(k))
}

/// A Tree/Air/network device from `/data/status`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Device {
    pub name: String,
    pub kind: String,
    pub place: Option<String>,
    pub online: bool,
    /// Battery %, `None` = no battery (the Miniserver reports 127 for n/a)
    pub battery: Option<u32>,
    /// Air signal quality 0–4
    pub signal: Option<u8>,
    pub last_seen: Option<String>,
    pub firmware: Option<String>,
}

impl Device {
    /// Problem severity: 3 offline, 2 battery < 20 %, 1 weak signal, 0 fine.
    pub fn problem(&self) -> u8 {
        if !self.online {
            3
        } else if self.battery.is_some_and(|b| b < 20) {
            2
        } else if self.signal.is_some_and(|q| q <= 1) {
            1
        } else {
            0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Important,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogLine {
    pub time: String,
    pub level: LogLevel,
    pub text: String,
}

impl LogLine {
    /// Parse `YYYY-MM-DD HH:MM:SS.mmm;message`.
    pub fn parse(line: &str) -> Option<LogLine> {
        let line = line.trim_start_matches('\u{feff}').trim_end();
        if line.is_empty() {
            return None;
        }
        let (time, text) = match line.split_once(';') {
            Some((t, m)) if t.len() >= 19 && t.as_bytes()[4] == b'-' => (t.to_string(), m),
            _ => (String::new(), line),
        };
        let lower = text.to_lowercase();
        let level = if lower.starts_with("error") || lower.contains(" error ") {
            LogLevel::Error
        } else if lower.starts_with("warning") {
            LogLevel::Warning
        } else if lower.starts_with("important") {
            LogLevel::Important
        } else {
            LogLevel::Info
        };
        Some(LogLine {
            time,
            level,
            text: clean(text),
        })
    }
}

/// Parse the tail of `def.log` (bytes: UTF-8 with BOM and occasional garbage).
pub fn parse_log(bytes: &[u8], keep: usize) -> Vec<LogLine> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(keep)..]
        .iter()
        .filter_map(|l| LogLine::parse(l))
        .collect()
}

// ── Parsers for live responses ──────────────────────────────────────────────

/// Parse `/data/status` into devices (Tree, Air, network, extensions).
pub fn parse_status_xml(xml: &str) -> Vec<Device> {
    use quick_xml::Reader;
    use quick_xml::events::Event;
    fn attr(e: &quick_xml::events::BytesStart, name: &str) -> Option<String> {
        crate::xml::attr_or_raw(e, name)
            .map(|v| clean(&v))
            .filter(|s| !s.is_empty())
    }
    let mut out = Vec::new();
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e)) => {
                let tag = crate::xml::tag(e);
                let kind = match tag.as_str() {
                    "Extension" | "GenericNetworkDevice" | "AirDevice" => {
                        attr(e, "Type").unwrap_or_else(|| tag.clone())
                    }
                    "TreeDevice" => attr(e, "Type").unwrap_or_else(|| "Tree device".into()),
                    "TreeBranch" => "Tree branch".into(),
                    _ => {
                        buf.clear();
                        continue;
                    }
                };
                if tag == "TreeBranch" {
                    buf.clear();
                    continue;
                }
                let online = attr(e, "Online").is_none_or(|o| o == "true");
                let battery = attr(e, "Battery")
                    .and_then(|b| b.parse::<u32>().ok())
                    .filter(|b| *b <= 100);
                let signal = attr(e, "QualityDev")
                    .or_else(|| attr(e, "QualityExt"))
                    .and_then(|q| q.parse::<u8>().ok());
                out.push(Device {
                    name: attr(e, "Name").unwrap_or_else(|| kind.clone()),
                    kind,
                    place: attr(e, "Place").or_else(|| attr(e, "Room")),
                    online,
                    battery,
                    signal,
                    last_seen: attr(e, "LastReceived"),
                    firmware: attr(e, "Version"),
                });
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

// ── Reading ─────────────────────────────────────────────────────────────────

pub fn read_diag(client: &LoxClient) -> Result<Diag> {
    // CPU + heap are required; the rest is best effort (Gen 2 leaves some empty)
    let d = client.diagnostics()?;
    let heap = client.heap()?;
    Ok(Diag {
        cpu: d.cpu,
        sps: d.sps,
        heap_used_kb: heap.map(|h| h.used_kb),
        heap_total_kb: heap.map(|h| h.total_kb),
        tasks: d.tasks,
        ctx_switches: d.context_switches,
        ints: d.interrupts,
        comints: d.comm_interrupts,
        sd: sd_test(client),
        plc: client
            .value("/jdev/sps/status")
            .ok()
            .filter(|s| !s.is_empty()),
        clock_drift: read_clock_drift(client),
    })
}

/// Miniserver clock vs this machine's (NTP-synced) clock. The time zone
/// offset is fetched once per Miniserver; the request's midpoint is "now".
pub fn read_clock_drift(client: &LoxClient) -> Option<f64> {
    static TZ: Mutex<Option<(String, f64)>> = Mutex::new(None);
    let host = client.connection().host.clone();
    let tz = {
        let mut tz = TZ.lock().unwrap_or_else(|e| e.into_inner());
        match tz.as_ref() {
            Some((h, off)) if *h == host => *off,
            _ => {
                let off = parse_tz_offset(&client.value("/jdev/cfg/timezoneoffset").ok()?)?;
                *tz = Some((host, off));
                off
            }
        }
    };
    let unix = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    };
    let t0 = unix();
    let ms = parse_hms(&client.value("/jdev/sys/time").ok()?)?;
    let t1 = unix();
    // the Miniserver reports whole seconds: compare against the middle of that second
    Some(clock_drift(ms + 0.5, (t0 + t1) / 2.0, tz))
}

/// `sdtest` exercises the SD card: run it at most every 10 minutes, not with
/// every 2 s diagnostics poll.
fn sd_test(client: &LoxClient) -> Option<String> {
    static LAST: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = last.as_ref()
        && t.elapsed() < Duration::from_secs(600)
    {
        return v.clone();
    }
    let v = client
        .sdtest()
        .ok()
        .map(|sd| sd.raw)
        .filter(|s| !s.is_empty());
    *last = Some((Instant::now(), v.clone()));
    v
}

/// The labels for `BusStats::counters` and `LanStats::counters`,
/// in their order.
const BUS_LABELS: [&str; 6] = [
    "CAN sent",
    "CAN received",
    "CAN receive errors",
    "CAN frame errors",
    "CAN overruns",
    "CAN parity errors",
];
const LAN_LABELS: [&str; 9] = [
    "LAN tx packets",
    "LAN tx errors",
    "LAN tx collisions",
    "LAN tx underruns",
    "LAN rx packets",
    "LAN rx overflows",
    "LAN rx EOF",
    "LAN exhausted",
    "LAN no buffer",
];

pub fn read_buslan(client: &LoxClient) -> Result<BusLan> {
    let bus = client.bus_stats().counters();
    let lan = client.lan_stats().counters();
    let counters: Vec<(String, Option<u64>)> = BUS_LABELS
        .iter()
        .zip(bus)
        .chain(LAN_LABELS.iter().zip(lan))
        .map(|(label, (_, v))| (label.to_string(), v))
        .collect();
    if counters.iter().all(|(_, v)| v.is_none()) {
        bail!("no bus/LAN counters available");
    }
    Ok(BusLan { counters })
}

// ── Grouping the log ────────────────────────────────────────────────────────

/// Lines of the log that say the same, apart from numbers and times.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogGroup {
    pub level: LogLevel,
    /// The newest line
    pub text: String,
    pub count: usize,
    pub first: String,
    pub last: String,
}

/// What lines of one group have in common: the text without its numbers.
fn shape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut digits = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

/// The lines grouped by what they say, the group with the newest line first.
/// `lines` are oldest first, as [`parse_log`] gives them.
pub fn group_log<'a>(lines: impl IntoIterator<Item = &'a LogLine>) -> Vec<LogGroup> {
    let mut groups: Vec<LogGroup> = Vec::new();
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for l in lines {
        let key = shape(&l.text);
        match at.get(&key) {
            Some(&i) => {
                let g = &mut groups[i];
                g.count += 1;
                g.text.clone_from(&l.text);
                g.last.clone_from(&l.time);
                g.level = g.level.max(l.level);
            }
            None => {
                at.insert(key, groups.len());
                groups.push(LogGroup {
                    level: l.level,
                    text: l.text.clone(),
                    count: 1,
                    first: l.time.clone(),
                    last: l.time.clone(),
                });
            }
        }
    }
    groups.sort_by(|a, b| b.last.cmp(&a.last));
    groups
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn device_types_and_names_resolve_entities() {
        let xml = r#"<Status><AirDevice Name="Window contact Bath" Place="Bath" Type="Door &amp; Window Contact Air" Battery="8"/></Status>"#;
        let d = &parse_status_xml(xml)[0];
        assert_eq!(d.kind, "Door & Window Contact Air");
        assert_eq!(d.name, "Window contact Bath");
        assert_eq!(d.battery, Some(8));
    }

    #[test]
    fn lines_that_differ_in_numbers_are_one_group() {
        let log = "2026-12-12 19:46:38.509;Authentication Error by User 'airwin' from IP (192.168.1.76), command 'dev/sys/getjwt'\n\
                   2026-12-12 19:50:00.000;Program started\n\
                   2026-12-12 20:39:32.069;Authentication Error by User 'airwin' from IP (192.168.1.77), command 'dev/sys/getjwt'\n\
                   2026-12-12 20:39:33.000;Login locked: user 'airwin' for 120 s\n\
                   2026-12-12 20:41:00.000;Login locked: user 'airwin' for 60 s\n";
        let lines = parse_log(log.as_bytes(), 100);
        let g = group_log(&lines);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].text, "Login locked: user 'airwin' for 60 s");
        assert_eq!(
            (g[0].count, g[0].first.as_str()),
            (2, "2026-12-12 20:39:33.000")
        );
        assert_eq!(g[1].count, 2);
        assert_eq!(g[1].level, LogLevel::Error);
        assert!(g[1].text.contains("192.168.1.77"));
        assert_eq!(g[2].text, "Program started");
    }
}
