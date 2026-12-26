//! Looking after the Miniserver: backups of its files, new firmware, a
//! restart.
//!
//! One job at a time, which goes on when the page closes. While it runs,
//! saves wait: a save would end the backup, and an upload during an update
//! could leave the Miniserver without a program.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use loxone_client::ftp::{DirRead, FileRead, FileSession};
use loxone_client::private_file;
use opentelemetry::logs::Severity;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::asking::{Question, ready, sentence};
use super::upstream::Choices;
use super::{Api, App, Failure, S, blocking, idle, look, refused, telemetry, tryout};
use crate::backup::{self, About, Archive, Selection, Source};
use crate::config::Config;
use crate::firmware::{self, Look, Step, UpdateCheck};
use crate::gitops;

/// Opens the files of the Miniserver.
type Files = Arc<dyn Fn(&Config) -> Result<Box<dyn Source>> + Send + Sync>;

pub struct Upkeep {
    pub files: Files,
    /// Loxone's update server
    pub server: String,
    /// Between two looks at a Miniserver that installs a firmware
    pub pace: Duration,
    job: Mutex<Job>,
    /// What the update server said last
    check: Mutex<Option<Check>>,
}

impl Default for Upkeep {
    fn default() -> Self {
        Upkeep {
            files: Arc::new(|cfg| Ok(Box::new(FileSession::open(&cfg.connection())?))),
            server: firmware::UPDATE_SERVER.into(),
            pace: Duration::from_secs(10),
            job: Mutex::default(),
            check: Mutex::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Backup,
    Update,
    Restart,
}

/// What runs, or how the last one ended.
#[derive(Default, Clone, Serialize)]
struct Job {
    /// Counts them
    id: u64,
    /// `None` before the first one
    kind: Option<Kind>,
    running: bool,
    step: String,
    /// How much of it is done, from 0 to 1, when that is known
    part: Option<f64>,
    /// It can be stopped, or the waiting for it
    can_stop: bool,
    /// When it ended, unix seconds
    ended: Option<i64>,
    /// How it ended well
    done: Option<String>,
    /// Worth knowing about it
    notes: Vec<String>,
    error: Option<String>,
    #[serde(skip)]
    stop: Arc<AtomicBool>,
}

/// The answer of the update server.
#[derive(Clone, Serialize)]
struct Check {
    /// When it was asked
    at: String,
    current: String,
    /// `None`: nothing new
    new: Option<String>,
    /// The server did not say what the newest is
    unclear: bool,
    /// Another main version, so the program may be saved in a new form
    main: bool,
    /// Remote Connect needs this version, and until when
    remote: Option<(String, String)>,
}

impl Upkeep {
    fn job(&self) -> MutexGuard<'_, Job> {
        self.job.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with(&self, id: u64, f: impl FnOnce(&mut Job)) {
        let mut job = self.job();
        if job.id == id {
            f(&mut job);
        }
    }

    /// Why nothing on the Miniserver can be changed now.
    pub fn stops_changes(&self) -> Option<&'static str> {
        let job = self.job();
        match job.kind.filter(|_| job.running)? {
            Kind::Update => {
                Some("The Miniserver is getting new firmware. Wait until its program runs again.")
            }
            Kind::Restart => Some("The Miniserver restarts. Wait until its program runs again."),
            Kind::Backup => None,
        }
    }

    /// Why nothing can be saved now.
    pub fn stops_saves(&self) -> Option<&'static str> {
        self.stops_changes().or_else(|| {
            self.job().running.then_some(
                "loxli is copying the files of the Miniserver. Wait for the backup, or stop it under System.",
            )
        })
    }
}

/// For the log. The detail may quote the Miniserver.
fn warn(what: &str, detail: &str) {
    telemetry::report(Severity::Warn, what, detail);
}

/// Start a job, unless something else is at the Miniserver.
fn begin(app: &App, kind: Kind, step: &str, can_stop: bool) -> Result<Job, Failure> {
    ready(app)?;
    // a save has it from its start to its end
    let _busy = idle(app)?;
    let mut job = app.upkeep.job();
    if job.running {
        return Err(refused(anyhow!(match job.kind {
            Some(Kind::Backup) => "A backup is being made. Wait for it, or stop it.",
            _ => "The Miniserver is getting new firmware or restarts. Wait until it is back.",
        })));
    }
    *job = Job {
        id: job.id + 1,
        kind: Some(kind),
        running: true,
        step: step.into(),
        can_stop,
        ..Job::default()
    };
    Ok(job.clone())
}

