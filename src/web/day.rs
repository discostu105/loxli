//! A blind's day: the times of day at which the program opens or closes it,
//! and what moves it without a fixed time.
//!
//! A time counts when a daily pulse or a schedule is connected straight to an
//! input that opens or closes the blind, or to one of a central block that
//! passes it on. Everything else is named, not drawn.

use std::collections::{BTreeSet, HashMap};

use anyhow::{Context, Result, bail};
use loxone_config::LoxoneDoc;
use loxone_config::connectors::choice_values;
use loxone_config::doc::{ObjectSummary, ports};
use loxone_config::form::Content;
use serde::{Deserialize, Serialize};

use super::devices;
use super::parts::Parts;
use super::rules::{self, Line};
use super::settings::{self, SettingEdit};
use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;

#[derive(Debug, Default, Serialize)]
pub struct View {
    pub editable: bool,
    pub moves: Vec<Move>,
    pub others: Vec<Other>,
    /// Sunrise and sunset today, as Unix seconds. `None`: the program does
    /// not say where the house is
    pub sun: Option<(i64, i64)>,
}

/// The blind moves at a time of day.
#[derive(Debug, Serialize)]
pub struct Move {
    /// Minutes since midnight; `None` for a pulse that follows the sun
    pub at: Option<u16>,
    /// `sunrise` or `sunset`
    pub sun: Option<&'static str>,
    /// `open`, `close` or `shade`
    pub does: &'static str,
    /// The days of the schedule's line; empty for every day
    pub days: Vec<String>,
    /// The timer or pulse
    pub by: String,
    pub uuid: String,
    /// The central block in between
    pub via: Option<String>,
    /// What else moves with it
    pub also: Vec<String>,
    /// How to change the time. `None`: not from here
    pub edit: Option<Edit>,
    /// The earliest and the latest time it can move to
    pub min: u16,
    pub max: u16,
}

/// Which time to change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Edit {
    Pulse {
        uuid: String,
    },
    /// The start or the end of a time of a schedule
    Schedule {
        id: String,
        line: usize,
        time: usize,
        end: bool,
    },
}

/// Something that moves the blind without a time of day that loxli can tell.
#[derive(Debug, Serialize)]
pub struct Other {
    /// `sun` for the sun automatic, `rule`, `timer`, `pulse` or `input`
    pub kind: &'static str,
    pub uuid: String,
    pub name: String,
    /// The blind's input
    pub key: Option<String>,
    /// There is logic in between
    pub logic: bool,
}

/// What a pulse at an input does to the blind.
fn does(input: &str) -> Option<&'static str> {
    Some(match input {
        "EndUp" => "open",
        "EndDown" => "close",
        "Shade" => "shade",
        _ => return None,
    })
}

/// Inputs that move a blind, or start what moves it.
const MOVING: &[&str] = &[
    "InputTrigger",
    "InputTriggerUp",
    "InputTriggerDown",
    "EndUp",
    "EndDown",
    "Shade",
    "ManualPosition",
    "ManualLamelle",
    "Gesture",
    "Safety",
    "Window",
];
const SUN_AUTOMATIC: &[&str] = &["AutoShade", "ReactAutoShade"];

