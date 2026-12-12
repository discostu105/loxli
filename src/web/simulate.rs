//! What a change does over a day. The program before and after it runs in
//! the simulator of Lox Logic, with the same things happening: a week by the
//! clock with nobody home, and a press of each key or a report of each sensor
//! behind the change. Shown is where the two part.
//!
//! Nothing here is guessed: what the simulator has no model for is named
//! instead of shown.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};

use loxone_config::LoxoneDoc;
use loxone_config::doc::ports;
use loxone_config::sim::Simulator;
use loxone_config::xml::{Element, Node};
use serde::Serialize;

/// Seconds a cycle takes while only the clock runs. Timers end up to this
/// much late.
const COARSE: i64 = 10;
/// Cycles per second while something is pressed: an eighth is exact in
/// binary, so the clock does not drift.
const FINE: i64 = 8;
const DAY: i64 = 86_400;
/// Days by the clock, after one that only brings the program into its stride.
const DAYS: i64 = 7;
/// When keys are pressed and sensors report, in seconds after midnight.
const PROBE_AT: i64 = 20 * 3600;
/// How long a key is held, in cycles: a short click.
const PRESS: i64 = 2;
/// How long a sensor reports.
const REPORT_SECS: i64 = 60;
/// Fine cycles after it, for what waits for a second click.
const SETTLE_SECS: i64 = 3;
/// What a picture shows before the key is pressed.
const BEFORE: i64 = 3600;
const MAX_PROBES: usize = 8;
const MAX_THINGS: usize = 24;

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Day {
    /// The first simulated day, `2026-12-12`
    pub date: String,
    /// Where the house does something else than before
    pub cases: Vec<Case>,
    /// What was tried, also where nothing differs
    pub tried: Vec<String>,
    /// What is not part of it
    pub unknown: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Case {
    pub title: String,
    /// Where the pictures begin, in seconds after midnight
    pub from: i64,
    /// The press or report, in seconds after `from`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<i64>,
    pub things: Vec<Thing>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Thing {
    pub uuid: String,
    pub title: String,
    pub was: Line,
    pub now: Line,
}

/// A day of one thing, in words and as a picture.
#[derive(Debug, Serialize, PartialEq)]
pub struct Line {
    pub said: String,
    pub spans: Vec<Span>,
}

/// When something is on, in seconds after the picture begins.
#[derive(Debug, Serialize, PartialEq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
    /// How much: 1 is on or closed
    pub level: f64,
}

pub struct Asked<'a> {
    pub was: &'a LoxoneDoc,
    pub now: &'a LoxoneDoc,
    /// The app's names of the controls
    pub names: &'a HashMap<String, String>,
    /// The keys of wall switches, with their names
    pub keys: &'a HashMap<String, String>,
    /// Rules that differ, by title
    pub rules: Vec<String>,
    /// The first day, in days since 1970
    pub day: i64,
}

// ── What is watched ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// The mood of a light, by its ID
    Mood,
    /// A blind's position, taken when it rests
    Blind,
    OnOff,
}

/// The output that says what a control does, for the types the simulator
/// has a model for.
fn channel(block_type: &str) -> Option<(&'static str, Kind)> {
    Some(match block_type {
        "LightController2" => ("Scene", Kind::Mood),
        "AutoJalousie" => ("OutputPos", Kind::Blind),
        "DayTimer" => ("AQ", Kind::OnOff),
        "PushButton" | "PButtonT" | "Switch2Button" | "Monoflop" | "OnDelay" | "OffDelay"
        | "OnOffDelay" | "SRFlipFlop" | "WipingRelay" => ("Q", Kind::OnOff),
        _ => return None,
    })
}

/// Sources that are on or off: keys, motion sensors, contacts.
const DIGITAL: &[&str] = &[
    "DigitalIn",
    "EIBsensor",
    "Lox1wiresensor",
    "Lox485sensor",
    "LoxAIRsensor",
    "LoxIRsensor",
    "ModbusSensor",
    "TreeSensor",
];

struct Object<'a> {
    el: &'a Element,
    block_type: String,
    title: Option<String>,
    /// Of everything it says itself, without the objects inside it
    own: u64,
}

