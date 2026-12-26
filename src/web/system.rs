//! How the Miniserver is, for the System page and Home: its diagnostics,
//! devices, bus and LAN, its log, what is worth a look, values over time and
//! the energy flow. The reads are in the shared layers; this only shapes them.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::anyhow;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Json;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Api, Failure, S, notices};
use crate::health::{self, LogLevel};
use crate::{energy, energy_history};

/// Lines of the log that are read, and shown at most
const LOG_READ: usize = 5000;
const LOG_SHOWN: usize = 300;
/// How long Home's look stays fresh
const ATTENTION_FOR: Duration = Duration::from_secs(120);
/// Enough to leave out the meters of the flow itself
const TOP_METERS: usize = 12;
/// Worth a look above these
const CPU_HIGH: f64 = 85.0;
const HEAP_HIGH: f64 = 90.0;
const CLOCK_OFF: f64 = 60.0;
const BATTERY_LOW: u32 = 20;
/// Kinds of errors Home names
const ERROR_GROUPS: usize = 2;

/// What changes slowly, or costs many requests: the full diagnostics, the
/// devices, and the bus and LAN counters.
#[derive(Clone)]
struct Slow {
    diag: Option<health::Diag>,
    devices: Vec<health::Device>,
    buslan: Option<health::BusLan>,
}

/// How long [`Slow`] stays fresh
const SLOW_FOR: Duration = Duration::from_secs(60);

pub async fn get_system(State(app): S) -> Api {
    static SLOW: Mutex<Option<(Instant, Slow)>> = Mutex::new(None);
    static READING: AtomicBool = AtomicBool::new(false);
    let cached = (SLOW.lock().unwrap().as_ref())
        // while one call reads them anew, the others take the old ones
        .filter(|(at, _)| at.elapsed() < SLOW_FOR || READING.load(Ordering::Relaxed))
        .map(|(_, s)| s.clone());
    let (status, cpu, plc, slow) = app
        .hub
        .with_client(move |c| {
            let slow = match cached {
                Some(s) => s,
                None => {
                    READING.store(true, Ordering::Relaxed);
                    let read = || -> anyhow::Result<Slow> {
                        Ok(Slow {
                            diag: health::read_diag(c).ok(),
                            devices: health::parse_status_xml(&crate::hardware::status_xml(c)?),
                            buslan: health::read_buslan(c).ok(),
                        })
                    };
                    let s = read();
                    if let Ok(s) = &s {
                        *SLOW.lock().unwrap() = Some((Instant::now(), s.clone()));
                    }
                    READING.store(false, Ordering::Relaxed);
                    s?
                }
            };
            let cpu = c.value("/jdev/sys/lastcpu").ok();
            let plc = c.value("/jdev/sps/status").ok().filter(|p| !p.is_empty());
            Ok((c.system_status()?, cpu, plc, slow))
        })
        .await?;
    // the fast values are new on every call
    let mut diag = slow.diag.clone().unwrap_or_default();
    let (now, sps) = cpu
        .as_deref()
        .map(loxone_client::system::parse_cpu)
        .unwrap_or_default();
    diag.cpu = now.or(diag.cpu);
    diag.sps = sps.or(diag.sps);
    diag.plc = plc.or(diag.plc);
    if let Some(h) = status.heap {
        diag.heap_used_kb = Some(h.used_kb);
        diag.heap_total_kb = Some(h.total_kb);
    }
    let devices: Vec<Value> = (slow.devices.iter())
        .map(|d| {
            let mut v = json!(d);
            v["problem"] = d.problem().into();
            v
        })
        .collect();
    let counters: Vec<Value> = (slow.buslan.iter().flat_map(|b| &b.counters))
        .map(|(name, n)| json!({"name": name, "value": n, "error": health::is_error_counter(name)}))
        .collect();
    Ok(Json(json!({
        "firmware": status.firmware,
        "program": status.plc.name(),
        "heap": diag.heap_pct(),
        "sdError": diag.sd_error(),
        "diag": diag,
        "devices": devices,
        "counters": counters,
    })))
}

#[derive(Deserialize)]
pub struct LogQuery {
    find: Option<String>,
    /// `warning`: warnings and errors only
    level: Option<String>,
    /// Lines that say the same as one
    group: Option<bool>,
}

