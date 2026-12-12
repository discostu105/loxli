//! Polled data shapes (diagnostics, devices, log, sites) and their parsers.
//!
//! Live pollers and the demo backend both produce these, so screens don't care
//! where the data came from.

pub use crate::health::{
    BusLan, Device, Diag, LogLevel, LogLine, is_error_counter, parse_log, parse_status_xml,
};

/// One diagnostics sample for the System graphs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DiagSample {
    pub t: f64,
    pub cpu: f64,
    pub plc: Option<f64>,
    pub heap: Option<f64>,
    pub tasks: Option<f64>,
}

/// LAN / CAN packet rates (per second) between two counter polls.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NetSample {
    pub t: f64,
    pub lan_rx: Option<f64>,
    pub lan_tx: Option<f64>,
    pub can_rx: Option<f64>,
    pub can_tx: Option<f64>,
    /// New LAN / CAN errors since the previous poll
    pub lan_err: u64,
    pub can_err: u64,
    /// Received packets dropped for lack of buffers (routine under load)
    pub lan_drop: u64,
}

impl NetSample {
    pub fn between(prev: &BusLan, cur: &BusLan, dt: f64, t: f64) -> NetSample {
        let get =
            |b: &BusLan, name: &str| b.counters.iter().find(|c| c.0 == name).and_then(|c| c.1);
        let rate = |name: &str| match (get(prev, name), get(cur, name)) {
            (Some(a), Some(b)) if dt > 0.0 && b >= a => Some((b - a) as f64 / dt),
            _ => None,
        };
        let drop = |name: &str| name.ends_with("no buffer") || name.ends_with("exhausted");
        let delta = |f: &dyn Fn(&str) -> bool| {
            cur.counters
                .iter()
                .zip(prev.counters.iter())
                .filter(|(c, _)| f(&c.0))
                .map(|(c, p)| c.1.unwrap_or(0).saturating_sub(p.1.unwrap_or(0)))
                .sum()
        };
        let errs = |bus: &str| delta(&|n| n.starts_with(bus) && is_error_counter(n) && !drop(n));
        NetSample {
            t,
            lan_rx: rate("LAN rx packets"),
            lan_tx: rate("LAN tx packets"),
            can_rx: rate("CAN received"),
            can_tx: rate("CAN sent"),
            lan_err: errs("LAN"),
            can_err: errs("CAN"),
            lan_drop: delta(&|n| n.starts_with("LAN") && drop(n)),
        }
    }
}

/// Static-ish Miniserver information (polled once per connection).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MsInfo {
    pub firmware: String,
    pub serial: String,
    pub ms_type: String,
    pub ip: String,
    pub mask: String,
    pub gateway: String,
    pub dns: Vec<String>,
    pub mac: String,
    pub dhcp: Option<bool>,
    pub ntp: Option<bool>,
    pub structure_version: String,
    pub sps_state: Option<i64>,
    /// Miniserver clock "YYYY-MM-DD HH:MM:SS"
    pub ms_time: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SiteStatus {
    pub name: String,
    pub host: String,
    pub online: bool,
    pub firmware: Option<String>,
    pub cpu: Option<f64>,
    pub heap_pct: Option<f64>,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

/// A time series: (unix seconds, value).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Series {
    pub points: Vec<(i64, f64)>,
}

impl Series {
    pub fn values(&self) -> Vec<f64> {
        self.points.iter().map(|p| p.1).collect()
    }
    /// Keep points newer than `since`.
    pub fn since(&self, since: i64) -> Series {
        Series {
            points: self
                .points
                .iter()
                .copied()
                .filter(|p| p.0 >= since)
                .collect(),
        }
    }
}

/// Parse a statistics file (`/dev/fsget//stats/<uuid>.<YYYYMM>`) into
/// (unix time, first output value) points.
pub fn parse_stats(data: &[u8], num_outputs: usize, lox_epoch_unix: i64) -> Series {
    let entry = 8 + num_outputs.max(1) * 8;
    let mut points = Vec::new();
    // No header, or not a statistics file: no points
    let Some(off) = loxone_client::stats::stats_data_offset(data, entry) else {
        return Series { points };
    };
    let mut i = off;
    while i + entry <= data.len() {
        let ts = u32::from_le_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]]);
        let v = f64::from_le_bytes(data[i + 8..i + 16].try_into().unwrap_or([0; 8]));
        if v.is_finite() {
            points.push((lox_epoch_unix + ts as i64, v));
        }
        i += entry;
    }
    Series { points }
}

