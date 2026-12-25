//! Tools that answer questions about the house: its log, what was changed in
//! the program, values over time, and how the Miniserver and its devices are.
//! They only read.

use std::fmt::Write;

use anyhow::{Result, anyhow, bail};
use loxone_config::{LoxoneDoc, Project};
use serde::Deserialize;
use serde_json::Value;

use super::super::outside::Outside;
use super::super::{history, rights, save};
use super::tools::{Answer, Turn, answer, args, text};
use crate::hardware::{self, HwStatus};
use crate::logic::is_access_line;

/// Lines of the log, unless the model asks for more.
const LOG_LINES: usize = 80;
const MAX_LOG_LINES: usize = 300;
/// Kinds of lines that repeat, named by `log`
const REPEATS: usize = 8;
/// All that the model gets to know about a change of a user or a group
const PEOPLE: &str = "A user or a group changed";
const SAVES: usize = 15;
const SAVES_OF_A_CONTROL: usize = 100;
/// Lines of one save
const SAVE_LINES: usize = 25;
/// Values of a curve between its first and last
const SAMPLES: usize = 48;

// ── The log ───────────────────────────────────────────────────────────────────

pub fn log(t: &mut Turn, v: Value) -> Result<Answer> {
    #[derive(Deserialize)]
    struct A {
        find: Option<String>,
        lines: Option<usize>,
    }
    let a: A = args(v)?;
    let all = t
        .miniserver(|lox| Ok(lox.log()?))
        .map_err(|e| anyhow!("The Miniserver did not give its log: {e:#}"))?;
    let words: Vec<String> = (a.find.unwrap_or_default().split_whitespace())
        .map(str::to_lowercase)
        .collect();
    let lines: Vec<&str> = (all.lines())
        .filter(|l| !l.trim().is_empty())
        .filter(|l| {
            let l = l.to_lowercase();
            words.iter().all(|w| l.contains(w))
        })
        .collect();
    let n = a.lines.unwrap_or(LOG_LINES).clamp(1, MAX_LOG_LINES);
    let shown = &lines[lines.len().saturating_sub(n)..];
    let mut out = if shown.is_empty() {
        "No line of the log fits.".to_string()
    } else {
        format!(
            "The last {} of {} lines, oldest first:\n{}",
            shown.len(),
            lines.len(),
            shown.join("\n")
        )
    };
    if lines.len() > shown.len() {
        // what repeats, so that a flood of one line does not hide the rest
        let parsed = crate::health::parse_log(lines.join("\n").as_bytes(), lines.len());
        let mut groups = crate::health::group_log(&parsed);
        groups.retain(|g| g.count > 1);
        groups.sort_by_key(|a| std::cmp::Reverse(a.count));
        if !groups.is_empty() {
            out.push_str("\n\nWhat repeats most, in all these lines:\n");
        }
        for g in groups.iter().take(REPEATS) {
            let _ = writeln!(
                out,
                "{} times, {} to {}: {}",
                g.count, g.first, g.last, g.text
            );
        }
    }
    answer("Read the Miniserver's log", t.safe(&out))
}

// ── Saves ─────────────────────────────────────────────────────────────────────

pub fn saves(t: &mut Turn, v: Value) -> Result<Answer> {
    #[derive(Deserialize)]
    struct A {
        control: Option<String>,
    }
    let a: A = args(v)?;
    let control = match a.control.filter(|c| !c.trim().is_empty()) {
        Some(id) => Some(t.find(&id)?),
        None => None,
    };
    let uuid = control.as_ref().map(|c| text(&c["uuid"]).to_string());
    let app = t.app().clone();
    let mut out = String::new();
    match app.project.clone() {
        None => out.push_str("There is no project, so loxli keeps no history of saves.\n"),
        Some(project) => {
            let limit = if uuid.is_some() {
                SAVES_OF_A_CONTROL
            } else {
                SAVES
            };
            let list = save::list(&Project::load(&project)?, limit)?;
            {
                let _rt = t.runtime().enter();
                history::catch_up(&app, &list);
            }
            let view = app.history.view(list, uuid.as_deref());
            if view.is_empty() {
                out.push_str("No save changed it.\n");
            } else {
                out.push_str("Saves in loxli, newest first:\n");
            }
            for s in &view {
                write_save(&mut out, s);
            }
        }
    }
    write_outside(&mut out, &app.outside.lock().unwrap().clone());
    let step = match &control {
        Some(c) => format!("Looked at the changes of {}", text(&c["name"])),
        None => "Looked at the changes".to_string(),
    };
    answer(step, t.safe(&out))
}