/// How a job ended.
#[derive(Default)]
struct End {
    done: String,
    notes: Vec<String>,
    /// It came to an end, but not to a good one
    bad: bool,
}

fn finish(app: &App, id: u64, end: Result<End>) {
    app.upkeep.with(id, |job| {
        job.running = false;
        job.ended = Some(chrono::Utc::now().timestamp());
        job.can_stop = false;
        job.part = None;
        match end {
            Ok(end) => {
                match end.bad {
                    true => job.error = Some(end.done),
                    false => job.done = Some(end.done),
                }
                job.notes = end.notes;
            }
            Err(_) if job.kind == Some(Kind::Backup) && job.stop.load(Ordering::SeqCst) => {
                job.done = Some("The backup was stopped. Nothing was kept.".into());
            }
            Err(e) => {
                let what = match job.kind {
                    Some(Kind::Backup) => "Cannot make a backup",
                    Some(Kind::Update) => "Cannot install a firmware",
                    _ => "Cannot restart the Miniserver",
                };
                warn(what, &format!("{e:#}"));
                job.error = Some(sentence(&format!("{e:#}")));
            }
        }
    });
}

pub async fn state(State(app): S) -> Json<Value> {
    let job = app.upkeep.job().clone();
    let check = app.upkeep.check.lock().unwrap().clone();
    Json(json!({ "job": job.kind.map(|_| job), "check": check }))
}

/// Stop a backup, or the waiting for a firmware.
pub async fn stop(State(app): S) -> Json<Value> {
    {
        let job = app.upkeep.job();
        if job.can_stop {
            job.stop.store(true, Ordering::SeqCst);
        }
    }
    state(State(app)).await
}

#[derive(Deserialize, Default)]
pub struct Yes {
    /// Somebody said yes to the question
    #[serde(default)]
    confirmed: bool,
}

// ── Backups ───────────────────────────────────────────────────────────────────

/// The files of the Miniserver, until somebody stops the backup.
struct Stoppable {
    files: Box<dyn Source>,
    stop: Arc<AtomicBool>,
}

impl Stoppable {
    fn go_on(&self) -> Result<()> {
        if self.stop.load(Ordering::SeqCst) {
            bail!("Somebody stopped the backup");
        }
        Ok(())
    }
}

impl Source for Stoppable {
    fn list(&mut self, dir: &str) -> Result<DirRead> {
        self.go_on()?;
        self.files.list(dir)
    }

    fn read(&mut self, path: &str, on_bytes: &mut dyn FnMut(usize)) -> Result<FileRead> {
        self.go_on()?;
        self.files.read(path, on_bytes)
    }
}

/// Where the backups are kept: next to the draft.
fn shelf(app: &App) -> PathBuf {
    app.draft_file.with_file_name("backups")
}

/// A backup that is kept.
#[derive(Debug, Serialize)]
struct Kept {
    name: String,
    /// Unix seconds
    created: Option<i64>,
    firmware: Option<String>,
    files: usize,
    bytes: u64,
    /// It cannot be opened
    broken: bool,
    /// Something that belongs in a backup is missing
    incomplete: bool,
}

/// How the name of an incomplete backup ends, so that it also says so where it
/// was downloaded to.
const INCOMPLETE: &str = "-incomplete.zip";

/// The newest first.
fn kept(shelf: &std::path::Path) -> Result<Vec<Kept>> {
    let dir = match std::fs::read_dir(shelf) {
        Ok(dir) => dir,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("Cannot read {}", shelf.display())),
    };
    let mut out = Vec::new();
    for file in dir {
        let file = file?;
        let name = file.file_name().to_string_lossy().into_owned();
        // one that is being written starts with a dot
        if name.starts_with('.') || !name.ends_with(".zip") {
            continue;
        }
        let bytes = file.metadata()?.len();
        let archive = Archive::open(&file.path());
        let about = archive.as_ref().ok().map(|a| &a.manifest);
        out.push(Kept {
            created: about
                .and_then(|m| chrono::DateTime::parse_from_rfc3339(&m.created).ok())
                .map(|t| t.timestamp()),
            firmware: about.and_then(|m| m.firmware.clone()),
            files: about.map_or(0, |m| m.files.len()),
            broken: archive.is_err(),
            incomplete: name.ends_with(INCOMPLETE),
            name,
            bytes,
        });
    }
    out.sort_by(|a, b| (b.created, &b.name).cmp(&(a.created, &a.name)));
    Ok(out)
}

