//! Devices the Miniserver does not know yet: search for them, pair one, or put
//! one in the place of another. One job at a time and in the background; the
//! page asks how far it is.
//!
//! Pairing is not part of the draft: the Miniserver does it at once. It keeps
//! it as a change of its own, which the user takes over like any other from
//! outside. Until then nothing can be saved, as that would undo the pairing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use loxone_client::client::LoxClient;
use opentelemetry::logs::Severity;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::upstream::Choices;
use super::workspace::Workspace;
use super::{Api, App, Draft, Failure, S, blocking, idle, look, refused, settings, telemetry};
use crate::livelearn::{self, Base, Clock, Found, LiveClock, LiveHttp, PairedDevice, capability};
use crate::pairing::{self, Answer, Change, Plan, Settings};

/// How long a search runs.
const SEARCH: Duration = Duration::from_secs(5 * 60);
/// How long it stays on one of several bases. A Tree device shows up at once,
/// an Air device sends every few seconds.
const TURN: Duration = Duration::from_secs(12);
/// A page that is open asks more often than this. Without one the search ends.
const SILENCE: Duration = Duration::from_secs(30);
/// How long to look for the chosen device again.
const AGAIN: Duration = Duration::from_secs(60);
/// How long a found device flashes.
const FLASH: Duration = Duration::from_secs(10);

/// Cable and radio. An Extension is found by the Miniserver itself.
const TECHS: [&str; 2] = ["tree", "air"];

#[derive(Default)]
pub struct Pairing {
    job: Mutex<Job>,
    /// Held by the one who searches: the Miniserver runs one search at a time
    line: Arc<Mutex<()>>,
}

#[derive(Default)]
struct Job {
    /// Counts the searches, so that a page does not take another one for its own
    id: u64,
    stop: Arc<AtomicBool>,
    /// When a page asked last
    heard: Option<Instant>,
    ends: Option<Instant>,
    step: Step,
    /// The base it searches on right now
    on: Option<Base>,
    found: Vec<(Found, Base)>,
    /// The device that is to be replaced
    old: Option<PairedDevice>,
    firmware: Option<[u64; 4]>,
    error: Option<String>,
    warnings: Vec<String>,
    done: Option<Done>,
}

#[derive(Default, Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    #[default]
    Idle,
    Searching,
    Pairing,
    Done,
}

/// The device that was paired.
#[derive(Clone, Serialize)]
struct Done {
    uuid: String,
    name: String,
    kind: String,
    serial: String,
    /// The serial of the device it took the place of
    replaced: Option<String>,
}

/// A device a search found, on the page.
#[derive(Debug, Serialize)]
struct Candidate {
    serial: String,
    /// In words
    kind: String,
    /// The name it reports
    name: Option<String>,
    /// What found it
    via: String,
    /// What it can be given besides a name and a description
    takes: Vec<&'static str>,
    /// Why it should not replace the old device
    against: Option<String>,
}

impl Pairing {
    fn job(&self) -> MutexGuard<'_, Job> {
        self.job.lock().unwrap()
    }

    /// End a search. Not the pairing of a device: the Miniserver may be at it.
    pub fn stop(&self) {
        let job = self.job();
        if job.step == Step::Searching {
            job.stop.store(true, Ordering::SeqCst);
        }
    }

    /// Change the job, if it is still the one with this number.
    fn with(&self, id: u64, f: impl FnOnce(&mut Job)) {
        let mut job = self.job();
        if job.id == id {
            f(&mut job);
        }
    }
}

impl Job {
    /// No page is open that shows it.
    fn is_left_alone(&self, now: Instant) -> bool {
        self.heard
            .is_none_or(|t| now.saturating_duration_since(t) > SILENCE)
    }

    fn view(&self) -> Value {
        let left = match (self.step, self.ends) {
            (Step::Searching, Some(t)) => t.saturating_duration_since(Instant::now()).as_secs(),
            _ => 0,
        };
        let candidates = self.found.iter().map(|(f, b)| self.candidate(f, b));
        json!({
            "id": self.id,
            "step": self.step,
            "on": self.on.as_ref().map(|b| &b.name),
            "left": left,
            "found": candidates.collect::<Vec<_>>(),
            "replaces": self.old.as_ref().map(|d| &d.uuid),
            "error": self.error,
            "warnings": self.warnings,
            "done": self.done,
        })
    }