/// When a pulse fires: a time of day, or with the sun.
enum Fires {
    At(u16),
    Sun(&'static str),
}

fn fires(doc: &LoxoneDoc, pulse: &ObjectSummary) -> Option<Fires> {
    let el = doc.element_at(&pulse.path)?;
    // an offset to the sun, in a format nobody documented
    if el.attr("AutP").is_some() {
        return None;
    }
    let kind = choice_values("PulseAt", "Pulse")?
        .iter()
        .find(|(_, code)| *code == el.attr("Typ").unwrap_or("0"))?
        .0;
    match kind {
        "time" => {
            let sec = el.attr("Sec")?.parse::<f64>().ok()?;
            (0.0..86_400.0)
                .contains(&sec)
                .then_some(Fires::At((sec / 60.0) as u16))
        }
        "sunrise" => Some(Fires::Sun("sunrise")),
        "sunset" => Some(Fires::Sun("sunset")),
        _ => None,
    }
}

/// A timer's output switches at a time of a schedule.
struct Edge {
    at: u16,
    line: usize,
    time: usize,
    /// How far the time can move
    within: (u16, u16),
}

/// The times at which a timer's output switches on (or off, for `Qoff`).
/// `None`: not times of day alone.
fn edges(lines: &[Line], output: &str) -> Option<Vec<Edge>> {
    let spans = || lines.iter().flat_map(|l| &l.times);
    if spans().any(|t| t.value.is_some() || t.activate) {
        return None;
    }
    let off = output == "Qoff";
    // a time until midnight goes on into the next day's
    let through = spans().any(|t| t.to == 24 * 60);
    let mut out = Vec::new();
    for (l, line) in lines.iter().enumerate() {
        for (t, span) in line.times.iter().enumerate() {
            let at = if off { span.to } else { span.from };
            // the output stays as it is where one time follows another
            let joined = (line.times.iter()).any(|o| at == if off { o.from } else { o.to });
            if at == 24 * 60 || (at == 0 && through) || joined {
                continue;
            }
            out.push(Edge {
                at,
                line: l,
                time: t,
                // a time ends after it starts
                within: match off {
                    true => (span.from + 1, 24 * 60),
                    false => (0, span.to - 1),
                },
            });
        }
    }
    Some(out)
}

/// The day of a blind. `uuid` is the blind's block.
pub fn view(
    doc: &LoxoneDoc,
    source: Option<(&Workspace, &Compiled)>,
    uuid: &str,
    names: &HashMap<String, String>,
) -> Result<View> {
    let objects: HashMap<String, ObjectSummary> = (doc.objects().into_iter())
        .map(|o| (o.uuid.clone(), o))
        .collect();
    if objects
        .get(uuid)
        .is_none_or(|o| o.block_type != "AutoJalousie")
    {
        return Ok(View::default());
    }
    let logic = Logic::parse(&doc.to_bytes())?;
    let parts = source
        .map(|(ws, c)| Parts::new(ws, c, &logic))
        .transpose()?;
    let wires = devices::wires(&logic);
    let name = |u: &str| names.get(u).cloned().unwrap_or(logic.label(u));
    let attr = |u: &str, a: &str| {
        let el = doc.element_at(&objects.get(u)?.path)?;
        el.attr(a).map(str::to_string)
    };
    let members = |central: &str| -> Vec<String> {
        (attr(central, "rec").unwrap_or_default().split(','))
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .collect()
    };
    // the blind, and the central blocks that pass their commands on to it
    let mut targets = vec![uuid.to_string()];
    targets.extend(
        objects
            .values()
            .filter(|o| o.block_type == "CentralShade")
            .filter(|o| {
                members(&o.uuid)
                    .iter()
                    .any(|m| m.eq_ignore_ascii_case(uuid))
            })
            .map(|o| o.uuid.clone()),
    );
    targets[1..].sort();
    let inverted = |target: &str, key: &str| {
        (objects.get(target))
            .and_then(|o| doc.element_at(&o.path))
            .is_some_and(|el| ports(el).iter().any(|p| p.key == key && p.inv))
    };
    // what else a timer or pulse moves
    let also = |from: &str, central: Option<&str>| -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        let mut add = |u: &str| {
            let n = name(u);
            if !u.eq_ignore_ascii_case(uuid) && !all.contains(&n) {
                all.push(n);
            }
        };
        for e in devices::effects(&logic, &wires, names, from) {
            if Some(e.block.uuid.as_str()) != central {
                add(&e.block.uuid);
            }
        }
        for m in central.map(members).unwrap_or_default() {
            add(&m);
        }
        all
    };