pub async fn backups(State(app): S) -> Api {
    let list = blocking(move || kept(&shelf(&app))).await?;
    Ok(Json(json!(list)))
}

/// Copy the files of the Miniserver into a ZIP that loxli keeps.
pub async fn back_up(State(app): S) -> Api {
    let job = begin(&app, Kind::Backup, "Looking for the files", true)?;
    let a = app.clone();
    tokio::spawn(async move {
        let (id, b) = (job.id, a.clone());
        let end = tokio::task::spawn_blocking(move || copy(&b, &job))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|r| r);
        finish(&a, id, end);
    });
    Ok(state(State(app)).await)
}

fn copy(app: &App, job: &Job) -> Result<End> {
    let cfg = &app.hub.cfg;
    let mut about = About::new(&cfg.serial);
    // a backup is worth more than its label
    if let Err(e) = cfg.client().and_then(|lox| about.ask(&lox)) {
        warn("The backup will not name the firmware", &format!("{e:#}"));
    }
    let mut files = Stoppable {
        files: (app.upkeep.files)(cfg)?,
        stop: job.stop.clone(),
    };
    let plan = backup::plan(&mut files, &Selection::new(false, &[])?, &mut |_| {})?;
    let (count, bytes) = (plan.files.len(), plan.bytes());
    let shelf = shelf(app);
    private_file::create_dir_all(&shelf)?;
    tidy(&shelf)?;
    let target = shelf.join(about.file_name(&gitops::ms_dir(cfg)));
    let created = backup::create(&mut files, plan, &about, &target, &mut |p| {
        app.upkeep.with(job.id, |job| {
            job.step = format!("Copying file {} of {count}", (p.files + 1).min(count));
            job.part = Some(p.bytes as f64 / bytes.max(1) as f64);
        });
    })?;
    let v = &created.verification;
    let notes = v.problems().chain(&v.notes).map(|n| sentence(n)).collect();
    if v.ok() {
        return Ok(End {
            done: "The backup is done, and every file in it can be read.".into(),
            notes,
            bad: false,
        });
    }
    let name = target.with_extension("").display().to_string() + INCOMPLETE;
    std::fs::rename(&target, name).context("Cannot rename the backup")?;
    Ok(End {
        done: "The backup is not complete. loxli keeps what it could read.".into(),
        notes,
        bad: true,
    })
}

/// Remove what a backup left behind that ended with loxli.
fn tidy(shelf: &std::path::Path) -> Result<()> {
    for file in std::fs::read_dir(shelf)? {
        let file = file?;
        let name = file.file_name().to_string_lossy().into_owned();
        if name.starts_with(".miniserver-") && name.ends_with(".partial") {
            std::fs::remove_file(file.path())?;
        }
    }
    Ok(())
}

/// The file of a backup. Only one that is in the list: the name is no path.
fn file_of(app: &App, name: &str) -> std::result::Result<PathBuf, Failure> {
    let shelf = shelf(app);
    let there = (kept(&shelf).map_err(refused)?.iter()).any(|k| k.name == name);
    there
        .then(|| shelf.join(name))
        .ok_or_else(|| Failure(StatusCode::NOT_FOUND, anyhow!("This backup is gone.")))
}

pub async fn download(
    State(app): S,
    Path(name): Path<String>,
) -> std::result::Result<Response, Failure> {
    let path = file_of(&app, &name)?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|e| refused(anyhow!(e).context(format!("Cannot read {}", path.display()))))?;
    let bytes = file
        .metadata()
        .await
        .map_err(|e| refused(anyhow!(e)))?
        .len();
    let parts = futures_util::stream::try_unfold(file, |mut file| async move {
        let mut part = vec![0; 64 * 1024];
        let n = tokio::io::AsyncReadExt::read(&mut file, &mut part).await?;
        part.truncate(n);
        Ok::<_, std::io::Error>((n > 0).then_some((part, file)))
    });
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_LENGTH, bytes.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        Body::from_stream(parts),
    )
        .into_response())
}