    fn candidate(&self, f: &Found, base: &Base) -> Candidate {
        let offers = pairing::offers(f, self.firmware);
        let takes = [
            (capability::ROOM, "room"),
            (capability::PLACE, "place"),
            (capability::SWITCHBOARD, "switchboard"),
            (capability::ROW, "row"),
            (capability::COLUMN, "column"),
        ];
        Candidate {
            serial: f.serial.clone(),
            kind: in_words(&f.kind),
            name: f.name.clone(),
            via: base.name.clone(),
            takes: (takes.iter())
                .filter(|(bit, _)| offers & bit != 0)
                .map(|(_, name)| *name)
                .collect(),
            against: self.old.as_ref().and_then(|old| against(old, f)),
        }
    }
}

/// Why `found` should not take the place of `old`.
fn against(old: &PairedDevice, found: &Found) -> Option<String> {
    if !pairing::replaces(&old.kind, &found.kind) {
        return Some(format!(
            "This is another kind of device: {} instead of {}. Its connections may not fit.",
            in_words(&found.kind),
            in_words(&old.kind)
        ));
    }
    pairing::mismatches(old, found).into_iter().next()
}

/// The firmware `16.2.11.8`.
fn parse_firmware(version: &str) -> Option<[u64; 4]> {
    let parts: Option<Vec<u64>> = version.trim().split('.').map(|n| n.parse().ok()).collect();
    parts?.try_into().ok()
}

/// For the log. The detail may name devices or quote the Miniserver.
fn warn(what: &str, detail: &str) {
    telemetry::report(Severity::Warn, what, detail);
}

/// `DownlightSpotRgbwTree` → `Downlight Spot RGBW Tree`
fn in_words(kind: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let letters: Vec<char> = kind.chars().collect();
    let mut from = 0;
    for i in 1..=letters.len() {
        let ends = i == letters.len() || letters[i] == '_' || {
            let (before, here) = (letters[i - 1], letters[i]);
            let starts_word = letters.get(i + 1).is_some_and(|c| c.is_lowercase());
            here.is_uppercase() && (!before.is_uppercase() || starts_word)
        };
        if ends {
            let word: String = letters[from..i].iter().filter(|c| **c != '_').collect();
            from = i;
            words.push(match word.as_str() {
                // the country it was made for
                "EU" | "US" if !words.is_empty() => continue,
                "Rgbw" | "Rgb" | "Ww" | "Co2" | "Rds" | "Nfc" => word.to_uppercase(),
                _ => word,
            });
        }
    }
    words.retain(|w| !w.is_empty());
    if words.is_empty() {
        return "Unknown device".into();
    }
    words.join(" ")
}

/// Rooms the Miniserver knows: a new one of the draft is not there yet.
async fn rooms(app: &App) -> std::result::Result<Vec<(String, String)>, Failure> {
    let project = app.project().map_err(refused)?;
    blocking(move || {
        let saved = Workspace::open(&project, &Draft::default())?.compile()?;
        let mut rooms: Vec<_> = settings::titles(&saved.doc, "Place").into_iter().collect();
        rooms.sort_by_key(|(_, name)| name.to_lowercase());
        Ok(rooms)
    })
    .await
}

/// The Miniserver can be asked, and what it does is not undone by a save.
fn ready(app: &App) -> Result<()> {
    app.project()?;
    if let Some(why) = app.upkeep.stops_changes() {
        bail!(why);
    }
    if app.saving.lock().unwrap().running || !app.hub.reachable() {
        bail!("The Miniserver is not connected. Try again in a moment.");
    }
    Ok(())
}

// ── Searching ─────────────────────────────────────────────────────────────────

/// Where devices can be searched.
pub async fn places(State(app): S) -> Api {
    ready(&app).map_err(refused)?;
    let bases = app.hub.with_client(bases).await?;
    let of = |tech: &str| -> Vec<Value> {
        (bases.iter().filter(|b| b.tech == tech))
            .map(|b| json!({"serial": b.serial, "name": b.name}))
            .collect()
    };
    Ok(Json(json!({"tree": of("tree"), "air": of("air")})))
}

fn bases(lox: &LoxClient) -> Result<Vec<Base>> {
    let offered = livelearn::miniservers(lox)?;
    let mut all = Vec::new();
    for tech in TECHS {
        all.extend(livelearn::bases(lox, &offered, tech)?);
    }
    Ok(all)
}

#[derive(Deserialize)]
pub struct Search {
    /// `tree` or `air`
    #[serde(default)]
    tech: String,
    /// One base only, by its serial
    base: Option<String>,
    /// Search for a device that takes the place of this one, by its UUID
    replaces: Option<String>,
}

pub async fn state(State(app): S) -> Json<Value> {
    let mut job = app.pairing.job();
    job.heard = Some(Instant::now());
    Json(job.view())
}