    let mut moves = Vec::new();
    let mut drawn: BTreeSet<(&str, &str, &str)> = BTreeSet::new();
    for target in &targets {
        let central = (target != uuid).then_some(target.as_str());
        for [from, output, _, input] in wires.iter().filter(|w| w[2] == *target) {
            let (Some(does), Some(by)) = (does(input), objects.get(from)) else {
                continue;
            };
            // something else has a say in the pulse or the timer, or turns it around
            if inverted(target, input) || wires.iter().any(|w| w[2] == *from) {
                continue;
            }
            let mut add = |at, sun, days: &[String], edit: Option<(Edit, (u16, u16))>| {
                let (edit, within) = edit.filter(|_| parts.is_some()).unzip();
                let (min, max) = within.unwrap_or_default();
                moves.push(Move {
                    at,
                    sun,
                    does,
                    days: days.to_vec(),
                    by: name(from),
                    uuid: from.clone(),
                    via: central.map(name),
                    also: also(from, central),
                    edit,
                    min,
                    max,
                });
            };
            match (by.block_type.as_str(), output.as_str()) {
                ("PulseAt", "Q") => match fires(doc, by) {
                    Some(Fires::At(at)) => {
                        let edit = Edit::Pulse { uuid: from.clone() };
                        add(Some(at), None, &[], Some((edit, (0, 24 * 60 - 1))));
                    }
                    Some(Fires::Sun(what)) => add(None, Some(what), &[], None),
                    None => continue,
                },
                ("DayTimer", "AQ" | "Qon" | "Qoff") => {
                    let Some((id, lines)) =
                        parts.as_ref().and_then(|p| rules::schedule_of(p, from))
                    else {
                        continue;
                    };
                    let Some(edges) = edges(&lines, output) else {
                        continue;
                    };
                    for e in edges {
                        let edit = Edit::Schedule {
                            id: id.clone(),
                            line: e.line,
                            time: e.time,
                            end: output == "Qoff",
                        };
                        add(
                            Some(e.at),
                            None,
                            &lines[e.line].days,
                            Some((edit, e.within)),
                        );
                    }
                }
                _ => continue,
            }
            drawn.insert((from, target, input));
        }
    }
    moves.sort_by_key(|m| (m.at.is_none(), m.at, m.by.clone()));

    let mut others: Vec<Other> = Vec::new();
    let mut add = |o: Other| {
        if !others.iter().any(|x| x.uuid == o.uuid && x.kind == o.kind) {
            others.push(o);
        }
    };
    // a pulse or a timer that is not drawn: by its own name, not by what holds it back
    for target in &targets {
        for [from, _, _, input] in wires.iter().filter(|w| w[2] == *target) {
            let kind = match objects.get(from).map(|o| o.block_type.as_str()) {
                Some("PulseAt") => "pulse",
                Some("DayTimer") => "timer",
                _ => continue,
            };
            let shown = drawn.contains(&(from.as_str(), target.as_str(), input.as_str()));
            if !shown && MOVING.contains(&input.as_str()) {
                add(Other {
                    kind,
                    uuid: from.clone(),
                    name: name(from),
                    key: Some(input.clone()),
                    logic: false,
                });
            }
        }
    }
    for target in &targets {
        for e in devices::sources(&logic, &wires, names, target) {
            if SUN_AUTOMATIC.contains(&e.key.as_str()) {
                add(Other {
                    kind: "sun",
                    uuid: uuid.to_string(),
                    name: "The sun automatic".into(),
                    key: None,
                    logic: false,
                });
                continue;
            }
            let from = e.block.uuid.as_str();
            let shown = !e.logic && drawn.contains(&(from, target.as_str(), e.key.as_str()));
            if shown || !MOVING.contains(&e.key.as_str()) || targets.iter().any(|t| t == from) {
                continue;
            }
            add(Other {
                kind: match e.block.typ.as_str() {
                    "PulseAt" => "pulse",
                    "DayTimer" => "timer",
                    _ => "input",
                },
                uuid: from.to_string(),
                name: name(from),
                key: Some(e.key.clone()),
                logic: e.logic,
            });
        }
    }
    let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
    for (rule, title) in rules::acting_on(doc, &targets) {
        add(Other {
            kind: "rule",
            uuid: rule,
            name: title,
            key: None,
            logic: false,
        });
    }
    Ok(View {
        editable: parts.is_some(),
        moves,
        others,
        sun: None,
    })
}