fn own(el: &Element, h: &mut impl Hasher) {
    el.name.hash(h);
    for a in &el.attrs {
        (&a.name, &a.value).hash(h);
    }
    for n in &el.children {
        match n {
            Node::Element(c) if c.name == "C" && c.attr("U").is_some() => {}
            Node::Element(c) => own(c, h),
            Node::Text(t) => t.trim().hash(h),
        }
    }
}

fn objects(doc: &LoxoneDoc) -> HashMap<String, Object<'_>> {
    doc.objects()
        .into_iter()
        .filter_map(|o| {
            let el = doc.element_at(&o.path)?;
            let mut h = std::hash::DefaultHasher::new();
            own(el, &mut h);
            let object = Object {
                el,
                block_type: o.block_type,
                title: o.title,
                own: h.finish(),
            };
            Some((o.uuid, object))
        })
        .collect()
}

/// One program, and what the simulator makes of it before anything runs.
struct Side<'a> {
    objects: HashMap<String, Object<'a>>,
    sim: Simulator,
}

impl<'a> Side<'a> {
    fn new(doc: &'a LoxoneDoc) -> Side<'a> {
        Side {
            objects: objects(doc),
            sim: Simulator::new(doc),
        }
    }

    /// The objects the ports depend on, themselves included.
    fn cone(&self, ports: &[String]) -> HashSet<String> {
        (self.sim.upstream(ports).iter())
            .filter_map(|p| self.sim.port_owner(p))
            .map(|(uuid, ..)| uuid.to_string())
            .collect()
    }

    fn ports_of(&self, uuid: &str) -> Vec<String> {
        (self.objects.get(uuid))
            .map(|o| ports(o.el).into_iter().map(|p| p.uuid).collect())
            .unwrap_or_default()
    }
}

/// A control that is followed.
struct Watch {
    uuid: String,
    title: String,
    kind: Kind,
    /// Its output in the program before and after, where it has one
    port: [Option<String>; 2],
    /// A blind's outputs for moving up and down
    moving: [Vec<String>; 2],
    /// The names of a light's moods by the ID its output shows
    moods: [HashMap<i64, String>; 2],
}

/// What output M shows for a mood, as the simulator does: 99 for the mood
/// `SID="777"`, 98 for the alarm clock's, else the SID.
fn moods(el: &Element) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    for list in el.child_elements().filter(|c| c.name == "LightscenesC") {
        for m in list.child_elements().filter(|c| c.name == "LightsceneC") {
            let (Some(name), Some(sid)) = (m.attr_decoded("Name"), m.attr("SID")) else {
                continue;
            };
            let id = match sid {
                "777" => 99,
                "776" => 98,
                s => s.parse().unwrap_or(0),
            };
            if id > 0 {
                out.insert(id, name.into_owned());
            }
        }
    }
    out
}

/// Something that happens to the house.
struct Probe {
    uuid: String,
    name: String,
    key: bool,
    /// Its outputs, before and after
    ports: [Vec<String>; 2],
}

// ── Running ───────────────────────────────────────────────────────────────────

/// A value over time: where it starts, and each change, in seconds after the
/// first day's midnight.
type Series = Vec<(i64, f64)>;

#[derive(Clone)]
struct Recorder<'a> {
    watch: &'a [Watch],
    side: usize,
    series: Vec<Series>,
    /// Since when a blind moves
    since: Vec<Option<i64>>,
}

