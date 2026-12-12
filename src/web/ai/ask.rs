//! Tools that answer questions about the house: its log, what was changed in
//! the program, values over time, and how the Miniserver and its devices are.
//! They only read.

use std::fmt::Write;

use anyhow::{Result, anyhow, bail};
use loxone_config::{LoxoneDoc, Project};
use serde::Deserialize;
use serde_json::Value;

use super::super::{history, save};
use super::tools::{Answer, Turn, answer, args, text};
use crate::hardware::{self, HwStatus};

/// Lines of the log, unless the model asks for more.
const LOG_LINES: usize = 80;
const MAX_LOG_LINES: usize = 300;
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
    let out = if shown.is_empty() {
        "No line of the log fits.".to_string()
    } else {
        format!(
            "The last {} of {} lines, oldest first:\n{}",
            shown.len(),
            lines.len(),
            shown.join("\n")
        )
    };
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
    let outside = app.outside.lock().unwrap().clone();
    if let Some(checked) = outside.checked {
        let when = local(checked, "%a %Y-%m-%d %H:%M");
        if !outside.app.is_empty() {
            let _ = writeln!(out, "\nChanged in the Loxone app, as of {when}:");
            for c in &outside.app {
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
                let _ = writeln!(out, "- {l}");
            }
        }
    }
    let step = match &control {
        Some(c) => format!("Looked at the changes of {}", text(&c["name"])),
        None => "Looked at the changes".to_string(),
    };
    answer(step, t.safe(&out))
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
        lines.extend(list(&g["lines"]).map(|l| format!("{}: {}", text(&g["title"]), text(l))));
    }
    lines.extend(list(&c["other"]).map(|l| text(l).to_string()));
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
    // the older statistics keep a file per month
    let monthly = loxone_client::statv2::groups(&stats).is_empty();
    let (read_day, month) = match (&day, monthly) {
        (Some(d), true) => (None, Some(d.chars().take(7).collect())),
        _ => (day.clone(), month),
    };
    let mut s = t.miniserver(move |lox| {
        crate::inventory::read_statistics(
            lox,
            &uuid,
            Some(&stats),
            read_day.as_deref(),
            month.as_deref(),
        )
    })?;
    if let (Some(d), true) = (&day, monthly) {
        s.entries.retain(|e| e.timestamp.starts_with(d.as_str()));
    }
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

// ── Helpers ───────────────────────────────────────────────────────────────────

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn local(ts: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|t| t.with_timezone(&chrono::Local).format(format).to_string())
        .unwrap_or_default()
}