pub async fn get_log(State(app): S, Query(q): Query<LogQuery>) -> Api {
    let text = app.hub.with_client(|c| Ok(c.log()?)).await?;
    let words: Vec<String> = (q.find.unwrap_or_default().split_whitespace())
        .map(str::to_lowercase)
        .collect();
    let least = match q.level.as_deref() {
        Some("warning") => LogLevel::Warning,
        Some("error") => LogLevel::Error,
        _ => LogLevel::Info,
    };
    let all = health::parse_log(text.as_bytes(), LOG_READ);
    let fit: Vec<_> = (all.iter().rev())
        .filter(|l| l.level >= least)
        .filter(|l| {
            let t = l.text.to_lowercase();
            words.iter().all(|w| t.contains(w))
        })
        .collect();
    let mut v = json!({"found": fit.len(), "read": all.len()});
    if q.group == Some(true) {
        let groups = health::group_log(fit.iter().rev().copied());
        v["groups"] = json!(groups.iter().take(LOG_SHOWN).collect::<Vec<_>>());
    } else {
        v["lines"] = json!(fit.iter().take(LOG_SHOWN).collect::<Vec<_>>());
    }
    Ok(Json(v))
}

/// What Home points out, and when it was read
static ATTENTION: Mutex<Option<(Instant, Value)>> = Mutex::new(None);

/// Something Home points out may be gone.
pub(super) fn look_again() {
    *ATTENTION.lock().unwrap() = None;
}