/// Move one of the blind's times to `at`, minutes since midnight.
pub fn edit(ws: &mut Workspace, c: &Compiled, uuid: &str, edit: &Edit, at: u16) -> Result<()> {
    let v = view(&c.doc, Some((ws, c)), uuid, &HashMap::new())?;
    let Some(m) = v.moves.iter().find(|m| m.edit.as_ref() == Some(edit)) else {
        bail!("This blind has no such time any more. Load the page again.");
    };
    // midnight ends a time of a schedule
    let at = match edit {
        Edit::Schedule { end: true, .. } if at == 0 => 24 * 60,
        _ => at,
    };
    if at < m.min || at > m.max {
        let clock = |m: u16| format!("{:02}:{:02}", m / 60, m % 60);
        bail!(
            "This time can be from {} to {}.",
            clock(m.min),
            clock(m.max)
        );
    }
    match edit {
        Edit::Pulse { uuid: pulse } => {
            let edit = SettingEdit {
                key: "At".into(),
                value: Content::Number(f64::from(at)),
                all: false,
            };
            settings::edit(ws, c, pulse, &[edit])
        }
        Edit::Schedule {
            id,
            line,
            time,
            end,
        } => {
            let logic = Logic::parse(&c.doc.to_bytes())?;
            let mut lines = rules::schedule(&Parts::new(ws, c, &logic)?, id)
                .context("The source does not have this schedule")?;
            let span = (lines.get_mut(*line))
                .and_then(|l| l.times.get_mut(*time))
                .context("The schedule has no such time")?;
            match end {
                true => span.to = at,
                false => span.from = at,
            }
            rules::edit_schedule(ws, c, id, &lines)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::rules::Span;

    fn line(days: &str, times: &[(u16, u16)]) -> Line {
        Line {
            days: vec![days.into()],
            times: (times.iter())
                .map(|&(from, to)| Span {
                    from,
                    to,
                    value: None,
                    activate: false,
                })
                .collect(),
        }
    }

    fn times(lines: &[Line], output: &str) -> Vec<(u16, (u16, u16))> {
        (edges(lines, output).unwrap().iter())
            .map(|e| (e.at, e.within))
            .collect()
    }

    #[test]
    fn a_timer_moves_the_blind_when_it_switches() {
        let day = [line("daily", &[(360, 480), (1200, 1320)])];
        // on at the start of a time, which stays before its end
        assert_eq!(times(&day, "AQ"), [(360, (0, 479)), (1200, (0, 1319))]);
        assert_eq!(times(&day, "Qon"), times(&day, "AQ"));
        // off at its end, after its start
        assert_eq!(
            times(&day, "Qoff"),
            [(480, (361, 1440)), (1320, (1201, 1440))]
        );
    }

    #[test]
    fn no_edge_where_the_output_stays() {
        // one time follows another
        let joined = [line("daily", &[(360, 480), (480, 600)])];
        assert_eq!(times(&joined, "AQ"), [(360, (0, 479))]);
        assert_eq!(times(&joined, "Qoff"), [(600, (481, 1440))]);
        // on over midnight
        let night = [line("daily", &[(0, 360), (1320, 1440)])];
        assert_eq!(times(&night, "AQ"), [(1320, (0, 1439))]);
        assert_eq!(times(&night, "Qoff"), [(360, (1, 1440))]);
    }

    #[test]
    fn values_are_not_times_of_day() {
        let mut analog = [line("daily", &[(360, 480)])];
        analog[0].times[0].value = Some("21".into());
        assert!(edges(&analog, "AQ").is_none());
    }
}