/// Start a search. Another one ends.
pub async fn search(State(app): S, Json(body): Json<Search>) -> Api {
    ready(&app).map_err(refused)?;
    let (id, stop) = {
        let mut job = app.pairing.job();
        if job.step == Step::Pairing {
            return Err(Failure(
                StatusCode::CONFLICT,
                anyhow!("loxli is pairing a device. Wait until it is done."),
            ));
        }
        job.stop.store(true, Ordering::SeqCst);
        let now = Instant::now();
        *job = Job {
            id: job.id + 1,
            step: Step::Searching,
            heard: Some(now),
            ends: Some(now + SEARCH),
            ..Job::default()
        };
        (job.id, job.stop.clone())
    };
    let (a, line) = (app.clone(), app.pairing.line.clone());
    tokio::spawn(async move {
        let app = a.clone();
        let end = (a.hub)
            .with_client(move |lox| {
                let _mine = line.lock().unwrap_or_else(|e| e.into_inner());
                run_search(&app.pairing, lox, id, &stop, &body)
            })
            .await;
        if let Err(e) = &end {
            warn("The search for devices failed", &format!("{e:#}"));
        }
        a.pairing.with(id, |job| {
            job.on = None;
            // pairing a device ends the search too
            if job.step == Step::Searching {
                job.step = Step::Idle;
                job.error = end.err().map(|e| format!("{e:#}"));
            }
        });
    });
    Ok(Json(app.pairing.job().view()))
}

fn run_search(
    pairing: &Pairing,
    lox: &LoxClient,
    id: u64,
    stop: &AtomicBool,
    what: &Search,
) -> Result<()> {
    let over = || stop.load(Ordering::SeqCst) || pairing.job().is_left_alone(Instant::now());
    let old = match &what.replaces {
        None => None,
        Some(uuid) => Some(
            livelearn::paired(lox, &TECHS)?
                .into_iter()
                .find(|d| d.uuid == *uuid)
                .context("The Miniserver does not list this device, so nothing can replace it.")?,
        ),
    };
    let (tech, base) = match &old {
        Some(d) => (d.tech.as_str(), Some(&d.base)),
        None => (what.tech.as_str(), what.base.as_ref()),
    };
    let mut bases = bases(lox)?;
    bases.retain(|b| b.tech == tech && base.is_none_or(|s| *s == b.serial));
    if bases.is_empty() {
        bail!(match tech {
            "air" => "The Miniserver has no Air base to search with.",
            _ => "The Miniserver has no Tree branch to search on.",
        });
    }
    let firmware = lox.value("/dev/cfg/version").ok();
    pairing.with(id, |job| {
        job.old = old;
        job.firmware = firmware.and_then(|v| parse_firmware(&v));
    });
    let mut clock = LiveClock::new(over);
    let mut http = LiveHttp(lox);
    loop {
        let mut failed = Vec::new();
        for base in &bases {
            let left = SEARCH.saturating_sub(clock.elapsed());
            if left.is_zero() || over() {
                return Ok(());
            }
            let turn = if bases.len() == 1 {
                left
            } else {
                TURN.min(left)
            };
            pairing.with(id, |job| job.on = Some(base.clone()));
            let end = livelearn::search(&mut http, &mut clock, base, turn, |f| {
                pairing.with(id, |job| {
                    let known = |g: &Found| g.serial == f.serial;
                    if !job.found.iter().any(|(g, _)| known(g)) {
                        job.found.push((f.clone(), base.clone()));
                    }
                })
            });
            match end {
                Ok(s) => {
                    for w in &s.warnings {
                        warn("Searching for devices", w);
                    }
                }
                Err(e) if bases.len() == 1 => return Err(e),
                Err(e) => failed.push((base, e)),
            }
        }
        // one base may be out of order
        if failed.len() == bases.len() {
            return Err(failed.remove(0).1);
        }
        let notes = failed.iter().map(|(b, e)| format!("{}: {e:#}", b.name));
        let notes: Vec<String> = notes.collect();
        pairing.with(id, |job| job.warnings = notes);
    }
}

/// End the search.
pub async fn stop(State(app): S) -> Api {
    app.pairing.stop();
    Ok(Json(json!({"ok": true})))
}

// ── A found device ────────────────────────────────────────────────────────────

/// The search with this number, and what it found.
fn chosen(app: &App, id: u64, serial: &str) -> Result<(Found, Base)> {
    let job = app.pairing.job();
    let found = job.found.iter().find(|(f, _)| f.serial == serial);
    match found {
        Some(f) if job.id == id => Ok(f.clone()),
        _ => bail!("Somebody started another search. Search again."),
    }
}