/// Delete a backup. The page asked before.
pub async fn delete(State(app): S, Path(name): Path<String>) -> Api {
    let path = file_of(&app, &name)?;
    blocking(move || {
        std::fs::remove_file(&path).with_context(|| format!("Cannot delete {}", path.display()))
    })
    .await?;
    backups(State(app)).await
}

// ── Firmware ──────────────────────────────────────────────────────────────────

/// Ask Loxone for a newer firmware. The server gets the serial number and the
/// version of the Miniserver, so only when somebody asks for it.
pub async fn check(State(app): S) -> Api {
    ready(&app)?;
    let a = app.clone();
    let found = blocking(move || {
        let cfg = &a.hub.cfg;
        let lox = cfg.client()?;
        let current = lox.value("/dev/cfg/version")?;
        let project = match &a.project {
            Some(file) => Some(loxone_config::Project::load(file)?),
            None => None,
        };
        let serial = firmware::serial(cfg, project.as_ref(), &lox)
            .context("loxli does not know the serial number of the Miniserver.")?;
        let said = UpdateCheck::ask(&a.upkeep.server, &serial, &current)?;
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let new = said.available.clone().filter(|_| said.update_available);
        Ok(Check {
            at: chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string(),
            unclear: said.available.is_none(),
            main: (new.as_ref()).is_some_and(|n| !firmware::fits(n, &current)),
            remote: (said.remote_connect_needs(&current, &today))
                .map(|(v, d)| (v.to_string(), d.to_string())),
            new,
            current,
        })
    })
    .await?;
    *app.upkeep.check.lock().unwrap() = Some(found);
    Ok(state(State(app)).await)
}

/// `yesterday`, for a backup.
fn ago(created: i64) -> String {
    let day = |t: i64| {
        use chrono::TimeZone;
        (chrono::Local.timestamp_opt(t, 0).single()).map(|t| t.date_naive())
    };
    let days =
        (day(created).map(|d| (chrono::Local::now().date_naive() - d).num_days())).unwrap_or(0);
    match days {
        ..=0 => "from today".into(),
        1 => "from yesterday".into(),
        n => format!("{n} days old"),
    }
}

/// What a yes to a new firmware or a restart rests on.
fn last_backup(app: &App) -> String {
    let last = kept(&shelf(app)).unwrap_or_default();
    match last
        .iter()
        .find_map(|k| k.created.filter(|_| !k.incomplete))
    {
        Some(t) => format!("The last backup here is {}.", ago(t)),
        None => "There is no backup here yet. Make one first.".into(),
    }
}

/// Install the firmware the last check found.
pub async fn install(State(app): S, Json(yes): Json<Yes>) -> Api {
    ready(&app)?;
    let check = app.upkeep.check.lock().unwrap().clone();
    let Some((check, new)) = check.and_then(|c| c.new.clone().map(|n| (c, n))) else {
        return Err(refused(anyhow!("Check for an update first.")));
    };
    if !yes.confirmed {
        let main = check.main.then(|| {
            "It is a new main version. The Miniserver may save the program in a form that this loxli does not know yet, so look for a newer loxli first.".to_string()
        });
        let q = Question::new(
            "Install",
            format!("Install firmware {new}?"),
            "The Miniserver downloads it, installs it and restarts. For some minutes, switches, automations and the app do not work.",
        )
        .and(main)
        .and(Some(last_backup(&app)))
        .and(Some("There is no way back to the old firmware from here.".into()));
        return Ok(Json(json!({ "ask": q })));
    }
    let job = begin(&app, Kind::Update, "Asking the Miniserver to update", false)?;
    let a = app.clone();
    tokio::spawn(async move {
        quiet(&a).await;
        let (id, b) = (job.id, a.clone());
        let end = tokio::task::spawn_blocking(move || update(&b, &job, &check.current))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|r| r);
        let updated = end.is_ok();
        if updated {
            *a.upkeep.check.lock().unwrap() = None;
        }
        finish(&a, id, end);
        // a new firmware saves the program again
        if updated {
            compare(a).await;
        }
    });
    Ok(state(State(app)).await)
}