fn write_outside(out: &mut String, outside: &Outside) {
    let Some(checked) = outside.checked else {
        return;
    };
    let when = local(checked, "%a %Y-%m-%d %H:%M");
    if !outside.app.is_empty() {
        let _ = writeln!(out, "\nChanged in the Loxone app, as of {when}:");
        for c in &outside.app {
            if c.people {
                let _ = writeln!(out, "- {PEOPLE}");
                continue;
            }
            let _ = writeln!(out, "- {}", c.title);
            for l in c.lines.iter().take(SAVE_LINES) {
                let _ = writeln!(out, "  {l}");
            }
        }
    }
    if !outside.changes.is_empty() {
        let _ = writeln!(
            out,
            "\nChanged on the Miniserver outside loxli (Loxone Config), as of {when}:"
        );
        for l in outside.changes.iter().take(SAVE_LINES) {
            let l = if outside.people.contains(l) {
                PEOPLE
            } else {
                l
            };
            let _ = writeln!(out, "- {l}");
        }
    }
}

fn write_save(out: &mut String, s: &Value) {
    let when = local(s["ts"].as_i64().unwrap_or_default(), "%a %Y-%m-%d %H:%M");
    let undone = if s["undone"] == true { " (undone)" } else { "" };
    let _ = writeln!(out, "{when} | {}{undone}", text(&s["subject"]));
    let c = &s["changes"];
    let mut lines = Vec::new();
    for l in list(&c["lights"]) {
        for m in list(&l["moods"]) {
            lines.push(format!(
                "{}: mood {:?} {}",
                text(&l["title"]),
                text(&m["name"]),
                text(&m["what"])
            ));
        }
    }
    for g in list(&c["groups"]) {
        // its lines name people
        if text(&g["title"]).starts_with(rights::WHO_SEES) {
            lines.push(format!("{}: changed", text(&g["title"])));
            continue;
        }
        lines.extend(list(&g["lines"]).map(|l| format!("{}: {}", text(&g["title"]), text(l))));
    }
    lines.extend(list(&c["other"]).map(|l| match text(l) {
        l if is_access_line(l) => PEOPLE.to_string(),
        l => l.to_string(),
    }));
    if c.is_null() {
        let files: Vec<&str> = list(&s["files"]).map(text).collect();
        lines.push(format!("changed {}", files.join(", ")));
    }
    let more = lines.len().saturating_sub(SAVE_LINES);
    for l in lines.into_iter().take(SAVE_LINES) {
        let _ = writeln!(out, "  - {l}");
    }
    if more > 0 {
        let _ = writeln!(out, "  … and {more} more");
    }
}

// ── Values over time ──────────────────────────────────────────────────────────

pub fn curve(t: &mut Turn, v: Value) -> Result<Answer> {
    #[derive(Deserialize)]
    struct A {
        id: Option<String>,
        day: Option<String>,
        month: Option<String>,
    }
    let a: A = args(v)?;
    let house = t.app().hub.house();
    let Some(id) = a.id.filter(|i| !i.trim().is_empty()) else {
        let mut names: Vec<String> = (t.controls())
            .filter(|c| house.stats.contains_key(text(&c["uuid"])))
            .map(|c| {
                format!(
                    "{} ({}), id {}",
                    text(&c["name"]),
                    t.room_name(c),
                    text(&c["uuid"])
                )
            })
            .collect();
        names.sort();
        let out = if names.is_empty() {
            "Nothing in the house records statistics. It is switched on per thing in Loxone Config."
                .to_string()
        } else {
            format!("These record their values:\n{}", names.join("\n"))
        };
        return answer("Looked for recorded values", t.safe(&out));
    };
    let c = t.find(&id)?;
    let (uuid, name) = (text(&c["uuid"]).to_string(), text(&c["name"]).to_string());
    let Some(stats) = house.stats.get(&uuid).cloned() else {
        bail!(
            "{name} records no values. Statistics are switched on per thing in Loxone Config. Call `curve` without an id for those that record."
        );
    };
    let (day, month) = match (a.day.filter(|d| !d.is_empty()), a.month) {
        (None, None) => (
            Some(chrono::Local::now().format("%Y-%m-%d").to_string()),
            None,
        ),
        (day, month) => (day, month.filter(|m| !m.is_empty())),
    };
    let of = day.clone().or(month.clone()).unwrap_or_default();
    let s = t.miniserver(move |lox| {
        crate::inventory::read_day_or_month(lox, &uuid, &stats, day.as_deref(), month.as_deref())
    })?;
    let mut out = format!("{name}, {of}");
    if let Some(f) = c["format"].as_str() {
        let _ = write!(out, ", shown as {f}");
    }
    out.push('\n');
    if s.entries.is_empty() {
        out.push_str("Nothing was recorded then.");
    } else {
        out.push_str(&summary(&s));
    }
    answer(format!("Looked at the values of {name}"), t.safe(&out))
}