/// What the form offers for a found device.
pub async fn form(State(app): S, Path((id, serial)): Path<(u64, String)>) -> Api {
    let (found, _) = chosen(&app, id, &serial).map_err(refused)?;
    let rooms: Vec<Value> = (rooms(&app).await?.into_iter())
        .map(|(uuid, name)| json!({"uuid": uuid, "name": name}))
        .collect();
    let boards = if found.capabilities.unwrap_or(0) & capability::SWITCHBOARD == 0 {
        Vec::new()
    } else {
        (app.hub)
            .with_client(move |lox| pairing::switchboards(&mut LiveHttp(lox), &found))
            .await?
    };
    Ok(Json(json!({"rooms": rooms, "switchboards": boards})))
}

/// Make a found device flash. Answers when it is over.
pub async fn flash(State(app): S, Path((id, serial)): Path<(u64, String)>) -> Api {
    let (found, base) = chosen(&app, id, &serial).map_err(refused)?;
    let on = found.base.unwrap_or(base.serial);
    super::devices::flash_one(&app.hub, move |lox| {
        let wait = &mut LiveClock::new(|| false);
        livelearn::identify(&mut LiveHttp(lox), wait, &on, &found.serial, FLASH)
    })
    .await
    .map_err(refused)?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct Chosen {
    #[serde(default)]
    name: String,
    /// UUID
    #[serde(default)]
    room: String,
    #[serde(default)]
    place: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    switchboard: String,
    row: Option<u8>,
    column: Option<u8>,
    /// Somebody has seen what speaks against it
    #[serde(default)]
    confirmed: bool,
}

impl Chosen {
    fn settings(self, rooms: &[(String, String)]) -> Result<Settings> {
        let given = |s: String| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        let board = given(self.switchboard);
        for (what, n) in [("row", self.row), ("column", self.column)] {
            if n.is_some_and(|n| !(1..=100).contains(&n)) {
                bail!("The {what} must be between 1 and 100.");
            }
            if n.is_some() && board.is_none() {
                bail!("A {what} needs a switchboard.");
            }
        }
        let room = given(self.room)
            .map(|uuid| {
                let room = rooms.iter().find(|(u, _)| *u == uuid);
                room.cloned().context("The Miniserver has no such room.")
            })
            .transpose()?;
        let settings = Settings {
            name: given(self.name),
            room,
            place: given(self.place),
            description: given(self.description),
            switchboard: board,
            row: self.row,
            column: self.column,
            ..Settings::default()
        };
        settings.check_texts(|s| format!("The {s}"))?;
        Ok(settings)
    }
}

/// Reads the device list for [`pairing::run`]. Somebody has said yes already.
struct Page<'a> {
    lox: &'a LoxClient,
    confirmed: bool,
    /// What speaks against it, if nobody has seen that
    against: Vec<String>,
}

impl pairing::Front for Page<'_> {
    fn searching(&mut self, _: &Base) {}
    fn ask(&mut self, _: &Found, warnings: &[String]) -> Answer {
        if self.confirmed || warnings.is_empty() {
            return Answer::Yes;
        }
        self.against = warnings.to_vec();
        Answer::No
    }
    fn paired(&mut self) -> Result<Vec<PairedDevice>> {
        livelearn::paired(self.lox, &TECHS)
    }
    fn setting(&self, name: &str) -> String {
        format!("a {name}")
    }
    fn device_list(&self) -> &'static str {
        "the list of devices"
    }
}