/// End what waits for the Miniserver in the background.
async fn quiet(app: &Arc<App>) {
    tryout::stop(app).await;
    app.pairing.stop();
}

/// Look what the program on the Miniserver has that the project lacks.
async fn compare(app: Arc<App>) {
    if app.project.is_some()
        && let Err(e) = look(app, Choices::new()).await
    {
        warn("Cannot compare the program", &format!("{:#}", e.1));
    }
}

/// How long an update may take until nobody waits for it any longer.
const UPDATE: Duration = Duration::from_secs(45 * 60);

fn update(app: &Arc<App>, job: &Job, before: &str) -> Result<End> {
    let cfg = &app.hub.cfg;
    // it may have been updated in the app since the check
    let current = cfg.client()?.value("/dev/cfg/version")?;
    if current != before {
        bail!("The Miniserver has firmware {current} by now. Check for an update again.");
    }
    cfg.client()?.update_firmware()?;
    let started = Instant::now();
    let mut away = None;
    let mut came = None;
    let after = firmware::watch(
        before,
        |step| {
            let text = match step {
                Step::Downloading { firmware } => {
                    format!("Downloading. The Miniserver still works with {firmware}.")
                }
                Step::Stuck { firmware } => format!(
                    "The Miniserver still works with {firmware} after {} minutes, so it may have ignored the request. Stop waiting, then try it once more.",
                    firmware::STUCK_AFTER.as_secs() / 60
                ),
                Step::Offline => "Installing. The Miniserver is offline.".into(),
                Step::Starting { firmware, .. } => {
                    came = Some(firmware.clone());
                    format!("Firmware {firmware} is installed. The program starts.")
                }
            };
            if *step == Step::Offline && away.is_none() {
                away = Some(app.hub.pause());
            }
            let waits = matches!(step, Step::Downloading { .. } | Step::Stuck { .. });
            app.upkeep.with(job.id, |job| {
                job.step = text;
                job.can_stop = waits;
            });
        },
        || {
            if started.elapsed() > UPDATE || job.stop.load(Ordering::SeqCst) {
                return None;
            }
            std::thread::sleep(app.upkeep.pace);
            // a fresh client: the restart drops connections and tokens
            let state = (cfg.client().ok())
                .and_then(|c| c.system_status().ok())
                .map(|s| (s.firmware, s.plc));
            Some(Look {
                elapsed: started.elapsed(),
                state,
            })
        },
    );
    drop(away);
    match (after, came) {
        (Some(after), _) => Ok(End {
            done: format!("Firmware {after} is installed, and the program runs."),
            ..End::default()
        }),
        (None, Some(came)) => bail!(
            "Firmware {came} is installed, but the program does not run. Look at the log below."
        ),
        (None, None) if job.stop.load(Ordering::SeqCst) => Ok(End {
            done: format!(
                "loxli no longer waits. The Miniserver still works with {before}, and can restart with the new firmware at any time."
            ),
            ..End::default()
        }),
        (None, None) => bail!(
            "The Miniserver did not come back with a new firmware within {} minutes. Look at the log below.",
            UPDATE.as_secs() / 60
        ),
    }
}

// ── Restart ───────────────────────────────────────────────────────────────────

pub async fn restart(State(app): S, Json(yes): Json<Yes>) -> Api {
    ready(&app)?;
    if !yes.confirmed {
        let q = Question::new(
            "Restart",
            "Restart the Miniserver?".into(),
            "For some minutes, switches, automations and the app do not work. Blocks that do not remember their state start anew.",
        );
        return Ok(Json(json!({ "ask": q })));
    }
    let job = begin(&app, Kind::Restart, "The Miniserver restarts", false)?;
    let a = app.clone();
    tokio::spawn(async move {
        quiet(&a).await;
        let (id, b) = (job.id, a.clone());
        let end = tokio::task::spawn_blocking(move || {
            let _away = b.hub.pause();
            let ms = (b.miniserver)();
            ms.reboot()?;
            ms.wait_until_up()?;
            Ok(End {
                done: "The Miniserver is back.".into(),
                ..End::default()
            })
        })
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
        finish(&a, id, end);
    });
    Ok(state(State(app)).await)
}