fn summary(s: &crate::inventory::Statistics) -> String {
    let mut out = String::new();
    let e = &s.entries;
    let _ = writeln!(
        out,
        "{} values from {} to {}",
        e.len(),
        e[0].timestamp,
        e[e.len() - 1].timestamp
    );
    for (i, name) in s.names.iter().enumerate() {
        let at = |pick: fn(f64, f64) -> bool| {
            (e.iter().filter(|x| x.values.len() > i))
                .reduce(|a, b| if pick(b.values[i], a.values[i]) { b } else { a })
                .map(|x| (x.values[i], x.timestamp.as_str()))
        };
        let (Some((lo, lo_at)), Some((hi, hi_at))) = (at(|a, b| a < b), at(|a, b| a > b)) else {
            continue;
        };
        let values: Vec<f64> = e.iter().filter_map(|x| x.values.get(i).copied()).collect();
        let avg = values.iter().sum::<f64>() / values.len() as f64;
        let _ = writeln!(
            out,
            "{name}: lowest {} at {lo_at}, highest {} at {hi_at}, average {}, last {}",
            num(lo),
            num(hi),
            num(avg),
            num(*values.last().unwrap_or(&f64::NAN)),
        );
    }
    let step = e.len().div_ceil(SAMPLES).max(1);
    out.push_str("Values in between:\n");
    for x in e
        .iter()
        .step_by(step)
        .chain(e.last().filter(|_| !(e.len() - 1).is_multiple_of(step)))
    {
        let vals: Vec<String> = x.values.iter().map(|v| num(*v)).collect();
        let _ = writeln!(out, "{} {}", x.timestamp, vals.join(", "));
    }
    out
}

fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

// ── Health ────────────────────────────────────────────────────────────────────

pub fn health(t: &mut Turn, _: Value) -> Result<Answer> {
    let app = t.app().clone();
    let program = t.runtime().block_on(async move { app.hub.program().await });
    let (status, diagnostics, live) = t.miniserver(|lox| {
        Ok((
            lox.system_status()?,
            lox.diagnostics().ok(),
            hardware::read_live(lox)?,
        ))
    })?;
    // the version looks like an address to the redactor, and is none
    let head = format!("Miniserver: firmware {}", status.firmware);
    let mut out = format!(", program {}", status.plc.name());
    if let Some(p) = status.heap.as_ref().and_then(|h| h.used_pct()) {
        let _ = write!(out, ", memory {p:.0}% used");
    }
    if let Some(cpu) = diagnostics.and_then(|d| d.cpu) {
        let _ = write!(out, ", CPU {cpu:.0}%");
    }
    out.push('\n');
    let doc = program.ok().and_then(|p| LoxoneDoc::parse(&p.bytes).ok());
    match doc {
        Some(doc) => {
            let devices = hardware::compare(&live, &hardware::program_devices(&doc));
            let counts: Vec<String> = (hardware::counts(&devices).into_iter())
                .map(|(s, n)| format!("{n} {}", s.label()))
                .collect();
            let _ = writeln!(out, "Devices: {}", counts.join(", "));
            let wrong: Vec<_> = devices
                .iter()
                .filter(|d| d.status != HwStatus::Ok)
                .collect();
            if !wrong.is_empty() {
                out.push_str("Not as they should be:\n");
            }
            for d in wrong {
                let place = d
                    .place
                    .as_deref()
                    .map(|p| format!(", {p}"))
                    .unwrap_or_default();
                let _ = writeln!(
                    out,
                    "- {} ({}{place}): {}",
                    d.name,
                    d.kind,
                    d.status.label()
                );
            }
        }
        None => {
            let off: Vec<_> = live.iter().filter(|d| !d.online).collect();
            let _ = writeln!(
                out,
                "Devices: {} found, {} offline. The program could not be read, so devices that are missing altogether do not show.",
                live.len(),
                off.len()
            );
            for d in off {
                let _ = writeln!(out, "- {} ({}): offline", d.name, d.kind);
            }
        }
    }
    answer(
        "Looked at the Miniserver and its devices",
        head + &t.safe(&out),
    )
}