/// Pair a found device, or put it in the place of the one the search was for.
pub async fn pair(
    State(app): S,
    Path((id, serial)): Path<(u64, String)>,
    Json(body): Json<Chosen>,
) -> Api {
    ready(&app).map_err(refused)?;
    let (found, base) = chosen(&app, id, &serial).map_err(refused)?;
    let confirmed = body.confirmed;
    let known = rooms(&app).await?;
    let settings = body.settings(&known).map_err(refused)?;
    // an upload now would undo the pairing
    let busy = idle(&app)?;
    let (stop, change, firmware) = {
        let mut job = app.pairing.job();
        if job.id != id || !matches!(job.step, Step::Searching | Step::Idle) {
            return Err(refused(anyhow!(
                "Somebody else is pairing a device. Search again."
            )));
        }
        if let Some(why) = job.old.as_ref().and_then(|old| against(old, &found))
            && !confirmed
        {
            return Err(refused(anyhow!(why)));
        }
        job.stop.store(true, Ordering::SeqCst);
        // the old flag ends the search, a new one is for this
        job.stop = Arc::default();
        job.step = Step::Pairing;
        job.error = None;
        let change = match &job.old {
            Some(old) => Change::Replace(old.clone()),
            None => Change::Create(settings),
        };
        (job.stop.clone(), change, job.firmware)
    };
    let (a, line) = (app.clone(), app.pairing.line.clone());
    // goes on when the page closes
    tokio::spawn(async move {
        let end = (a.hub)
            .with_client(move |lox| {
                let _mine = line.lock().unwrap_or_else(|e| e.into_inner());
                let mut front = Page {
                    lox,
                    confirmed,
                    against: Vec::new(),
                };
                let plan = Plan {
                    serial: &found.serial,
                    change: &change,
                    bases: &[base],
                    duration: AGAIN,
                    firmware,
                };
                let clock = &mut LiveClock::new(|| stop.load(Ordering::SeqCst));
                let end = pairing::run(&mut LiveHttp(lox), clock, &plan, &mut front);
                match front.against.as_slice() {
                    [] => end,
                    why => bail!("{} Nothing was changed.", why.join(" ")),
                }
            })
            .await;
        drop(busy);
        let paired = end.is_ok();
        if let Err(e) = &end {
            warn("Cannot pair a device", &format!("{e:#}"));
        }
        a.pairing.with(id, |job| match end {
            Ok(d) => {
                job.step = Step::Done;
                job.found.clear();
                job.warnings = d.warnings;
                job.done = Some(Done {
                    uuid: d.device.uuid,
                    name: d.device.name,
                    kind: in_words(&d.device.kind),
                    serial: d.device.serial,
                    replaced: d.replaced.map(|d| d.serial),
                });
            }
            Err(e) => {
                job.step = Step::Idle;
                job.error = Some(format!("{e:#}"));
            }
        });
        // the pages show what is to be taken over
        if paired && let Err(e) = look(a, Choices::new()).await {
            warn("Cannot look for the paired device", &format!("{:#}", e.1));
        }
    });
    Ok(Json(app.pairing.job().view()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_of_device_in_words() {
        for (kind, words) in [
            ("DownlightSpotRgbwTree", "Downlight Spot RGBW Tree"),
            ("CeilingSpotWwTree", "Ceiling Spot WW Tree"),
            ("NFCCodeTouchTree", "NFC Code Touch Tree"),
            ("TouchPureCo2Tree", "Touch Pure CO2 Tree"),
            ("SmokePresenceAir_EU", "Smoke Presence Air"),
            ("NanoIO_V2", "Nano IO V2"),
            ("RoomsensorTree", "Roomsensor Tree"),
            ("Wallbox", "Wallbox"),
            ("", "Unknown device"),
        ] {
            assert_eq!(in_words(kind), words, "{kind}");
        }
    }

    #[test]
    fn a_search_nobody_watches_ends() {
        let now = Instant::now();
        let job = Job {
            heard: Some(now),
            ..Job::default()
        };
        assert!(!job.is_left_alone(now + Duration::from_secs(10)));
        assert!(job.is_left_alone(now + SILENCE + Duration::from_secs(1)));
    }

    #[test]
    fn a_firmware_has_four_numbers() {
        assert_eq!(parse_firmware(" 16.2.11.8\n"), Some([16, 2, 11, 8]));
        for bad in ["", "16.2.11", "16.2.11.8.1", "16.2.x.8"] {
            assert_eq!(parse_firmware(bad), None, "{bad}");
        }
    }

    fn chosen(v: Value) -> Result<Settings> {
        let rooms = [("r1".to_string(), "Hall".to_string())];
        serde_json::from_value::<Chosen>(v)
            .unwrap()
            .settings(&rooms)
    }

    #[test]
    fn what_was_filled_in_is_checked() {
        let s = chosen(json!({"name": " Spot ", "room": "r1", "place": "", "row": null})).unwrap();
        assert_eq!(s.name.as_deref(), Some("Spot"));
        assert_eq!(s.room.unwrap().1, "Hall");
        assert!(s.place.is_none());
        let no = |v| chosen(v).unwrap_err().to_string();
        assert!(no(json!({"name": "a/b"})).starts_with("The name cannot contain '/'"));
        assert_eq!(
            no(json!({"room": "r2"})),
            "The Miniserver has no such room."
        );
        assert_eq!(no(json!({"row": 1})), "A row needs a switchboard.");
        assert_eq!(
            no(json!({"switchboard": "A", "column": 101})),
            "The column must be between 1 and 100."
        );
    }
}