/// What Home points out about the Miniserver. Devices that are offline come
/// from `devices`.
pub async fn get_attention(State(app): S) -> Api {
    if let Some((at, v)) = ATTENTION.lock().unwrap().as_ref()
        && at.elapsed() < ATTENTION_FOR
    {
        return Ok(Json(v.clone()));
    }
    let cfg = app.hub.cfg.clone();
    let (diag, devices, log, messages) = app
        .hub
        .with_client(move |c| {
            Ok((
                health::read_diag(c).ok(),
                health::parse_status_xml(&crate::hardware::status_xml(c)?),
                // an administrator only
                c.log().ok(),
                notices::open(&mut cfg.client()?).unwrap_or_default(),
            ))
        })
        .await?;
    let since = (chrono::Local::now() - chrono::Duration::hours(24))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let errors: Vec<_> = (log.as_deref())
        .map(|l| health::parse_log(l.as_bytes(), LOG_READ))
        .unwrap_or_default()
        .into_iter()
        .filter(|l| l.level == LogLevel::Error && l.time.as_str() >= since.as_str())
        .collect();
    let names = |f: &dyn Fn(&health::Device) -> bool| -> Vec<&str> {
        devices
            .iter()
            .filter(|d| d.online && f(d))
            .map(|d| d.name.as_str())
            .collect()
    };
    // what they say, most often first
    let mut groups = health::group_log(&errors);
    groups.sort_by_key(|a| std::cmp::Reverse(a.count));
    groups.truncate(ERROR_GROUPS);
    let d = diag.as_ref();
    let v = json!({
        "messages": messages,
        "errors": errors.len(),
        "errorGroups": groups,
        "batteries": names(&|d| d.battery.is_some_and(|b| b < BATTERY_LOW)),
        "weak": names(&|d| d.signal.is_some_and(|q| q <= 1)),
        "cpu": d.and_then(|d| d.cpu).filter(|c| *c > CPU_HIGH),
        "heap": d.and_then(|d| d.heap_pct()).filter(|h| *h > HEAP_HIGH),
        "sdError": d.is_some_and(|d| d.sd_error()),
        "clock": d.and_then(|d| d.clock_drift).filter(|c| c.abs() > CLOCK_OFF),
        "program": d.and_then(|d| d.plc_running()).filter(|r| !r).and(d.and_then(|d| d.plc.clone())),
    });
    *ATTENTION.lock().unwrap() = Some((Instant::now(), v.clone()));
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct CurveQuery {
    day: Option<String>,
    month: Option<String>,
}

pub async fn get_curve(
    State(app): S,
    Path(uuid): Path<String>,
    Query(q): Query<CurveQuery>,
) -> Api {
    let house = app.hub.house();
    let Some(stats) = house.stats.get(&uuid).cloned() else {
        return Err(Failure(
            StatusCode::NOT_FOUND,
            anyhow!("It records no values. Statistics are switched on in Loxone Config."),
        ));
    };
    let month = q.month.filter(|m| !m.is_empty());
    let day = q.day.filter(|d| !d.is_empty()).or_else(|| {
        month
            .is_none()
            .then(|| chrono::Local::now().format("%Y-%m-%d").to_string())
    });
    let s = app
        .hub
        .with_client(move |c| {
            crate::inventory::read_day_or_month(c, &uuid, &stats, day.as_deref(), month.as_deref())
        })
        .await
        .map_err(|e| Failure(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    let points: Vec<Value> = (s.entries.iter())
        .map(|e| json!({"t": e.timestamp, "v": e.values}))
        .collect();
    Ok(Json(json!({"names": s.names, "points": points})))
}

pub async fn get_energy(State(app): S) -> Api {
    let st = app.hub.house().structure.clone();
    let (flow, top, count) = app
        .hub
        .with_client(move |c| {
            Ok(energy::now(&st, TOP_METERS, |u| {
                energy::parse_all(&c.get_all(u).unwrap_or_default())
            }))
        })
        .await?;
    Ok(Json(
        json!({"flow": flow.ok(), "top": top, "meters": count}),
    ))
}

#[derive(Deserialize)]
pub struct EnergyQuery {
    /// The last day, `YYYY-MM-DD` (default: today)
    until: Option<String>,
    /// How many days, the last one included (default: 1)
    days: Option<i64>,
}

/// The energy of a day (with its power curve) or of several days.
pub async fn get_energy_history(State(app): S, Query(q): Query<EnergyQuery>) -> Api {
    let wrong = |m: String| Failure(StatusCode::UNPROCESSABLE_ENTITY, anyhow!(m));
    let now = chrono::Local::now();
    let last = match q.until.filter(|d| !d.is_empty()) {
        Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
            .map_err(|_| wrong(format!("{d:?} is not a day: give YYYY-MM-DD")))?,
        None => now.date_naive(),
    };
    let days = q.days.unwrap_or(1);
    let first = (1..=energy_history::MAX_DAYS)
        .contains(&days)
        .then(|| last.checked_sub_signed(chrono::Duration::days(days - 1)))
        .flatten()
        .ok_or_else(|| wrong(format!("Give 1 to {} days", energy_history::MAX_DAYS)))?;
    if last > now.date_naive() {
        return Err(wrong(format!("{last} is in the future")));
    }
    let st = app.hub.house().structure.clone();
    let history = app
        .hub
        .with_client(move |c| {
            let overrides = energy::load_overrides();
            energy_history::read(&st, &overrides, first, last, now.timestamp(), |path| {
                Ok(c.get_bytes(path)?)
            })
        })
        .await?;
    Ok(Json(json!(history)))
}

/// What looks wrong in the program that runs: logic that switches nothing,
/// a motor that cannot move, references to what is gone, inputs nobody
/// reads, names that are there twice in a room.
pub async fn get_lint(State(app): S) -> Api {
    let found = super::of_program(&app, |now, _| {
        let logic = crate::logic::Logic::parse(&now.to_bytes())?;
        Ok(lint(&logic))
    })
    .await?;
    Ok(Json(json!(found)))
}

fn lint(logic: &crate::logic::Logic) -> Vec<Value> {
    (logic.lint().into_iter())
        .map(|f| {
            let b = logic.block_ref(&f.block, None);
            let what = match f.kind {
                "dead-logic" => format!("{} gets signals but switches nothing", b.title),
                "broken-ref" => format!("{} points to something that no longer exists", b.title),
                "unused-input" => format!("{}: a virtual input that nothing uses", b.title),
                "unused-ref" if b.typ == "InputRef" => {
                    format!("{}: placed on a page, wired to nothing", b.title)
                }
                "unused-ref" => format!("{}: placed on a page, nothing drives it", b.title),
                _ => f.message.clone(),
            };
            json!({
                "kind": f.kind,
                "severity": f.severity,
                "block": f.block,
                "title": b.title,
                "type": b.typ,
                "room": b.room,
                "what": what,
            })
        })
        .collect()
}