// ── Energy ────────────────────────────────────────────────────────────────────

const TOP_METERS: usize = 12;

pub fn energy(t: &mut Turn, _: Value) -> Result<Answer> {
    let st = t.app().hub.house().structure.clone();
    let (flow, top, count) = t.miniserver(move |c| {
        Ok(crate::energy::now(&st, TOP_METERS, |u| {
            crate::energy::parse_all(&c.get_all(u).unwrap_or_default())
        }))
    })?;
    let mut out = String::new();
    let unit = |u: &Option<String>| u.clone().unwrap_or_default();
    let mut flowing = Vec::new();
    match &flow {
        Ok(f) => {
            let u = unit(&f.unit);
            let mut say = |what: &str, v: Option<f64>| {
                if let Some(v) = v {
                    let _ = writeln!(out, "{what}: {} {u}", num(v));
                }
            };
            say("The house uses", f.consumption);
            say("Solar makes", f.production);
            say("From the grid (minus: to the grid)", f.grid);
            say("Battery (minus: discharging)", f.battery);
            if let Some(soc) = f.battery_soc {
                let _ = writeln!(out, "Battery charge: {soc:.0}%");
            }
            flowing.extend(f.nodes.iter().filter_map(|n| n.uuid.clone()));
        }
        Err(_) => out.push_str("The house has no energy flow monitor.\n"),
    }
    let users: Vec<_> = top
        .iter()
        .filter(|m| m.power > 0.0 && !flowing.contains(&m.uuid))
        .collect();
    if !users.is_empty() {
        let _ = writeln!(out, "Meters that use the most now, of {count}:");
        for m in users {
            let room = m
                .room
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- {}{room}: {} {}",
                m.name,
                num(m.power),
                unit(&m.unit)
            );
        }
    }
    answer("Looked at the energy", t.safe(&out))
}

/// The operating mode, sunrise and sunset, from the house's values.
pub fn today(house: &Value) -> String {
    let value = |key: &str| {
        let uuid = text(&house["globals"][key]);
        house["values"][uuid].as_f64()
    };
    let hm = |m: f64| format!("{:02}:{:02}", (m / 60.0) as u32, (m % 60.0) as u32);
    let mut out = String::new();
    if let Some(mode) = value("operatingMode") {
        let name = house["modes"][format!("{}", mode as i64)].as_str();
        let _ = writeln!(out, "Operating mode: {}", name.unwrap_or("unknown"));
    }
    if let (Some(rise), Some(set)) = (value("sunrise"), value("sunset")) {
        let _ = writeln!(out, "Sunrise {}, sunset {}", hm(rise), hm(set));
    }
    out
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn local(ts: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|t| t.with_timezone(&chrono::Local).format(format).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_save_names_no_users() {
        let mut out = String::new();
        let save = json!({"ts": 1, "subject": "Who sees Hall", "changes": {
            "groups": [
                {"title": "Who sees Hall", "lines": ["cleo sees it: everywhere"]},
                {"title": "Settings of Hall", "lines": ["Name: Flur → Hall"]},
            ],
            "other": ["~ user   dora · renamed", "~ param  Hall · Room  A → B"],
        }});
        write_save(&mut out, &save);
        assert!(!out.contains("cleo") && !out.contains("dora"), "{out}");
        for l in [
            "Who sees Hall: changed",
            PEOPLE,
            "Flur → Hall",
            "Room  A → B",
        ] {
            assert!(out.contains(l), "{out}");
        }
    }

    #[test]
    fn changes_from_outside_name_no_users() {
        let mut o = Outside::default();
        o.checked = Some(1);
        o.people = vec!["Changed: user   dora · renamed".into()];
        o.changes = vec!["Renamed: Licht → Lampe".into(), o.people[0].clone()];
        let mut out = String::new();
        write_outside(&mut out, &o);
        assert!(!out.contains("dora"), "{out}");
        assert!(out.contains(PEOPLE) && out.contains("Lampe"), "{out}");
    }
}