impl<'a> Recorder<'a> {
    fn new(watch: &'a [Watch], side: usize) -> Recorder<'a> {
        Recorder {
            watch,
            side,
            series: vec![Vec::new(); watch.len()],
            since: vec![None; watch.len()],
        }
    }

    /// Take the values at `t`, in eighths of a second.
    fn take(&mut self, sim: &Simulator, t: i64) {
        let secs = t.div_euclid(FINE);
        for (i, w) in self.watch.iter().enumerate() {
            let Some(port) = &w.port[self.side] else {
                continue;
            };
            let mut v = sim.read(port);
            let mut at = secs;
            if w.kind == Kind::Blind {
                // whole percent: a blind that ran up is open, not at 0.001
                v = (v * 100.0).round() / 100.0;
                // a blind says where it is going when it gets there
                if w.moving[self.side].iter().any(|p| sim.read(p) != 0.0) {
                    self.since[i].get_or_insert(secs);
                    if !self.series[i].is_empty() {
                        continue;
                    }
                } else if let Some(began) = self.since[i].take() {
                    at = began;
                }
            }
            if self.series[i].last().is_none_or(|(_, last)| *last != v) {
                self.series[i].push((at, v));
            }
        }
    }
}

/// What a run of one program gave.
struct Run {
    /// By the clock, per watch, from the first day's midnight
    base: Vec<Series>,
    /// Per probe and watch, from the probe
    probes: Vec<Vec<Series>>,
    /// Watches whose logic stopped by the clock alone
    stopped: Vec<Option<Stop>>,
    /// The same per probe
    probes_stopped: Vec<Vec<Option<Stop>>>,
}

/// Why the simulator does not go on.
#[derive(Clone)]
struct Stop {
    /// The block it has no model for: its UUID and name
    by: Option<(String, String)>,
    why: String,
}

/// What keeps a port from being simulated, if anything does.
fn stop(sim: &Simulator, port: &str) -> Option<Stop> {
    let whole = sim.check(port).err()?;
    Some(match sim.blocker(port) {
        Some(b) => Stop {
            by: Some((b.uuid, b.title.unwrap_or(b.block_type))),
            why: b.why,
        },
        None => Stop {
            by: None,
            why: whole,
        },
    })
}

/// A stop in words.
fn untold(w: &Watch, stop: &Stop) -> String {
    // the simulator writes for a terminal, with names of ports in backticks
    let why = stop.why.trim_end_matches('.').replace('`', "");
    match &stop.by {
        Some((u, by)) if *u != w.uuid => format!(
            "{} depends on {by}, which is not simulated: {why}.",
            w.title
        ),
        _ => format!("{} is not simulated: {why}.", w.title),
    }
}

fn date(day: i64) -> String {
    chrono::DateTime::from_timestamp(day * DAY, 0)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn stopped(sim: &Simulator, watch: &[Watch], side: usize) -> Vec<Option<Stop>> {
    (watch.iter())
        .map(|w| stop(sim, w.port[side].as_ref()?))
        .collect()
}

fn run(mut sim: Simulator, watch: &[Watch], probes: &[Probe], side: usize, day: i64) -> Run {
    let ports: Vec<String> = (watch.iter())
        .flat_map(|w| w.port[side].iter().chain(&w.moving[side]).cloned())
        .collect();
    sim.focus(&ports);
    // the day before: what a schedule switched on yesterday is on at midnight
    let _ = sim.set_clock(&format!("{} 00:00", date(day - 1)));
    let mut out = Run {
        base: Vec::new(),
        probes: Vec::new(),
        stopped: Vec::new(),
        probes_stopped: Vec::new(),
    };
    let mut rec = Recorder::new(watch, side);
    let mut t = -DAY * FINE;
    while t < DAYS * DAY * FINE {
        sim.tick(COARSE as f64);
        t += COARSE * FINE;
        if t >= 0 {
            rec.take(&sim, t);
        }
        if t == PROBE_AT * FINE {
            for p in probes {
                let (series, sim) = probe(sim.clone(), rec.clone(), &p.ports[side], p.key, t);
                out.probes_stopped.push(stopped(&sim, watch, side));
                out.probes.push(series);
            }
        }
    }
    out.stopped = stopped(&sim, watch, side);
    out.base = rec.series;
    out
}

/// The day after something was on for a moment. `rec` has what was until then.
fn probe(
    mut sim: Simulator,
    mut rec: Recorder,
    ports: &[String],
    key: bool,
    mut t: i64,
) -> (Vec<Series>, Simulator) {
    let end = t + (DAY - BEFORE) * FINE;
    let held = if key { PRESS } else { REPORT_SECS * FINE };
    for (cycles, value) in [(held, 1.0), (SETTLE_SECS * FINE, 0.0)] {
        for p in ports {
            sim.set(p, value);
        }
        for _ in 0..cycles {
            sim.tick(1.0 / FINE as f64);
            t += 1;
            rec.take(&sim, t);
        }
    }
    // back onto the cycles of the clock
    while t % (COARSE * FINE) != 0 {
        sim.tick(1.0 / FINE as f64);
        t += 1;
        rec.take(&sim, t);
    }
    while t < end {
        sim.tick(COARSE as f64);
        t += COARSE * FINE;
        rec.take(&sim, t);
    }
    (rec.series, sim)
}

// ── Words ─────────────────────────────────────────────────────────────────────

fn clock(secs: i64) -> String {
    let m = secs.rem_euclid(DAY) / 60;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The part of a series inside `[from, to)`, with times from `from`.
fn window(s: &Series, from: i64, to: i64) -> Series {
    let mut out: Series = Vec::new();
    let start = s
        .iter()
        .rev()
        .find(|(t, _)| *t <= from)
        .map_or(0.0, |x| x.1);
    out.push((0, start));
    for &(t, v) in s.iter().filter(|(t, _)| *t > from && *t < to) {
        if out.last().is_some_and(|l| l.1 != v) {
            out.push((t - from, v));
        }
    }
    out
}

/// The stretches of a windowed series with a value other than 0.
fn stretches(s: &Series, len: i64) -> Vec<(i64, i64, f64)> {
    let mut out = Vec::new();
    for (i, &(t, v)) in s.iter().enumerate() {
        let to = s.get(i + 1).map_or(len, |n| n.0);
        if v != 0.0 {
            out.push((t, to, v));
        }
    }
    out
}

fn percent(v: f64) -> String {
    format!("{} %", (v * 100.0).round())
}

/// A windowed series in words. `from` is where the window begins on the clock.
fn said(w: &Watch, side: usize, s: &Series, from: i64, len: i64) -> String {
    if w.port[side].is_none() {
        return "not there".into();
    }
    if w.kind == Kind::Blind {
        let rest = |v: f64| match v {
            v if v <= 0.0 => "open".to_string(),
            v if v >= 1.0 => "closed".to_string(),
            v => format!("at {}", percent(v)),
        };
        if s.len() == 1 {
            return format!("stays {}", rest(s[0].1));
        }
        let moves: Vec<String> = (s.iter().skip(1))
            .map(|&(t, v)| {
                let does = match v {
                    v if v <= 0.0 => "opens".to_string(),
                    v if v >= 1.0 => "closes".to_string(),
                    v => format!("goes to {}", percent(v)),
                };
                format!("{does} at {}", clock(from + t))
            })
            .collect();
        return list(moves);
    }
    let on = stretches(s, len);
    if on.is_empty() {
        return "stays off".into();
    }
    let mut last = String::new();
    let parts: Vec<String> = on
        .iter()
        .map(|&(a, b, v)| {
            let what = match w.kind {
                Kind::Mood if v == -3.0 => "several moods".to_string(),
                Kind::Mood => (w.moods[side].get(&(v as i64)).cloned()).unwrap_or("on".into()),
                _ if v == 1.0 => "on".to_string(),
                _ => format!("{v}"),
            };
            let when = match (a == 0, b == len) {
                (true, true) => "all the time".to_string(),
                (_, true) => format!("from {}", clock(from + a)),
                _ => format!("{}–{}", clock(from + a), clock(from + b)),
            };
            // "on 06:00–07:30, 17:00–22:30"
            if std::mem::replace(&mut last, what.clone()) == what {
                when
            } else {
                format!("{what} {when}")
            }
        })
        .collect();
    list(parts)
}

/// Up to four parts, then how many more.
fn list(mut parts: Vec<String>) -> String {
    let more = parts.len().saturating_sub(4);
    parts.truncate(4);
    let mut text = parts.join(", ");
    if more > 0 {
        text += &format!(" and {more} more");
    }
    text
}

fn line(w: &Watch, side: usize, s: &Series, from: i64, len: i64) -> Line {
    let level = |v: f64| match w.kind {
        Kind::Blind => v.clamp(0.0, 1.0),
        _ => 1.0,
    };
    Line {
        said: said(w, side, s, from, len),
        spans: stretches(s, len)
            .into_iter()
            .map(|(from, to, v)| Span {
                from,
                to,
                level: level(v),
            })
            .collect(),
    }
}

const WEEK: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The weekday of a day since 1970, Monday 0.
fn weekday(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

/// Weekdays in words: "Every day", "Monday to Friday", "Saturday and Sunday".
fn days(set: &BTreeSet<usize>) -> String {
    let all: Vec<usize> = set.iter().copied().collect();
    let run = all.windows(2).all(|w| w[1] == w[0] + 1);
    match all[..] {
        [] => String::new(),
        _ if all.len() == 7 => "Every day".into(),
        [one] => WEEK[one].into(),
        [a, b] => format!("{} and {}", WEEK[a], WEEK[b]),
        [a, .., b] if run => format!("{} to {}", WEEK[a], WEEK[b]),
        _ => {
            let names: Vec<&str> = all.iter().map(|d| WEEK[*d]).collect();
            names.join(", ")
        }
    }
}

// ── The whole ─────────────────────────────────────────────────────────────────

pub fn simulate(a: &Asked) -> Day {
    let sides = [Side::new(a.was), Side::new(a.now)];
    let mut day = Day {
        date: date(a.day),
        unknown: (a.rules.iter())
            .map(|r| format!("{r} is a rule, and rules are not simulated."))
            .collect(),
        ..Day::default()
    };
    let changed: HashSet<&String> = (sides[0].objects.keys())
        .chain(sides[1].objects.keys())
        .filter(|u| {
            let own = |s: &Side| s.objects.get(*u).map(|o| o.own);
            own(&sides[0]) != own(&sides[1])
        })
        .collect();

    // the controls that depend on something that changed
    let mut watch = Vec::new();
    let mut reached: HashSet<String> = HashSet::new();
    let mut names: Vec<(&String, &String)> = a.names.iter().collect();
    names.sort_by_key(|(uuid, name)| (name.to_lowercase(), *uuid));
    for (uuid, name) in names {
        let Some(o) = sides[1].objects.get(uuid).or(sides[0].objects.get(uuid)) else {
            continue;
        };
        let Some((key, kind)) = channel(&o.block_type) else {
            continue;
        };
        let port = [0, 1].map(|s| sides[s].sim.port(uuid, key).ok());
        let cone: HashSet<String> = [0, 1]
            .iter()
            .flat_map(|&s| sides[s].cone(port[s].as_slice()))
            .collect();
        if !cone.iter().any(|u| changed.contains(u)) {
            continue;
        }
        if watch.len() == MAX_THINGS {
            day.unknown
                .push("More things change than one simulation follows.".into());
            break;
        }
        reached.insert(uuid.clone());
        reached.extend(cone);
        let moving = |s: usize| -> Vec<String> {
            let keys = ["OutputUp", "OutputDown"];
            let ports = keys.iter().filter_map(|k| sides[s].sim.port(uuid, k).ok());
            if kind == Kind::Blind {
                ports.collect()
            } else {
                Vec::new()
            }
        };
        let moods = |s: usize| sides[s].objects.get(uuid).map(|o| moods(o.el));
        let w = Watch {
            uuid: uuid.clone(),
            title: name.clone(),
            kind,
            moving: [moving(0), moving(1)],
            moods: [moods(0).unwrap_or_default(), moods(1).unwrap_or_default()],
            port,
        };
        let stops = |s: usize| stop(&sides[s].sim, w.port[s].as_ref()?);
        match stops(0).or_else(|| stops(1)) {
            Some(by) => day.unknown.push(untold(&w, &by)),
            None => watch.push(w),
        }
    }

    // what changed and nothing followed depends on
    let mut beside: Vec<String> = changed
        .iter()
        .filter(|u| !reached.contains(**u))
        .filter_map(|u| sides[1].objects.get(*u).or(sides[0].objects.get(*u)))
        .filter(|o| o.el.child_elements().any(|c| c.name == "Co"))
        .filter_map(|o| o.title.clone())
        .filter(|t| !a.rules.contains(t))
        .collect();
    beside.sort();
    beside.dedup();
    if !beside.is_empty() {
        let more = beside.len().saturating_sub(5);
        beside.truncate(5);
        let and = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        day.unknown.push(format!(
            "Not part of it: {}{and}. Nothing the simulation follows depends on them.",
            beside.join(", ")
        ));
    }
    if watch.is_empty() {
        return day;
    }

    // keys and sensors behind the change come first
    let mut probes: Vec<(bool, Probe)> = Vec::new();
    let mut seen = HashSet::new();
    for w in &watch {
        for s in [0, 1] {
            let cone = sides[s].cone(w.port[s].as_slice());
            let near: HashSet<String> = (cone.iter())
                .filter(|u| changed.contains(u))
                .flat_map(|u| sides[s].cone(&sides[s].ports_of(u)))
                .collect();
            for u in cone {
                let Some(o) = sides[s].objects.get(&u) else {
                    continue;
                };
                if !DIGITAL.contains(&o.block_type.as_str()) || !seen.insert(u.clone()) {
                    continue;
                }
                let name = (a.keys.get(&u).cloned())
                    .or(o.title.clone())
                    .unwrap_or("A sensor".into());
                let probe = Probe {
                    key: a.keys.contains_key(&u),
                    ports: [sides[0].ports_of(&u), sides[1].ports_of(&u)],
                    uuid: u.clone(),
                    name,
                };
                probes.push((near.contains(&u), probe));
            }
        }
    }
    probes.sort_by_key(|(near, p)| (!near, p.name.to_lowercase(), p.uuid.clone()));
    let left = probes.len().saturating_sub(MAX_PROBES);
    let probes: Vec<Probe> = probes.into_iter().take(MAX_PROBES).map(|p| p.1).collect();

    let [was, now] = sides;
    let runs = [
        run(was.sim, &watch, &probes, 0, a.day),
        run(now.sim, &watch, &probes, 1, a.day),
    ];
    // what stopped on the way is not shown at all
    let mut ok = vec![true; watch.len()];
    for (i, w) in watch.iter().enumerate() {
        if let Some(by) = runs.iter().find_map(|r| r.stopped[i].as_ref()) {
            ok[i] = false;
            day.unknown.push(untold(w, by));
        }
    }

    // by the clock: days on which the same differs go together
    let mut by_days: BTreeMap<Vec<(usize, Bits, Bits)>, BTreeSet<usize>> = BTreeMap::new();
    for d in 0..DAYS {
        let differs: Vec<(usize, Bits, Bits)> = (0..watch.len())
            .filter(|i| ok[*i])
            .map(|i| {
                let of = |r: &Run| window(&r.base[i], d * DAY, (d + 1) * DAY);
                (i, of(&runs[0]), of(&runs[1]))
            })
            .filter(|(_, a, b)| a != b)
            .map(|(i, a, b)| (i, key(a), key(b)))
            .collect();
        if !differs.is_empty() {
            by_days
                .entry(differs)
                .or_default()
                .insert(weekday(a.day + d));
        }
    }
    let mut clocked: Vec<(usize, Case)> = by_days
        .into_iter()
        .map(|(differs, on)| {
            let case = Case {
                title: format!("{}, with nobody home", days(&on)),
                from: 0,
                mark: None,
                things: differs
                    .into_iter()
                    .map(|(i, a, b)| thing(&watch[i], &unkey(a), &unkey(b), 0))
                    .collect(),
            };
            (on.len(), case)
        })
        .collect();
    // the most days first
    clocked.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    day.cases.extend(clocked.into_iter().map(|c| c.1));
    day.tried
        .push("A week by the clock, with nobody home.".into());

    for (n, p) in probes.iter().enumerate() {
        let what = if p.key {
            format!("{} pressed at {}", p.name, clock(PROBE_AT))
        } else {
            format!("{} on for a minute at {}", p.name, clock(PROBE_AT))
        };
        let (from, to) = (PROBE_AT - BEFORE, PROBE_AT - BEFORE + DAY);
        let things: Vec<Thing> = (0..watch.len())
            .filter(|i| ok[*i])
            .filter_map(|i| {
                if let Some(by) = runs.iter().find_map(|r| r.probes_stopped[n][i].as_ref()) {
                    let told = format!("{what}: {}", untold(&watch[i], by));
                    if !day.unknown.contains(&told) {
                        day.unknown.push(told);
                    }
                    return None;
                }
                let of = |r: &Run| window(&r.probes[n][i], from, to);
                let (a, b) = (of(&runs[0]), of(&runs[1]));
                // the clock alone does the same: said above
                let alone = |r: &Run| window(&r.base[i], from, to);
                let acts = a != alone(&runs[0]) || b != alone(&runs[1]);
                (a != b && acts).then(|| thing(&watch[i], &a, &b, from))
            })
            .collect();
        day.tried.push(format!("{what}."));
        if !things.is_empty() {
            day.cases.push(Case {
                title: what,
                from,
                mark: Some(BEFORE),
                things,
            });
        }
    }
    if left > 0 {
        day.unknown.push(format!(
            "{left} more keys and sensors can switch these things. They were not tried."
        ));
    }
    day
}

/// A series as something that sorts: its values as bits.
type Bits = Vec<(i64, u64)>;

fn key(s: Series) -> Bits {
    s.into_iter().map(|(t, v)| (t, v.to_bits())).collect()
}

fn unkey(s: Bits) -> Series {
    s.into_iter().map(|(t, v)| (t, f64::from_bits(v))).collect()
}

fn thing(w: &Watch, was: &Series, now: &Series, from: i64) -> Thing {
    Thing {
        uuid: w.uuid.clone(),
        title: w.title.clone(),
        was: line(w, 0, was, from, DAY),
        now: line(w, 1, now, from, DAY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch(kind: Kind) -> Watch {
        let moods = HashMap::from([(99, "Bright".to_string()), (2, "Evening".to_string())]);
        Watch {
            uuid: "u".into(),
            title: "Thing".into(),
            kind,
            port: [Some("p".into()), None],
            moving: [Vec::new(), Vec::new()],
            moods: [moods, HashMap::new()],
        }
    }

    #[test]
    fn a_light_is_told_by_its_moods() {
        let s = vec![(0, 0.0), (72_000, 99.0), (72_360, 2.0), (75_600, -3.0)];
        let w = watch(Kind::Mood);
        assert_eq!(
            said(&w, 0, &s, 0, DAY),
            "Bright 20:00–20:06, Evening 20:06–21:00, several moods from 21:00"
        );
        assert_eq!(said(&w, 0, &vec![(0, 0.0)], 0, DAY), "stays off");
        assert_eq!(said(&w, 0, &vec![(0, 2.0)], 0, DAY), "Evening all the time");
        // the program that lacks it
        assert_eq!(said(&w, 1, &vec![(0, 0.0)], 0, DAY), "not there");
    }

    #[test]
    fn a_blind_is_told_by_where_it_goes() {
        let w = watch(Kind::Blind);
        let s = vec![(0, 0.0), (75_600, 1.0), (108_000, 0.5), (111_600, 0.0)];
        assert_eq!(
            said(&w, 0, &window(&s, 0, 2 * DAY), 0, 2 * DAY),
            "closes at 21:00, goes to 50 % at 06:00, opens at 07:00"
        );
        assert_eq!(said(&w, 0, &vec![(0, 1.0)], 0, DAY), "stays closed");
        // how far it is down shows in the picture
        let l = line(&w, 0, &vec![(0, 0.0), (3600, 0.5)], 0, DAY);
        assert_eq!(
            l.spans,
            [Span {
                from: 3600,
                to: DAY,
                level: 0.5
            }]
        );
    }

    #[test]
    fn a_window_starts_with_what_was_and_tells_time_from_its_start() {
        let s = vec![(0, 0.0), (100, 1.0), (500, 0.0), (900, 1.0)];
        assert_eq!(window(&s, 200, 1000), [(0, 1.0), (300, 0.0), (700, 1.0)]);
        assert_eq!(window(&s, 600, 800), [(0, 0.0)]);
    }

    #[test]
    fn days_go_together() {
        let of = |d: &[usize]| days(&d.iter().copied().collect());
        assert_eq!(of(&[0, 1, 2, 3, 4, 5, 6]), "Every day");
        assert_eq!(of(&[0, 1, 2, 3, 4]), "Monday to Friday");
        assert_eq!(of(&[5, 6]), "Saturday and Sunday");
        assert_eq!(of(&[0, 2, 4]), "Monday, Wednesday, Friday");
        assert_eq!(of(&[3]), "Thursday");
        // 1970-01-01 was a Thursday
        assert_eq!(WEEK[weekday(0)], "Thursday");
    }
}
