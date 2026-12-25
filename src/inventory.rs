//! What the Miniserver has, read the way every front-end needs it: which
//! controls are sensors or energy meters, and a light controller's moods.
//!
//! Shared by the CLI commands, the MCP server and the TUI, so none of them
//! imports another's modules. Command output belongs in `commands/`; this
//! module returns data.

use anyhow::{Context, Result, bail};

use loxone_client::client::{Control, LoxClient};
use loxone_client::stats::{
    StatsEntry, find_stats_files, parse_stats_entries, stats_data_offset, stats_file_path,
    stats_period,
};
use loxone_client::stream::{self, StateEvent};
use serde_json::Value;

/// Does a control belong to a sensor kind (`temperature`, `door-window`,
/// `motion`, `smoke`; anything else means all sensor types)?
/// Shared by `loxli sensors` and the MCP `list_sensors` tool.
pub fn is_sensor_type(kind: &str, c: &Control) -> bool {
    let typ = c.typ.as_str();
    match kind {
        // InfoOnlyAnalog also carries CO2 (ppm), humidity (%), …: go by the unit
        "temperature" | "temp" => {
            typ == "InfoOnlyAnalog" && c.format.as_deref().is_none_or(|f| f.contains('°'))
        }
        "door-window" | "doorwindow" => typ == "InfoOnlyDigital",
        "motion" => matches!(typ, "PresenceDetector" | "MotionSensor"),
        "smoke" => typ == "SmokeAlarm",
        _ => matches!(
            typ,
            "InfoOnlyAnalog"
                | "InfoOnlyDigital"
                | "PresenceDetector"
                | "MotionSensor"
                | "SmokeAlarm"
                | "Meter"
        ),
    }
}

/// A control with its `/all` answer (empty when the read failed).
pub struct LiveControl {
    pub control: Control,
    pub all_xml: String,
}

/// The controls (in a room) that `keep` selects, each with its `/all` answer:
/// the live read behind `loxli sensors`.
pub fn read_live(
    lox: &mut LoxClient,
    room: Option<&str>,
    keep: impl Fn(&Control) -> bool,
) -> Result<Vec<LiveControl>> {
    let controls = lox.list_controls(None, room)?;
    Ok(controls
        .into_iter()
        .filter(|c| keep(c))
        .map(|control| {
            let all_xml = lox.get_all(&control.uuid).unwrap_or_default();
            LiveControl { control, all_xml }
        })
        .collect())
}

/// Energy meters and managers (`loxli energy`, MCP `list_sensors kind=energy`).
pub fn is_energy_type(typ: &str) -> bool {
    matches!(
        typ,
        "Meter" | "EnergyManager" | "EnergyMonitor" | "EnergyFlowMonitor"
    ) || typ.contains("Energy")
        || crate::energy::is_flow_monitor(typ)
}

/// Resolve a lighting controller and the UUID of its `moodList` text state.
///
/// Shared by `loxli light moods` and the MCP `list_light_moods` tool.
pub fn resolve_mood_list(
    lox: &mut LoxClient,
    name_or_uuid: &str,
    room: Option<&str>,
) -> Result<(loxone_client::client::Control, String)> {
    let uuid = lox.resolve_with_room(name_or_uuid, room)?;
    let ctrl = lox.find_control(&uuid)?;
    if !matches!(ctrl.typ.as_str(), "LightControllerV2" | "LightController") {
        bail!(
            "'{}' is type '{}', not a LightController",
            ctrl.name,
            ctrl.typ
        );
    }
    let mood_list_uuid = lox
        .get_structure()?
        .get("controls")
        .and_then(|c| c.as_object())
        .and_then(|m| m.get(&uuid))
        .and_then(|c| c.get("states"))
        .and_then(|s| s.as_object())
        .and_then(|s| s.get("moodList"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            anyhow::anyhow!(
                "'{}' has no moodList state — is it a LightControllerV2?",
                ctrl.name
            )
        })?
        .to_string();
    Ok((ctrl, mood_list_uuid))
}

/// Wait for the `moodList` text state in the WebSocket state dump.
pub async fn fetch_mood_list_json(
    conn: &loxone_client::connection::Connection,
    mood_list_uuid: &str,
) -> Result<String> {
    tokio::time::timeout(
        stream::CONNECT_TIMEOUT,
        fetch_mood_list_via_ws(conn, mood_list_uuid),
    )
    .await
    .map_err(|_| anyhow::anyhow!("Timeout waiting for moodList state"))?
}

/// Connect to the Miniserver WebSocket, subscribe to binary states,
/// and return the text content of the moodList state UUID on first receipt.
async fn fetch_mood_list_via_ws(
    conn: &loxone_client::connection::Connection,
    mood_list_uuid: &str,
) -> Result<String> {
    let target = mood_list_uuid.to_string();
    stream::stream_events_until(conn, |event| {
        if let StateEvent::TextState { uuid, text, .. } = event
            && *uuid == target
        {
            Some(text.clone())
        } else {
            None
        }
    })
    .await
    .context("moodList state not received in initial state dump")
}