/// Average a series into today's 96 quarter-hours (local time); NaN = no data.
pub fn quarter_hours(points: &[(i64, f64)], tz: i64, now_unix: i64) -> Vec<f64> {
    let day_start = (now_unix + tz).div_euclid(86_400) * 86_400 - tz;
    let mut sum = [0.0f64; 96];
    let mut n = [0u32; 96];
    for (t, v) in points {
        if *t < day_start || *t >= day_start + 86_400 || !v.is_finite() {
            continue;
        }
        let q = ((t - day_start) / 900) as usize;
        sum[q] += v;
        n[q] += 1;
    }
    (0..96)
        .map(|i| {
            if n[i] > 0 {
                sum[i] / n[i] as f64
            } else {
                f64::NAN
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::{clock_drift, parse_hms, parse_tz_offset};

    #[test]
    fn diag_extras() {
        let d = Diag {
            sd: Some("SD Performance: Read: 7182kB/s, Write: 6061kB/s, No error (0 0), Usage: 0.00%, Used: 3%, UsedForSlcArea: 1%, UncorrectableEcc: 0, PowerOnCycles: 67".into()),
            plc: Some("Running 100/sec".into()),
            ..Default::default()
        };
        assert_eq!(d.sd_num("Read:"), Some(7182.0));
        assert_eq!(d.sd_num("Used:"), Some(3.0));
        assert_eq!(d.sd_num("PowerOnCycles:"), Some(67.0));
        assert_eq!(d.plc_rate(), Some(100.0));
        assert_eq!(d.plc_running(), Some(true));
        assert_eq!(parse_tz_offset("+02:00:00"), Some(7200.0));
        assert_eq!(parse_tz_offset("-05:30"), Some(-19800.0));
        assert_eq!(parse_hms("19:51:13"), Some(71473.0));
        // 12:00:05 UTC+2 shown when it is 10:00:00 UTC → 5 s fast
        assert_eq!(clock_drift(43205.0, 36000.0, 7200.0), 5.0);
        // across midnight: MS 23:59:58, true 00:00:01 → 3 s slow
        assert_eq!(clock_drift(86398.0, 1.0, 0.0), -3.0);
    }

    #[test]
    fn status_battery_127_is_na() {
        let xml = r#"<Status><AirDevice Name="Contact" Type="Door &amp; Window Contact Air" Place="Bath" Online="true" Battery="8" QualityDev="3"/>
<AirDevice Name="Plug" Type="Smart Socket Air" Online="true" Battery="127" QualityExt="2"/>
<TreeBranch Name="Left"><TreeDevice Name="Touch" Online="false" LastReceived="2026-09-27 09:12"/></TreeBranch></Status>"#;
        let d = parse_status_xml(xml);
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].battery, Some(8));
        assert_eq!(d[0].problem(), 2);
        assert_eq!(d[1].battery, None);
        assert!(!d[2].online);
        assert_eq!(d[2].problem(), 3);
    }

    #[test]
    fn log_lines_lossy_and_levels() {
        let mut bytes = b"\xef\xbb\xbf2026-09-27 06:00:02.114;Important 1045 Mode\n".to_vec();
        bytes.extend_from_slice(b"2026-09-27 06:00:03.000;Warning 503 bad \xff byte\n");
        bytes.extend_from_slice(b"2026-09-27 06:00:04.000;Error 29 NTP\x1b[31m\n");
        let l = parse_log(&bytes, 100);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].level, LogLevel::Important);
        assert_eq!(l[0].time, "2026-09-27 06:00:02.114");
        assert_eq!(l[1].level, LogLevel::Warning);
        assert_eq!(l[2].level, LogLevel::Error);
        assert!(!l[2].text.contains('\x1b'));
    }
}
