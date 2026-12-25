//! The house's energy over time, from what its meters recorded (Statistics V2):
//! the power over one day, and what was used, produced, bought and sold per day.
//!
//! The meters are the nodes of [`energy::Layout`]. Energy comes from their
//! counters, which the Miniserver sums up per day itself. The power is a
//! momentary value every few minutes, good for a curve but not for sums.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveDate};
use loxone_client::statv2::{self, Group, Unit};
use serde::Serialize;
use serde_json::Value;

use crate::energy::{self, Layout, NodeReading, Role};
use crate::inventory::local_midnight;

/// Seconds between two points of the power curve.
pub const STEP: i64 = 900;

/// The longest period that is read at once, in days.
pub const MAX_DAYS: i64 = 366;

/// Energy of a period, in the power's unit times hours (usually kWh). `None`
/// when no meter tells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Sums {
    pub production: Option<f64>,
    /// What the house used
    pub consumption: Option<f64>,
    /// From the grid
    pub imported: Option<f64>,
    /// To the grid
    pub exported: Option<f64>,
    pub charged: Option<f64>,
    pub discharged: Option<f64>,
    /// The part of the consumption that did not come from the grid
    pub own: Option<f64>,
}

/// One day of a period.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Day {
    /// `YYYY-MM-DD`
    pub day: String,
    #[serde(flatten)]
    pub sums: Sums,
}

/// The power at one time of a day. Grid: + import / − export. Battery: +
/// charging / − discharging.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Power {
    /// Local time, `YYYY-MM-DD HH:MM:SS`
    pub t: String,
    pub production: Option<f64>,
    pub consumption: Option<f64>,
    pub grid: Option<f64>,
    pub battery: Option<f64>,
    /// Where the power the house used came from
    pub from: Option<Sources>,
}

/// The consumption, split: solar first, then the battery, the rest from the grid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Sources {
    pub solar: f64,
    pub battery: f64,
    pub grid: f64,
}

/// The energy of a period.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct History {
    /// Unit of the power (usually kW); energy is in this unit times hours
    pub unit: Option<String>,
    /// Every day of the period up to today, also those without values
    pub days: Vec<Day>,
    pub total: Sums,
    /// Share of the consumption that did not come from the grid (%)
    pub own_share: Option<f64>,
    /// Share of the production that was not exported (%)
    pub self_use: Option<f64>,
    /// The power over the day, when the period is a single day
    pub power: Vec<Power>,
    /// Meters of the energy flow that keep no counter readings
    pub missing: Vec<String>,
}

/// A meter's counters: the group, and where its outputs are in a record.
struct Counters {
    group: Group,
    total: usize,
    /// The other direction: exported to the grid, or charged into a storage
    negative: Option<usize>,
}

fn counters(ctrl: &Value) -> Option<Counters> {
    let group = statv2::groups(ctrl)
        .into_iter()
        .find(|g| g.accumulated && g.points.iter().any(|(o, _)| o == "total"))?;
    let at = |name: &str| group.points.iter().position(|(o, _)| o == name);
    Some(Counters {
        total: at("total")?,
        negative: at("totalNeg"),
        group,
    })
}

/// What a meter counted per day: (total, the other direction).
type Counted = BTreeMap<String, (f64, Option<f64>)>;