/// One state's current value from the WebSocket state dump: text
/// states as text, value states as a number.
pub fn read_state(conn: &loxone_client::connection::Connection, uuid: &str) -> Result<String> {
    let target = uuid.to_string();
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let found = tokio::time::timeout(
            stream::CONNECT_TIMEOUT,
            stream::stream_events_until(conn, |ev| match ev {
                StateEvent::ValueState { uuid, value } if *uuid == target => {
                    Some(value.to_string())
                }
                StateEvent::TextState { uuid, text, .. } if *uuid == target => Some(text.clone()),
                _ => None,
            }),
        )
        .await
        .map_err(|_| anyhow::anyhow!("Timeout waiting for state {}", target))??;
        Ok(found)
    })
}

/// The autopilot `changed` state: unix seconds, and the local time unless 0
/// (never changed).
pub fn parse_changed(raw: &str) -> Result<(i64, Option<chrono::DateTime<chrono::Local>>)> {
    let secs = raw
        .trim()
        .parse::<f64>()
        .with_context(|| format!("autopilot `changed` is not a number: {raw:?}"))?
        as i64;
    let at = (secs > 0)
        .then(|| chrono::DateTime::from_timestamp(secs, 0))
        .flatten()
        .map(|t| t.with_timezone(&chrono::Local));
    Ok((secs, at))
}

/// When the Automatic Designer's rules last changed on the Miniserver (unix
/// seconds); `None` when the Miniserver has no Automatic Designer.
pub fn rules_changed(lox: &mut LoxClient) -> Result<Option<i64>> {
    lox.get_structure()?;
    let Ok(ap) = lox.autopilot() else {
        return Ok(None);
    };
    let raw = read_state(lox.connection(), &ap.state_changed)?;
    Ok(Some(parse_changed(&raw)?.0))
}

#[cfg(test)]
mod period_tests {
    #[test]
    fn a_period_that_is_not_a_date_is_refused() {
        let lox = loxone_client::client::LoxClient::new(loxone_client::Connection::new(
            "http://127.0.0.1:9",
            "u",
            "p",
        ))
        .unwrap();
        for (day, month) in [
            (Some("2026-12-12/../../x"), None),
            (None, Some("2026-12/../x")),
            (None, Some("2026-1")),
            (Some("12.12.2026"), None),
        ] {
            let Err(e) = super::read_statistics(&lox, "u", None, day, month) else {
                panic!("{day:?} {month:?} was read");
            };
            assert!(format!("{e}").contains("is not a"), "{e}");
        }
    }
}

// ── Statistics ─────────────────────────────────────────────────────────────

/// Names of a control's statistic outputs. Real structure files use an array of
/// `{id, name, …}`; older ones an object keyed by index. Both are accepted.
pub fn statistic_output_names(outputs: &serde_json::Value) -> Vec<String> {
    let name = |v: &serde_json::Value| {
        v.get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("value")
            .to_string()
    };
    if let Some(arr) = outputs.as_array() {
        let mut entries: Vec<_> = arr.iter().collect();
        entries.sort_by_key(|v| v.get("id").and_then(|i| i.as_u64()).unwrap_or(0));
        entries.into_iter().map(name).collect()
    } else if let Some(obj) = outputs.as_object() {
        let mut entries: Vec<_> = obj.iter().collect();
        entries.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(u64::MAX));
        entries.into_iter().map(|(_, v)| name(v)).collect()
    } else {
        Vec::new()
    }
}

/// A control's statistics for a period: the output names and the records.
pub struct Statistics {
    pub names: Vec<String>,
    pub entries: Vec<StatsEntry>,
}