/// The energy from `first` to `last` (both included), seen at `now` (unix
/// seconds). `fetch` reads a path of the Miniserver.
pub fn read(
    st: &Value,
    overrides: &BTreeMap<String, String>,
    first: NaiveDate,
    last: NaiveDate,
    now: i64,
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<History> {
    let layout = Layout::with_overrides(st, overrides);
    let today = local(now).date_naive();
    let last = last.min(today);
    let (from, until) = (
        local_midnight(first)?,
        local_midnight(last.succ_opt().context("bad date")?)?,
    );
    let one_day = first == last;

    let mut missing = Vec::new();
    let mut counted: Vec<(Role, Counted)> = Vec::new();
    let mut curves: Vec<(Role, Curve)> = Vec::new();
    for n in &layout.nodes {
        let ctrl =
            (n.ctrl.as_deref()).and_then(|u| Some((u, st.pointer(&format!("/controls/{u}"))?)));
        let Some((uuid, ctrl)) = ctrl else {
            missing.push(n.name(st));
            continue;
        };
        match counters(ctrl) {
            Some(c) if first <= last => {
                let path = statv2::diff_path(uuid, from, until, Unit::Day, &c.group.id);
                let records = statv2::records(&fetch(&path)?, c.group.points.len())?;
                let days = (records.into_iter())
                    .filter(|(t, _)| (from..until).contains(t))
                    .map(|(t, v)| {
                        let neg = c.negative.map(|i| v[i]);
                        (local(t).format("%Y-%m-%d").to_string(), (v[c.total], neg))
                    })
                    .collect();
                counted.push((n.role, days));
            }
            Some(_) => {}
            None => missing.push(n.name(st)),
        }
        if one_day && let Some(c) = Curve::read(uuid, ctrl, from, until, now, &mut fetch)? {
            curves.push((n.role, c));
        }
    }

    let days: Vec<Day> = (first.iter_days())
        .take_while(|d| *d <= last)
        .map(|d| {
            let day = d.format("%Y-%m-%d").to_string();
            let sums = sums_of(&day, &counted);
            Day { day, sums }
        })
        .collect();
    let total = total(&days);
    Ok(History {
        unit: layout.unit(st),
        own_share: share(total.own, total.consumption),
        self_use: total
            .exported
            .zip(total.production)
            .and_then(|(e, p)| share(Some(p - e), Some(p))),
        total,
        power: if one_day {
            power(&curves, from, until.min(now))
        } else {
            Vec::new()
        },
        days,
        missing,
    })
}

fn local(t: i64) -> DateTime<Local> {
    DateTime::from_timestamp(t, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

/// Three decimals: a watt, or a watt hour. Never −0.
fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0 + 0.0
}

/// `part` of `whole` in percent, when there is a whole worth sharing.
fn share(part: Option<f64>, whole: Option<f64>) -> Option<f64> {
    let whole = whole.filter(|w| *w > 0.05)?;
    Some((part? / whole * 100.0).clamp(0.0, 100.0))
}

fn sums_of(day: &str, counted: &[(Role, Counted)]) -> Sums {
    // (total, the other direction) of all meters of a role
    let of = |role: Role| -> (Option<f64>, Option<f64>) {
        let mut sum = (None, None);
        let days = (counted.iter())
            .filter(|(r, _)| *r == role)
            .filter_map(|(_, d)| d.get(day));
        for (total, negative) in days {
            *sum.0.get_or_insert(0.0) += total;
            if let Some(n) = negative {
                *sum.1.get_or_insert(0.0) += n;
            }
        }
        sum
    };
    let (production, _) = of(Role::Production);
    let (load, _) = of(Role::Load);
    let (discharged, charged) = of(Role::Storage);
    let (imported, exported) = match of(Role::Grid) {
        // Days before a meter's first record count exactly 0. A house on the
        // grid always moves its meter, so that is a day without values.
        (Some(i), e) if i == 0.0 && e.unwrap_or(0.0) == 0.0 => (None, None),
        g => g,
    };
    let consumption = match imported {
        Some(i) => Some(
            (i - exported.unwrap_or(0.0) + production.unwrap_or(0.0) + discharged.unwrap_or(0.0)
                - charged.unwrap_or(0.0))
            .max(0.0),
        ),
        None => load.filter(|l| *l > 0.0),
    };
    let own = consumption.zip(imported).map(|(c, i)| c - i.min(c));
    let recorded = consumption.is_some() || production.is_some_and(|p| p > 0.0);
    if !recorded {
        return Sums::default();
    }
    Sums {
        production: production.map(round),
        consumption: consumption.map(round),
        imported: imported.map(round),
        exported: exported.map(round),
        charged: charged.map(round),
        discharged: discharged.map(round),
        own: own.map(round),
    }
}

fn total(days: &[Day]) -> Sums {
    let sum = |f: fn(&Sums) -> Option<f64>| {
        (days.iter())
            .filter_map(|d| f(&d.sums))
            .reduce(|a, b| a + b)
            .map(round)
    };
    Sums {
        production: sum(|s| s.production),
        consumption: sum(|s| s.consumption),
        imported: sum(|s| s.imported),
        exported: sum(|s| s.exported),
        charged: sum(|s| s.charged),
        discharged: sum(|s| s.discharged),
        own: sum(|s| s.own),
    }
}

// ── The power over a day ────────────────────────────────────────────────────

/// A meter's recorded power. A value holds until the next one.
struct Curve {
    samples: Vec<(i64, f64)>,
    /// How long a value holds without a next one, for a meter that records at
    /// fixed times. One that records changes holds its value.
    hold: i64,
}

/// Seconds between two records of a group's mode; `None` when it records changes.
fn interval(mode: u64) -> Option<i64> {
    Some(match mode {
        8 => 300,
        9 => 600,
        10 => 1800,
        11 => 3600,
        12 => 900,
        _ => return None,
    })
}

impl Curve {
    fn read(
        uuid: &str,
        ctrl: &Value,
        from: i64,
        until: i64,
        now: i64,
        fetch: &mut impl FnMut(&str) -> Result<Vec<u8>>,
    ) -> Result<Option<Curve>> {
        let group = statv2::groups(ctrl)
            .into_iter()
            .find(|g| !g.accumulated && g.points.iter().any(|(o, _)| o == "actual"));
        let Some(group) = group else { return Ok(None) };
        let path = statv2::raw_path(uuid, from, until, &group.id, Some("actual"));
        let mut samples: Vec<(i64, f64)> = statv2::records(&fetch(&path)?, 1)?
            .into_iter()
            .map(|(t, v)| (t, v[0]))
            // a range that ends after now also brings the value of now
            .filter(|(t, v)| (from..until).contains(t) && *t <= now && v.is_finite())
            .collect();
        samples.sort_by_key(|(t, _)| *t);
        Ok(Some(Curve {
            samples,
            hold: interval(group.mode).map_or(i64::MAX, |i| 2 * i),
        }))
    }

    /// The mean power from `from` to `until`, over the time that has values.
    fn mean(&self, from: i64, until: i64) -> Option<f64> {
        let (mut sum, mut time) = (0.0, 0);
        for (i, (t, v)) in self.samples.iter().enumerate() {
            let next = self.samples.get(i + 1).map_or(i64::MAX, |(t, _)| *t);
            let ends = next.min(t.saturating_add(self.hold)).min(until);
            let holds = ends - (*t).max(from);
            if holds > 0 {
                sum += v * holds as f64;
                time += holds;
            }
        }
        (time > 0).then_some(sum / time as f64)
    }
}

/// The power every [`STEP`] seconds; empty when no meter recorded any.
fn power(curves: &[(Role, Curve)], from: i64, until: i64) -> Vec<Power> {
    if curves.iter().all(|(_, c)| c.samples.is_empty()) {
        return Vec::new();
    }
    (from..until)
        .step_by(STEP as usize)
        .map(|t| {
            let readings: Vec<NodeReading> = (curves.iter())
                .map(|(role, c)| NodeReading {
                    role: *role,
                    power: c.mean(t, (t + STEP).min(until)),
                    soc: None,
                    uuid: None,
                })
                .collect();
            let f = energy::flow(&readings, |_| None);
            // As for the days: what the meters around the house say. The house's
            // own meters may cover a part of it only.
            let consumption = match f.grid {
                Some(g) => Some((g + f.pv.unwrap_or(0.0) - f.batt.unwrap_or(0.0)).max(0.0)),
                None => f.home,
            };
            let from = consumption.map(|c| {
                let solar = f.pv.unwrap_or(0.0).clamp(0.0, c);
                let battery = (-f.batt.unwrap_or(0.0)).clamp(0.0, c - solar);
                Sources {
                    solar: round(solar),
                    battery: round(battery),
                    grid: round(c - solar - battery),
                }
            });
            Power {
                t: local(t).format("%Y-%m-%d %H:%M:%S").to_string(),
                production: f.pv.map(round),
                consumption: consumption.map(round),
                grid: f.grid.map(round),
                battery: f.batt.map(round),
                from,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn meter(name: &str, two_way: bool, mode: u64) -> Value {
        let mut points = vec![json!({"output": "total", "title": "Reading"})];
        if two_way {
            points.push(json!({"output": "totalNeg", "title": "Reading"}));
        }
        json!({"name": name, "type": "Meter",
        "details": {"type": if two_way { "bidirectional" } else { "unidirectional" }, "actualFormat": "%.3fkW"},
        "statisticV2": {"groups": [
            {"id": "1", "mode": mode, "dataPoints": [{"output": "actual", "title": "Power"}]},
            {"id": "2", "mode": 11, "accumulated": true, "dataPoints": points},
        ]}})
    }

    fn house() -> Value {
        let node = |t: &str, u: &str| json!({"nodeType": t, "title": u, "ctrlUuid": u});
        json!({"controls": {
            "efm": {"name": "Energy", "type": "EFM", "details": {"actualFormat": "%.3fkW", "nodes": [
                node("Grid", "grid"), node("Production", "pv"), node("Storage", "battery"), node("Load", "load"),
            ]}},
            "grid": meter("Grid", true, 12),
            "pv": meter("Solar", false, 12),
            "battery": meter("Battery", true, 12),
            "load": meter("House", false, 12),
        }})
    }

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn start(s: &str) -> i64 {
        local_midnight(day(s)).unwrap()
    }

    fn bytes(records: &[(i64, &[f64])]) -> Vec<u8> {
        let mut d = Vec::new();
        for (t, v) in records {
            d.extend((*t as u32).to_le_bytes());
            v.iter().for_each(|v| d.extend(v.to_le_bytes()));
        }
        d
    }

    const NOTHING: &[u8] =
        b"<?xml version=\"1.0\"?>\r\n<LL control=\"x\" value=\"x\" Code=\"400\"/>";

    /// Answers `<uuid>/<raw|diff>`, and nothing recorded for the rest.
    fn answers(of: Vec<(&'static str, Vec<u8>)>) -> impl FnMut(&str) -> Result<Vec<u8>> {
        move |path| {
            let mut p = path.trim_start_matches("/dev/sps/getStatistic/").split('/');
            let key = format!("{}/{}", p.next().unwrap(), p.next().unwrap());
            let found = of.iter().find(|(k, _)| *k == key);
            Ok(found.map_or(NOTHING.to_vec(), |(_, d)| d.clone()))
        }
    }

    fn get(
        st: &Value,
        first: &str,
        last: &str,
        now: i64,
        of: Vec<(&'static str, Vec<u8>)>,
    ) -> History {
        read(
            st,
            &BTreeMap::new(),
            day(first),
            day(last),
            now,
            answers(of),
        )
        .unwrap()
    }

    #[test]
    fn sums_up_the_days_and_the_own_power() {
        let (a, b) = (start("2026-06-01"), start("2026-06-02"));
        let h = get(
            &house(),
            "2026-05-31",
            "2026-06-02",
            b + 3600 * 20,
            vec![
                (
                    "grid/diff",
                    bytes(&[(a - 86400, &[0.0, 0.0]), (a, &[2.0, 6.0]), (b, &[5.0, 0.0])]),
                ),
                (
                    "pv/diff",
                    bytes(&[(a - 86400, &[0.0]), (a, &[20.0]), (b, &[4.0])]),
                ),
                (
                    "battery/diff",
                    bytes(&[(a - 86400, &[0.0, 0.0]), (a, &[3.0, 5.0]), (b, &[1.0, 0.0])]),
                ),
            ],
        );
        assert_eq!(h.unit.as_deref(), Some("kW"));
        assert_eq!(h.missing, Vec::<String>::new());
        assert!(h.power.is_empty());
        let days: Vec<&str> = h.days.iter().map(|d| d.day.as_str()).collect();
        assert_eq!(days, ["2026-05-31", "2026-06-01", "2026-06-02"]);
        // before the first record everything counts 0: no values
        assert_eq!(h.days[0].sums, Sums::default());
        // 2 bought − 6 sold + 20 made + 3 out of the battery − 5 into it
        assert_eq!(h.days[1].sums.consumption, Some(14.0));
        assert_eq!(h.days[1].sums.own, Some(12.0));
        assert_eq!(h.days[2].sums.consumption, Some(10.0));
        assert_eq!(h.total.consumption, Some(24.0));
        assert_eq!(h.total.own, Some(17.0));
        assert_eq!(h.own_share.unwrap().round(), 71.0);
        // 18 of the 24 produced were not sold
        assert_eq!(h.self_use, Some(75.0));
    }

    #[test]
    fn a_battery_charged_from_the_grid_is_no_own_power() {
        let a = start("2026-12-01");
        let h = get(
            &house(),
            "2026-12-01",
            "2026-12-01",
            a + 90_000,
            vec![
                ("grid/diff", bytes(&[(a, &[15.0, 0.0])])),
                ("battery/diff", bytes(&[(a, &[0.0, 5.0])])),
            ],
        );
        assert_eq!(h.days[0].sums.consumption, Some(10.0));
        assert_eq!(h.days[0].sums.own, Some(0.0));
        assert_eq!(h.own_share, Some(0.0));
        assert_eq!(h.self_use, None);
    }

    #[test]
    fn without_a_grid_reading_the_house_meter_counts() {
        let a = start("2026-06-01");
        let h = get(
            &house(),
            "2026-06-01",
            "2026-06-01",
            a + 90_000,
            vec![
                // recorded nothing yet that day
                ("grid/diff", bytes(&[(a, &[0.0, 0.0])])),
                ("pv/diff", bytes(&[(a, &[9.0])])),
                ("load/diff", bytes(&[(a, &[12.0])])),
            ],
        );
        let s = h.days[0].sums;
        assert_eq!((s.consumption, s.production), (Some(12.0), Some(9.0)));
        assert_eq!((s.imported, s.own), (None, None));
        assert_eq!(h.own_share, None);
    }

    #[test]
    fn the_power_of_a_day_tells_where_it_came_from() {
        let a = start("2026-06-01");
        let q = STEP;
        let h = get(
            &house(),
            "2026-06-01",
            "2026-06-01",
            a + 3 * q + 60,
            vec![
                (
                    "grid/raw",
                    bytes(&[
                        (a, &[1.0]),
                        (a + q, &[-2.0]),
                        (a + 2 * q, &[0.5]),
                        (a + 3 * q, &[8.0]),
                    ]),
                ),
                (
                    "pv/raw",
                    bytes(&[
                        (a, &[0.0]),
                        (a + q, &[4.0]),
                        (a + 2 * q, &[0.2]),
                        (a + 3 * q, &[0.0]),
                    ]),
                ),
                // + discharging
                (
                    "battery/raw",
                    bytes(&[
                        (a, &[0.5]),
                        (a + q, &[-1.0]),
                        (a + 2 * q, &[1.0]),
                        (a + 3 * q, &[-6.0]),
                    ]),
                ),
            ],
        );
        let from: Vec<(f64, f64, f64)> = (h.power.iter())
            .map(|p| p.from.map(|s| (s.solar, s.battery, s.grid)).unwrap())
            .collect();
        assert_eq!(
            from,
            [
                (0.0, 0.5, 1.0),
                (1.0, 0.0, 0.0), // the rest is sold and stored
                (0.2, 1.0, 0.5),
                (0.0, 0.0, 2.0), // the rest charges the battery
            ]
        );
        assert_eq!(h.power[1].grid, Some(-2.0));
        assert_eq!(h.power[1].battery, Some(1.0));
        assert_eq!(h.power[3].t, "2026-06-01 00:45:00");
        // nothing after now
        assert_eq!(h.power.len(), 4);
        let h = get(&house(), "2026-06-01", "2026-06-01", a + 3 * q, vec![]);
        assert_eq!((h.power.len(), h.days.len()), (0, 1));
    }

    #[test]
    fn a_value_holds_until_the_next_one() {
        let fixed = Curve {
            samples: vec![(0, 2.0), (300, 4.0), (7200, 1.0)],
            hold: 600,
        };
        // 300 s of 2, then 600 s of 4
        assert_eq!(
            fixed.mean(0, 900),
            Some((2.0 * 300.0 + 4.0 * 600.0) / 900.0)
        );
        // the meter stopped recording
        assert_eq!(fixed.mean(1800, 2700), None);
        let changes = Curve {
            samples: vec![(0, 2.0), (300, 4.0)],
            hold: i64::MAX,
        };
        assert_eq!(changes.mean(80_000, 80_900), Some(4.0));
        assert_eq!(changes.mean(-900, 0), None);
    }

    #[test]
    fn names_the_meters_that_record_nothing() {
        let mut st = house();
        st["controls"]["battery"]["statisticV2"] = Value::Null;
        st["controls"]["efm"]["details"]["nodes"][1]["ctrlUuid"] = json!("gone");
        let a = start("2026-06-01");
        let h = get(&st, "2026-06-01", "2026-06-07", a + 100, vec![]);
        assert_eq!(h.missing, ["pv", "battery"]);
        // nothing after today
        assert_eq!(h.days.len(), 1);
        assert_eq!(h.total, Sums::default());
    }

    #[test]
    fn a_refused_request_is_an_error() {
        let (first, last) = (day("2026-06-01"), day("2026-06-02"));
        let e = read(
            &house(),
            &BTreeMap::new(),
            first,
            last,
            start("2026-06-05"),
            |_| Ok(b"<?xml version=\"1.0\"?><LL Code=\"403\"/>".to_vec()),
        );
        assert!(e.unwrap_err().to_string().contains("403"));
    }
}