/// The statistics of a day or month (default: this month): from Statistics
/// V2 when the control has a non-accumulated group, else from the legacy
/// statistics files. No records is an empty `entries`.
pub fn read_statistics(
    lox: &LoxClient,
    uuid: &str,
    ctrl_json: Option<&Value>,
    day: Option<&str>,
    month: Option<&str>,
) -> Result<Statistics> {
    // both end up in a request path
    if let Some(d) = day {
        chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
            .with_context(|| format!("{d:?} is not a day: give YYYY-MM-DD"))?;
    }
    if let Some(m) = month {
        chrono::NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d")
            .ok()
            .filter(|_| m.len() == 7)
            .with_context(|| format!("{m:?} is not a month: give YYYY-MM"))?;
    }
    if let Some(cj) = ctrl_json
        && let Some(group) = loxone_client::statv2::groups(cj)
            .into_iter()
            .find(|g| !g.accumulated)
    {
        let (from, to) = stats_v2_range(day, month)?;
        let data = lox.get_bytes(&loxone_client::statv2::raw_path(
            uuid, from, to, &group.id, None,
        ))?;
        let names: Vec<String> = group.points.iter().map(|(_, t)| t.clone()).collect();
        let entries: Vec<StatsEntry> = loxone_client::statv2::records(&data, names.len())?
            .into_iter()
            .map(|(t, values)| StatsEntry {
                timestamp: chrono::DateTime::from_timestamp(t, 0)
                    .map(|d| {
                        d.with_timezone(&chrono::Local)
                            .format("%Y-%m-%d %H:%M:%S")
                            .to_string()
                    })
                    .unwrap_or_default(),
                values,
            })
            .collect();
        return Ok(Statistics { names, entries });
    }
    let names: Vec<String> = ctrl_json
        .and_then(|cj| cj.get("statistic"))
        .and_then(|s| s.get("outputs"))
        .map(statistic_output_names)
        .filter(|names| !names.is_empty())
        .unwrap_or_else(|| vec!["value".to_string()]);
    let num_outputs = names.len();

    let period = stats_period(day, month);
    let bare = stats_file_path(uuid, &period);
    let data = match lox.get_bytes(&bare) {
        Ok(d) => d,
        Err(_) => {
            let listing = lox.get_text("/dev/fslist//stats")?;
            let files = find_stats_files(&listing, uuid, &period);
            if files.is_empty() {
                anyhow::bail!(
                    "No statistics files found for {} in period {}",
                    uuid,
                    period
                );
            }
            let path = format!("/dev/fsget//stats/{}", files[0]);
            lox.get_bytes(&path)?
        }
    };
    if data.is_empty() {
        return Ok(Statistics {
            names,
            entries: Vec::new(),
        });
    }
    let entry_size = 4 + 4 + num_outputs * 8;
    let entries = match stats_data_offset(&data, entry_size) {
        Some(offset) => parse_stats_entries(&data[offset..], num_outputs),
        // Too short for a header: a file without entries
        None if data.len() <= 12 => Vec::new(),
        None => anyhow::bail!(
            "The Miniserver's answer for {} in period {} is not a statistics file",
            uuid,
            period
        ),
    };
    Ok(Statistics { names, entries })
}

/// The values of a day or a month, as [`read_statistics`]. The older
/// statistics keep a file per month: for a day, its month is read and the
/// day kept.
pub fn read_day_or_month(
    lox: &LoxClient,
    uuid: &str,
    ctrl_json: &Value,
    day: Option<&str>,
    month: Option<&str>,
) -> Result<Statistics> {
    let monthly = loxone_client::statv2::groups(ctrl_json).is_empty();
    let Some(d) = day.filter(|_| monthly) else {
        return read_statistics(lox, uuid, Some(ctrl_json), day, month);
    };
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
        .with_context(|| format!("{d:?} is not a day: give YYYY-MM-DD"))?;
    let mut s = read_statistics(lox, uuid, Some(ctrl_json), None, Some(&d[..7]))?;
    s.entries.retain(|e| e.timestamp.starts_with(d));
    Ok(s)
}

/// When a day starts in local time (unix seconds).
pub fn local_midnight(d: chrono::NaiveDate) -> Result<i64> {
    use chrono::TimeZone;
    chrono::Local
        .from_local_datetime(&d.and_hms_opt(0, 0, 0).context("bad date")?)
        .earliest()
        .map(|t| t.timestamp())
        .context("date does not exist in the local time zone")
}

/// Local-time range [from, to] (unix seconds) for Statistics V2: a day, a month,
/// or (default) the current month up to now.
pub fn stats_v2_range(day: Option<&str>, month: Option<&str>) -> Result<(i64, i64)> {
    use chrono::{Datelike, Local, NaiveDate};
    let start = local_midnight;
    let next_month = |d: NaiveDate| {
        if d.month() == 12 {
            NaiveDate::from_ymd_opt(d.year() + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(d.year(), d.month() + 1, 1)
        }
    };
    if let Some(d) = day {
        let d = NaiveDate::parse_from_str(d, "%Y-%m-%d").context("--day must be YYYY-MM-DD")?;
        let next = d.succ_opt().context("bad date")?;
        return Ok((start(d)?, start(next)? - 1));
    }
    let first = match month {
        Some(m) => NaiveDate::parse_from_str(&format!("{}-01", m), "%Y-%m-%d")
            .context("--month must be YYYY-MM")?,
        None => Local::now().date_naive().with_day(1).context("bad date")?,
    };
    let end = start(next_month(first).context("bad date")?)? - 1;
    Ok((start(first)?, end.min(Local::now().timestamp())))
}

#[cfg(test)]
mod state_tests {
    use super::parse_changed;

    #[test]
    fn autopilot_changed_seconds() {
        let (secs, at) = parse_changed("1793275220").unwrap();
        assert_eq!(secs, 1793275220);
        assert_eq!(at.unwrap().timestamp(), 1793275220);
        assert_eq!(parse_changed("0").unwrap(), (0, None));
        assert!(parse_changed("soon").is_err());
    }
}
