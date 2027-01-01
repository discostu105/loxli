//! `loxli web`: the web UI.
//!
//! The pages are a React app (`web/`), built into `src/web/dist/` and compiled
//! into the binary. They read JSON from `/api/` and follow `/api/events`
//! (server-sent events). Edits collect in a draft; saving it pushes the project
//! to the Miniserver.

mod act;
mod ai;
mod asking;
mod blocks;
mod changes;
mod create;
mod day;
mod devices;
mod editor;
mod finder;
mod groups;
mod guard;
mod history;
mod hub;
mod journal;
mod kind_words;
mod live;
mod map;
mod moods;
mod notices;
mod outside;
mod pages;
mod pairing;
mod parts;
mod people;
mod pressed;
mod rights;
mod rules;
mod save;
mod setting_words;
mod settings;
mod simulate;
mod source;
mod sun;
mod switches;
mod system;
mod telemetry;
mod wiring;
use opentelemetry::logs::Severity;
mod tiles;
mod trace;
mod tryout;
mod upkeep;
mod upstream;
mod users;
mod workspace;

#[cfg(test)]
mod automation_tests;
#[cfg(test)]
mod day_tests;
#[cfg(test)]
mod finder_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod pressed_tests;
#[cfg(test)]
mod settings_tests;
#[cfg(test)]
mod simulate_tests;
#[cfg(test)]
mod switches_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tiles_tests;
#[cfg(test)]
mod wiring_tests;

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use clap::Subcommand;
use loxone_config::LoxoneDoc;
use loxone_config::project::Project;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::config_push::Miniserver;
use crate::run_context::RunContext;
use hub::Hub;
use outside::Outside;
use upstream::Choices;
use workspace::{Draft, Workspace};

#[derive(Subcommand)]
pub enum WebCmd {
    /// Serve the web UI
    #[command(
        after_help = "Examples:\n  loxli web serve                                   # http://127.0.0.1:8480\n  LOX_WEB_PASSWORD=… loxli web serve --listen 0.0.0.0:8480\n  loxli web serve --project ~/my-house              # show this project's Lox Logic files"
    )]
    Serve {
        /// Address and port to listen on
        #[arg(long, default_value = "127.0.0.1:8480", value_name = "ADDR")]
        listen: SocketAddr,
        /// Password for the login. Required unless it listens on this computer only
        #[arg(
            long,
            env = "LOX_WEB_PASSWORD",
            hide_env_values = true,
            value_name = "PASSWORD"
        )]
        password: Option<String>,
        /// Lox Logic project whose source to show (default: lox.toml here, else the Miniserver's program)
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
        /// OpenAI-compatible API for the assistant, up to /chat/completions. The key comes from LOX_WEB_AI_KEY
        #[arg(long, env = "LOX_WEB_AI_URL", value_name = "URL")]
        ai_url: Option<String>,
        /// Language model of the assistant
        #[arg(long, env = "LOX_WEB_AI_MODEL", value_name = "MODEL")]
        ai_model: Option<String>,
        /// How to send the key of the assistant
        #[arg(long, env = "LOX_WEB_AI_AUTH", value_enum, default_value = "bifrost")]
        ai_auth: ai::llm::Auth,
        /// Language model that understands speech, to speak to the assistant
        #[arg(long, env = "LOX_WEB_AI_SPEECH_MODEL", value_name = "MODEL")]
        ai_speech_model: Option<String>,
        /// Traces and logs also hold what you and the assistant say. OTEL_EXPORTER_OTLP_ENDPOINT sends traces, metrics and logs
        #[arg(long, env = "LOX_WEB_TRACE_CONTENT")]
        trace_content: bool,
    },
}

pub fn cmd_web(ctx: &RunContext, action: WebCmd) -> Result<()> {
    let WebCmd::Serve {
        listen,
        password,
        project,
        ai_url,
        ai_model,
        ai_auth,
        ai_speech_model,
        trace_content,
    } = action;
    let mut ai = ai::llm::Settings::new(
        ai_url,
        ai_model,
        std::env::var("LOX_WEB_AI_KEY").ok(),
        ai_auth,
    )?;
    if let Some(s) = &mut ai {
        s.speech = ai_speech_model.filter(|m| !m.trim().is_empty());
    }
    let password = password.filter(|p| !p.is_empty());
    if password.is_none() && !listen.ip().is_loopback() {
        bail!(
            "Anyone on the network could open the web UI. Set a password in LOX_WEB_PASSWORD, or listen on 127.0.0.1."
        );
    }
    let project = match project {
        Some(dir) => {
            Some(Project::find(&dir).with_context(|| format!("No lox.toml in {}", dir.display()))?)
        }
        None => Project::find(std::path::Path::new(".")),
    };
    let project = project
        .map(|f| -> Result<PathBuf> {
            let f = std::fs::canonicalize(f)?;
            Project::load(&f)?;
            Ok(f)
        })
        .transpose()?;
    let telemetry = telemetry::Telemetry::new(trace_content)?;
    let cfg = Config::load()?;
    let mut client = cfg.client()?;
    let structure = client.get_structure()?.clone();
    let data = cfg.data_dir.join("web");
    let journal = journal::Journal::open(data.join("activity.jsonl"));
    let draft_file = data.join("draft.json");
    let hub = Arc::new(Hub::new(cfg, client, &structure, journal));
    let live = hub.clone();
    let app = Arc::new(App {
        hub,
        login: password.map(|p| Login::open(p, data.join(SESSIONS_FILE))),
        project,
        miniserver: Box::new(move || Box::new(live::Live::new(live.clone()))),
        draft: Mutex::new(Draft::load(&draft_file)?),
        busy: Arc::default(),
        draft_file,
        saving: Mutex::default(),
        outside: Mutex::default(),
        kept: Mutex::new(load_kept(&data.join(KEPT_FILE))?),
        ai: ai
            .map(|s| ai::Assistant::new(s, data.join("chats"), ai::Limits::default()))
            .transpose()?,
        trace: trace::Tracing::new(trace_content)?,
        trying: Default::default(),
        pairing: Default::default(),
        users: Default::default(),
        upkeep: Default::default(),
        history: history::History::open(data.join("saves.jsonl")),
    });

    let rt = tokio::runtime::Runtime::new()?;
    let end = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind(listen)
            .await
            .with_context(|| format!("Cannot listen on {listen}"))?;
        let url = format!("http://{}", listener.local_addr()?);
        if ctx.json {
            println!("{}", json!({ "url": url }));
        } else if !ctx.quiet {
            println!("▶  loxli web on {url}");
        }
        telemetry::send(
            Severity::Info,
            &format!("loxli web {} started", env!("CARGO_PKG_VERSION")),
        );
        tokio::spawn(app.hub.clone().follow());
        // Pages keep their event stream open, so a graceful shutdown would
        // wait for them.
        tokio::select! {
            r = axum::serve(listener, router(app.clone())) => r?,
            _ = stopped() => {}
        }
        tryout::stop(&app).await;
        app.hub.save().context("Cannot save the activity")
    });
    app.trace.close();
    telemetry.close();
    end
}

/// Ctrl+C, or SIGTERM from a container runtime.
async fn stopped() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

struct App {
    hub: Arc<Hub>,
    /// `None`: no password, on this computer only
    login: Option<Login>,
    /// lox.toml
    project: Option<PathBuf>,
    /// The Miniserver to save to
    miniserver: Box<dyn Fn() -> Box<dyn Miniserver> + Send + Sync>,
    draft: Mutex<Draft>,
    /// Locked while the draft changes or is saved
    busy: Arc<tokio::sync::Mutex<()>>,
    draft_file: PathBuf,
    saving: Mutex<Saving>,
    /// The last look for changes from outside
    outside: Mutex<Outside>,
    /// What the next save overwrites on the Miniserver, as somebody chose
    kept: Mutex<Vec<String>>,
    /// `None`: not set up
    ai: Option<ai::Assistant>,
    trace: trace::Tracing,
    /// The light somebody tries moods on
    trying: tokio::sync::Mutex<Option<tryout::Trying>>,
    /// The search for new devices
    pairing: pairing::Pairing,
    /// Reading the tag of a user
    users: users::Users,
    /// The backup, update or restart that runs
    upkeep: upkeep::Upkeep,
    /// What each save changed
    history: history::History,
}

impl App {
    fn project(&self) -> Result<PathBuf> {
        self.project.clone().context(
            "Changing things needs a Lox Logic project. Start `loxli web serve` in its directory, or with --project.",
        )
    }
}

/// The last save, for the pages.
#[derive(Default, Clone, Serialize)]
struct Saving {
    running: bool,
    step: String,
    error: Option<String>,
    warning: Option<String>,
}

type S = State<Arc<App>>;

fn router(app: Arc<App>) -> Router {
    let private = Router::new()
        .route("/house", get(house))
        .route("/events", get(events))
        .route("/activity", get(activity))
        .route("/why/{*uuid}", get(why))
        .route("/devices", get(devices))
        .route("/hardware", get(hardware))
        .route("/devices/{uuid}", get(get_device))
        .route("/devices/{uuid}/flash", post(devices::flash))
        .route(
            "/pairing",
            get(pairing::state)
                .post(pairing::search)
                .delete(pairing::stop),
        )
        .route("/pairing/places", get(pairing::places))
        .route(
            "/pairing/{id}/{serial}",
            get(pairing::form).post(pairing::pair),
        )
        .route("/pairing/{id}/{serial}/flash", post(pairing::flash))
        .route("/users", get(users::list).post(users::create))
        .route("/users/{uuid}", get(users::show).post(users::update))
        .route("/groups", get(get_groups).post(post_group))
        .route("/groups/{uuid}", get(get_group).put(put_group))
        .route("/groups/{uuid}/members", get(users::members))
        .route(
            "/tag",
            get(users::reading)
                .post(users::read_tag)
                .delete(users::stop_reading),
        )
        .route("/messages", get(notices::list))
        .route("/messages/{uuid}", post(notices::run))
        .route("/firewall", get(notices::firewall).post(notices::lift))
        .route("/upkeep", get(upkeep::state).delete(upkeep::stop))
        .route("/backups", get(upkeep::backups).post(upkeep::back_up))
        .route(
            "/backups/{name}",
            get(upkeep::download).delete(upkeep::delete),
        )
        .route("/firmware/check", post(upkeep::check))
        .route("/firmware/install", post(upkeep::install))
        .route("/restart", post(upkeep::restart))
        .route("/act/{uuid}", post(act::act))
        .route("/map", get(get_map))
        .route("/pages", get(get_pages))
        .route("/pages/{uuid}", get(get_page))
        .route("/block/{uuid}", get(get_block))
        .route("/source", get(source))
        .route("/source/{*uuid}", get(source_of))
        .route("/moods/{uuid}", get(get_moods).put(put_moods))
        .route(
            "/try/{id}",
            post(tryout::start).put(tryout::show).delete(tryout::end),
        )
        .route("/draft", get(get_draft).delete(discard))
        .route("/draft/day", get(get_simulated))
        .route("/switches", get(get_switches))
        .route("/pressed", get(get_pressed))
        .route("/pressed/finder", post(post_finder).delete(delete_finder))
        .route("/switches/{uuid}", axum::routing::put(put_switch))
        .route("/switches/{panel}/face", get(get_face))
        .route(
            "/switches/{panel}/tiles/{index}",
            axum::routing::put(put_tile),
        )
        .route("/blocks", get(get_blocks).post(post_block))
        .route("/icons", get(get_icons))
        .route("/icons/{name}", get(get_icon))
        .route("/settings/{uuid}", get(get_settings).put(put_settings))
        .route("/connections", axum::routing::put(put_connections))
        .route("/connections/{uuid}", get(get_connections))
        .route("/kinds", get(get_kinds))
        .route("/blocks/{uuid}", axum::routing::delete(delete_block))
        .route("/settings/{uuid}/rights", axum::routing::put(put_rights))
        .route("/automations", get(get_automations).post(post_rule))
        .route(
            "/automations/{id}",
            axum::routing::put(put_rule).delete(delete_rule),
        )
        .route("/schedules/{id}", axum::routing::put(put_schedule))
        .route("/day/{uuid}", get(get_day).put(put_day))
        .route("/save", get(save_state).post(save_draft))
        .route("/outside", get(get_outside).post(settle))
        .route("/outside/check", post(check))
        .route("/outside/app", post(take_app))
        .route("/saves", get(saves))
        .route("/saves/{commit}", get(get_save))
        .route("/saves/{commit}/undo", post(undo))
        .route("/system", get(system::get_system))
        .route("/system/log", get(system::get_log))
        .route("/attention", get(system::get_attention))
        .route("/curve/{uuid}", get(system::get_curve))
        .route("/energy", get(system::get_energy))
        .route("/energy/history", get(system::get_energy_history))
        .route("/lint", get(system::get_lint))
        .merge(editor::routes())
        .layer(middleware::from_fn_with_state(app.clone(), require_login));
    let api = Router::new()
        .route("/session", get(session))
        .route("/login", post(login))
        .merge(private)
        .merge(ai::routes(&app))
        .fallback(|| async { (StatusCode::NOT_FOUND, Json(json!({"error": "not found"}))) });
    Router::new()
        .nest("/api", api)
        .fallback(asset)
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .layer(middleware::from_fn_with_state(
            app.clone(),
            telemetry::observe,
        ))
        .with_state(app)
}

// ── Access ────────────────────────────────────────────────────────────────────

const COOKIE: &str = "lox_web";
/// From the last visit
const SESSION_SECS: u64 = 90 * 24 * 3600;
const RENEW_SECS: u64 = 24 * 3600;
const SESSIONS_FILE: &str = "sessions.json";
const WRONG_PASSWORD_DELAY: Duration = Duration::from_secs(1);

struct Login {
    password: String,
    /// When each session ends, by the hash of its token
    sessions: Mutex<HashMap<String, u64>>,
    /// Keeps the sessions across restarts
    file: PathBuf,
    /// One attempt at a time, so guessing cannot run in parallel
    attempt: tokio::sync::Mutex<()>,
}

fn digest(s: &str) -> [u8; 32] {
    Sha256::digest(s.as_bytes()).into()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Login {
    fn open(password: String, file: PathBuf) -> Login {
        let sessions = match std::fs::read(&file) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                telemetry::log_warn!("Cannot read {}, log in again: {e}", file.display());
                HashMap::new()
            }),
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    telemetry::log_warn!("Cannot read {}, log in again: {e}", file.display());
                }
                HashMap::new()
            }
        };
        Login {
            password,
            sessions: Mutex::new(sessions),
            file,
            attempt: tokio::sync::Mutex::default(),
        }
    }

    /// With the password in it, a new password ends all sessions. The token is
    /// random, so the hash does not give the password away.
    fn key(&self, token: &str) -> String {
        hex::encode(digest(&format!("{token}:{}", self.password)))
    }

    /// Start or renew a session.
    fn keep(&self, token: &str) {
        let mut sessions = self.sessions.lock().unwrap();
        let now = now();
        sessions.retain(|_, end| *end > now);
        sessions.insert(self.key(token), now + SESSION_SECS);
        let saved = || -> Result<()> {
            if let Some(dir) = self.file.parent() {
                loxone_client::private_file::create_dir_all(dir)?;
            }
            loxone_client::private_file::write(&self.file, &serde_json::to_vec(&*sessions)?)?;
            Ok(())
        };
        // the session still lasts until a restart
        if let Err(e) = saved() {
            telemetry::log_warn!("Cannot save the login to {}: {e:#}", self.file.display());
        }
    }

    /// A session token for the right password.
    fn enter(&self, password: &str) -> Option<String> {
        // comparing hashes: the time it takes says nothing about the password
        if digest(password) != digest(&self.password) {
            return None;
        }
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        self.keep(&token);
        Some(token)
    }

    /// The token of a valid session, and when it ends.
    fn session<'a>(&self, headers: &'a HeaderMap) -> Option<(&'a str, u64)> {
        let now = now();
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
            .find_map(|t| {
                let end = *self.sessions.lock().unwrap().get(&self.key(t))?;
                (end > now).then_some((t, end))
            })
    }

    fn knows(&self, headers: &HeaderMap) -> bool {
        self.session(headers).is_some()
    }
}

fn cookie(token: &str, headers: &HeaderMap) -> [(header::HeaderName, String); 1] {
    let https = headers
        .get("x-forwarded-proto")
        .is_some_and(|p| p == "https");
    let secure = if https { "; Secure" } else { "" };
    [(
        header::SET_COOKIE,
        format!(
            "{COOKIE}={token}; Path=/; Max-Age={SESSION_SECS}; HttpOnly; SameSite=Strict{secure}"
        ),
    )]
}

/// Without a password only this computer may connect. A website can point a
/// name of its own at 127.0.0.1, so the name asked for must be local too.
fn local_name(headers: &HeaderMap, uri: &Uri) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .or_else(|| uri.authority().map(|a| a.as_str()))
        .unwrap_or_default();
    let name = match host.strip_prefix('[').and_then(|h| h.split_once(']')) {
        Some((v6, _)) => v6,
        None => host.split(':').next().unwrap_or_default(),
    };
    name == "localhost" || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Whether a request that changes something comes from our own pages. Other
/// websites can make the browser send one, and it would carry no password
/// when there is none.
fn same_site(headers: &HeaderMap) -> bool {
    let text = |k: &str| headers.get(k).and_then(|v| v.to_str().ok());
    if text("sec-fetch-site").is_some_and(|s| s != "same-origin") {
        return false;
    }
    match text("origin") {
        Some(o) => {
            let host = o.split_once("://").map(|(_, h)| h);
            host.is_some() && host == text("host")
        }
        // not a browser
        None => true,
    }
}

/// For every request: who may ask, and what the browser may do with the answer.
async fn guard(State(app): S, req: Request, next: Next) -> Response {
    if app.login.is_none() && !local_name(req.headers(), req.uri()) {
        return (StatusCode::FORBIDDEN, "Open this page as localhost.").into_response();
    }
    if !req.method().is_safe() && !same_site(req.headers()) {
        return (StatusCode::FORBIDDEN, "Another website sent this request.").into_response();
    }
    let api = req.uri().path().starts_with("/api/");
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    for (k, v) in [
        (
            "content-security-policy",
            // CodeMirror adds its styles at run time
            "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        ),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
    ] {
        h.insert(k, HeaderValue::from_static(v));
    }
    if api {
        h.entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
    }
    res
}

async fn require_login(State(app): S, req: Request, next: Next) -> Response {
    if app.login.as_ref().is_some_and(|l| !l.knows(req.headers())) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "not logged in"})),
        )
            .into_response();
    }
    next.run(req).await
}

/// Whether the browser is logged in. Pages ask when they open, which renews
/// the session.
async fn session(State(app): S, headers: HeaderMap) -> Response {
    let Some(login) = &app.login else {
        return Json(json!({"ok": true})).into_response();
    };
    let Some((token, end)) = login.session(&headers) else {
        return Json(json!({"ok": false})).into_response();
    };
    if end < now() + SESSION_SECS - RENEW_SECS {
        login.keep(token);
    }
    (cookie(token, &headers), Json(json!({"ok": true}))).into_response()
}

#[derive(Deserialize)]
struct LoginBody {
    password: String,
}

async fn login(State(app): S, headers: HeaderMap, Json(body): Json<LoginBody>) -> Response {
    let Some(login) = &app.login else {
        return Json(json!({"ok": true})).into_response();
    };
    let _one = login.attempt.lock().await;
    let Some(token) = login.enter(&body.password) else {
        tokio::time::sleep(WRONG_PASSWORD_DELAY).await;
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "wrong password"})),
        )
            .into_response();
    };
    (cookie(&token, &headers), Json(json!({"ok": true}))).into_response()
}

// ── Pages ─────────────────────────────────────────────────────────────────────

macro_rules! assets {
    ($($name:literal => $type:literal),* $(,)?) => {
        &[$(($name, $type, include_bytes!(concat!("dist/", $name)))),*]
    };
}

const ASSETS: &[(&str, &str, &[u8])] = assets! {
    "index.html" => "text/html; charset=utf-8",
    "app.js" => "text/javascript; charset=utf-8",
    "app.css" => "text/css; charset=utf-8",
    "sans.woff2" => "font/woff2",
    "mono.woff2" => "font/woff2",
    "icon.svg" => "image/svg+xml",
    "manifest.webmanifest" => "application/manifest+json",
};

/// The file asked for. Any other path is a page of the app.
async fn asset(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (_, kind, bytes) = ASSETS.iter().find(|a| a.0 == path).unwrap_or(&ASSETS[0]);
    let tag = format!("\"{}\"", hex::encode(&Sha256::digest(bytes)[..8]));
    let head = [
        (header::CONTENT_TYPE, kind.to_string()),
        (header::ETAG, tag.clone()),
        (header::CACHE_CONTROL, "no-cache".to_string()),
    ];
    if headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|t| t.as_bytes() == tag.as_bytes())
    {
        return (StatusCode::NOT_MODIFIED, head).into_response();
    }
    (head, *bytes).into_response()
}

// ── API ───────────────────────────────────────────────────────────────────────

struct Failure(StatusCode, anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure(StatusCode::BAD_GATEWAY, e.into())
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": format!("{:#}", self.1)}))).into_response()
    }
}

type Api = std::result::Result<Json<Value>, Failure>;

async fn house(State(app): S) -> Json<Value> {
    Json(app.hub.snapshot())
}

async fn events(
    State(app): S,
) -> Sse<impl futures_util::Stream<Item = std::result::Result<Event, std::convert::Infallible>>> {
    use tokio::sync::broadcast::error::RecvError;
    let stream = futures_util::stream::unfold(app.hub.subscribe(), |mut rx| async move {
        let event = match rx.recv().await {
            Ok((name, data)) => Event::default().event(name).data(data),
            // too slow, so messages are missing: load everything again
            Err(RecvError::Lagged(_)) => Event::default().event("house").data("null"),
            Err(RecvError::Closed) => return None,
        };
        Some((Ok(event), rx))
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(20)))
}

#[derive(Deserialize)]
struct ActivityQuery {
    room: Option<String>,
    control: Option<String>,
    limit: Option<usize>,
}

async fn activity(State(app): S, Query(q): Query<ActivityQuery>) -> Json<Value> {
    let controls = match (q.control, q.room) {
        (Some(c), _) => Some(HashSet::from([c])),
        (None, Some(room)) => Some(
            app.hub.house().json["controls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["room"] == room)
                .filter_map(|c| c["uuid"].as_str().map(str::to_string))
                .collect(),
        ),
        (None, None) => None,
    };
    let finder = app.hub.house().finder.clone();
    let journal = app.hub.journal.lock().unwrap();
    let latest = journal.latest(controls.as_ref(), q.limit.unwrap_or(300).min(5000));
    let mut all: Vec<journal::Record> = (latest.into_iter())
        .filter(|r| Some(&r.control) != finder.as_ref())
        .cloned()
        .collect();
    // its login has a name that says nothing to the others in the house
    let me = &app.hub.cfg.user;
    for r in &mut all {
        if r.entry.trigger_type == "user" && &r.entry.trigger == me {
            r.entry.trigger = format!("{me} (loxli)");
        }
    }
    Json(json!(all))
}

/// What is wired to a control, and which blocks its latest triggers are.
async fn why(State(app): S, Path(uuid): Path<String>) -> Api {
    let program = app.hub.program().await?;
    let names = names(&app);
    let wires = devices::wires(&program.logic);
    let triggers: HashMap<String, Value> = {
        let journal = app.hub.journal.lock().unwrap();
        journal
            .latest(Some(&HashSet::from([uuid.clone()])), 50)
            .iter()
            .filter_map(|r| r.entry.trigger_uuid.clone())
            .filter(|t| program.logic.blocks.contains_key(t))
            .map(|t| {
                let key = devices::key_of(&program.logic, &wires, &t);
                let block = json!(program.logic.block_ref(key, None));
                (t, block)
            })
            .collect()
    };
    Ok(Json(json!({
        "wiring": program.logic.wiring_view(&uuid, false, None),
        "triggers": triggers,
        "from": devices::sources(&program.logic, &wires, &names, &uuid),
        "to": devices::effects(&program.logic, &wires, &names, &uuid),
    })))
}

async fn devices(State(app): S) -> Api {
    use crate::hardware;
    let program = app.hub.program().await?;
    let devices = app
        .hub
        .with_client(move |c| {
            let doc = LoxoneDoc::parse(&program.bytes)?;
            Ok(hardware::compare(
                &hardware::read_live(c)?,
                &hardware::program_devices(&doc),
            ))
        })
        .await?;
    Ok(Json(json!(devices)))
}

#[derive(Deserialize)]
struct HardwareQuery {
    #[serde(default)]
    by: crate::hardware_tree::By,
}

/// All the hardware as a tree. Without an answer of the Miniserver it is
/// there too, without the status.
async fn hardware(State(app): S, Query(q): Query<HardwareQuery>) -> Api {
    use crate::hardware_tree;
    let program = app.hub.program().await?;
    let names = names(&app);
    let live = app.hub.with_client(crate::hardware::read_live).await;
    let asked = live.as_ref().err().map(|e| format!("{e:#}"));
    let tree = blocking(move || {
        let doc = LoxoneDoc::parse(&program.bytes)?;
        let tree = hardware_tree::tree(&doc, live.ok().as_deref(), &names)?;
        let tree = hardware_tree::without_system(tree);
        Ok(hardware_tree::grouped(tree, q.by))
    })
    .await?;
    Ok(Json(json!({
        "tree": tree,
        "functions": hardware_tree::Function::labels(),
        "no_status": asked,
    })))
}

async fn get_device(State(app): S, Path(uuid): Path<String>) -> Api {
    let names = names(&app);
    match of_program(&app, move |now, _| devices::view(now, &names, &uuid)).await? {
        Some(d) => Ok(Json(json!(d))),
        None => Err(Failure(
            StatusCode::NOT_FOUND,
            anyhow::anyhow!("The program has no such device."),
        )),
    }
}

/// The source files, and whether they are a project's.
async fn files(app: &App) -> Result<(bool, Vec<source::File>)> {
    if let Some(p) = app.project.clone() {
        let draft = app.draft.lock().unwrap().clone();
        let files = tokio::task::spawn_blocking(move || {
            // a draft that no longer fits is reported where it is edited
            let ws =
                Workspace::open(&p, &draft).or_else(|_| Workspace::open(&p, &Draft::default()))?;
            let files = ws.files.into_iter();
            anyhow::Ok(
                files
                    .map(|(name, text)| source::File { name, text })
                    .collect(),
            )
        })
        .await??;
        return Ok((true, files));
    }
    let program = app.hub.program().await?;
    let files = tokio::task::spawn_blocking(move || program.logic.all_sources()).await??;
    Ok((
        false,
        files
            .into_iter()
            .map(|(name, text)| source::File { name, text })
            .collect(),
    ))
}

async fn source(State(app): S) -> Api {
    let (project, files) = files(&app).await?;
    Ok(Json(json!({"project": project, "files": files})))
}

async fn source_of(State(app): S, Path(uuid): Path<String>) -> Api {
    let (_, mut files) = files(&app).await?;
    files.retain(|f| !source::is_program(&f.name));
    let place = match &app.project {
        Some(p) => Project::load(p)
            .ok()
            .and_then(|p| std::fs::read(p.lock).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .and_then(|lock| source::lock_slug(&lock, &uuid))
            .and_then(|slug| source::locate(&files, &slug)),
        None => source::locate_decompiled(&app.hub.program().await?.logic, &files, &uuid),
    };
    let file = place
        .as_ref()
        .and_then(|p| files.iter().find(|f| f.name == p.file));
    Ok(Json(json!({"place": place, "file": file})))
}

// ── The pages of Loxone Config ────────────────────────────────────────────────

/// Show something of the program with the draft, and of the one without it.
async fn of_program<T: Send + 'static>(
    app: &App,
    f: impl FnOnce(&LoxoneDoc, Option<&LoxoneDoc>) -> Result<T> + Send + 'static,
) -> std::result::Result<T, Failure> {
    let Some(project) = app.project.clone() else {
        let program = app.hub.program().await?;
        return blocking(move || f(&LoxoneDoc::parse(&program.bytes)?, None)).await;
    };
    let draft = app.draft.lock().unwrap().clone();
    blocking(move || {
        let was = Workspace::open(&project, &Draft::default()).and_then(|w| w.compile());
        if draft.files.is_empty() {
            return f(&was?.doc, None);
        }
        // a running save has written the draft already
        let now = Workspace::open(&project, &draft).and_then(|w| w.compile());
        match (now, was) {
            (Ok(now), Ok(was)) => f(&now.doc, Some(&was.doc)),
            // what does not compile is reported where it is edited
            (Ok(p), Err(_)) | (Err(_), Ok(p)) => f(&p.doc, None),
            (Err(e), _) => Err(e),
        }
    })
    .await
}

async fn get_pages(State(app): S) -> Api {
    let list = of_program(&app, |now, was| Ok(json!(pages::list(now, was)))).await?;
    Ok(Json(list))
}

async fn get_page(State(app): S, Path(uuid): Path<String>) -> Api {
    match of_program(&app, move |now, was| pages::page(now, was, &uuid)).await? {
        Some(p) => Ok(Json(json!(p))),
        None => Err(Failure(
            StatusCode::NOT_FOUND,
            anyhow::anyhow!("This page does not exist."),
        )),
    }
}

async fn get_map(State(app): S) -> Api {
    if let Some(project) = app.project.clone() {
        let draft = app.draft.lock().unwrap().clone();
        let map = blocking(move || {
            // a draft that does not compile is reported where it is edited
            let now = Workspace::open(&project, &draft).and_then(|w| Ok((w.compile()?, w)));
            let (c, ws) = match now {
                Ok(it) => it,
                Err(_) => {
                    let ws = Workspace::open(&project, &Draft::default())?;
                    (ws.compile()?, ws)
                }
            };
            let files: Vec<source::File> = (ws.files.into_iter())
                .filter(|(name, _)| !source::is_program(name))
                .map(|(name, text)| source::File { name, text })
                .collect();
            let was = (!draft.files.is_empty()).then_some(&c.base);
            map::of_project(&c.doc, was, &c.lock, &files)
        })
        .await?;
        return Ok(Json(json!(map)));
    }
    let program = app.hub.program().await?;
    let map = blocking(move || {
        let files: Vec<source::File> = (program.logic.all_sources()?.into_iter())
            .map(|(name, text)| source::File { name, text })
            .collect();
        let doc = LoxoneDoc::parse(&program.bytes)?;
        map::build(&doc, None, &program.logic, &files, |uuid| {
            source::locate_decompiled(&program.logic, &files, uuid)
        })
    })
    .await?;
    Ok(Json(json!(map)))
}

/// What a block is wired to.
async fn get_block(State(app): S, Path(uuid): Path<String>) -> Api {
    let wiring = of_program(&app, move |now, _| {
        Ok(json!(
            crate::logic::Logic::parse(&now.to_bytes())?.wiring_view(&uuid, false, None)
        ))
    })
    .await?;
    Ok(Json(wiring))
}

// ── Changing things ───────────────────────────────────────────────────────────

/// A change that cannot be made as asked.
fn refused(e: anyhow::Error) -> Failure {
    Failure(StatusCode::UNPROCESSABLE_ENTITY, e)
}

/// The right to change the draft, which a running save has.
fn idle(app: &App) -> std::result::Result<tokio::sync::OwnedMutexGuard<()>, Failure> {
    app.busy.clone().try_lock_owned().map_err(|_| busy())
}

fn busy() -> Failure {
    Failure(
        StatusCode::CONFLICT,
        anyhow::anyhow!("loxli or its assistant is busy with your changes. Try again in a moment."),
    )
}

/// How long an edit waits for its turn. Comparing with the Miniserver takes a
/// few seconds, a save and the assistant take longer.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 10 });

fn set_draft(app: &App, draft: Draft) -> Result<()> {
    draft.store(&app.draft_file)?;
    *app.draft.lock().unwrap() = draft;
    editor::next_revision();
    ai::drafted(app);
    app.hub.send("draft", &Value::Null);
    Ok(())
}

/// Work on the project off the async workers.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> std::result::Result<T, Failure> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r)
        .map_err(refused)
}

fn control(app: &App, uuid: &str) -> Value {
    app.hub.house().json["controls"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["uuid"] == uuid)
        .cloned()
        .unwrap_or_default()
}

/// What the app calls the controls.
fn names(app: &App) -> HashMap<String, String> {
    app.hub.house().json["controls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some((c["uuid"].as_str()?.into(), c["name"].as_str()?.into())))
        .collect()
}

async fn get_moods(State(app): S, Path(uuid): Path<String>) -> Api {
    let project = app.project().map_err(refused)?;
    let draft = app.draft.lock().unwrap().clone();
    let structure = control(&app, &uuid);
    let view = blocking(move || {
        let ws = Workspace::open(&project, &draft)?;
        let compiled = ws.compile()?;
        moods::view(&ws, &compiled, &uuid, &structure)
    })
    .await?;
    Ok(Json(json!(view)))
}

async fn put_moods(
    State(app): S,
    Path(uuid): Path<String>,
    Json(edits): Json<Vec<moods::MoodEdit>>,
) -> Api {
    change(&app, move |ws, c| moods::edit(ws, c, &uuid, &edits)).await
}

/// Look at the project with its draft, or without one at the running program.
async fn looked<T: Serialize + Send + 'static>(
    app: &App,
    view: impl FnOnce(
        &loxone_config::LoxoneDoc,
        Option<(&Workspace, &workspace::Compiled)>,
    ) -> Result<T>
    + Send
    + 'static,
) -> Api {
    Ok(Json(json!(seen(app, view).await?)))
}

/// Something of the program as the draft has it, or as the Miniserver runs it.
async fn seen<T: Send + 'static>(
    app: &App,
    view: impl FnOnce(
        &loxone_config::LoxoneDoc,
        Option<(&Workspace, &workspace::Compiled)>,
    ) -> Result<T>
    + Send
    + 'static,
) -> std::result::Result<T, Failure> {
    match app.project.clone() {
        Some(project) => {
            let draft = app.draft.lock().unwrap().clone();
            blocking(move || {
                let ws = Workspace::open(&project, &draft)?;
                let c = ws.compile()?;
                view(&c.doc, Some((&ws, &c)))
            })
            .await
        }
        None => {
            let program = app.hub.program().await?;
            blocking(move || view(&LoxoneDoc::parse(&program.bytes)?, None)).await
        }
    }
}

/// The picture of a panel's face, as the program file has it.
async fn get_face(
    State(app): S,
    Path(panel): Path<String>,
) -> std::result::Result<Response, Failure> {
    let png = seen(&app, move |doc, _| Ok(tiles::picture(doc, &panel))).await?;
    Ok(match png {
        Some(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    })
}

#[derive(Deserialize)]
struct PressedQuery {
    after: Option<u64>,
}

/// The keys nothing reports when they are pressed, and those of them that
/// lead to the key finder: all of them once it runs.
fn silent_keys(
    doc: &LoxoneDoc,
    names: &HashMap<String, String>,
    with_history: &[String],
) -> Result<(Vec<String>, Vec<String>)> {
    let logic = crate::logic::Logic::parse(&doc.to_bytes())?;
    let fed = finder::fed(&logic);
    let silent = finder::silent(doc, names, with_history)?;
    let (led, free) = silent.into_iter().partition(|k| fed.contains(k));
    Ok((free, led))
}

/// The keys that were pressed on the wall since the sign `after`. Without
/// `after`: the number of the latest sign, to count from, how many keys a
/// press cannot find (`silent`), and how many of those can be found once the
/// draft with the key finder is saved (`soon`).
async fn get_pressed(State(app): S, Query(q): Query<PressedQuery>) -> Api {
    let (seq, signs) = app.hub.heard(q.after);
    if q.after.is_none() {
        let names = names(&app);
        let house = app.hub.house();
        let (history, runs) = (house.with_history.clone(), house.finder.is_some());
        let (free, led) = seen(&app, move |doc, _| silent_keys(doc, &names, &history)).await?;
        let (silent, soon) = match runs {
            true => (free.len(), 0),
            false => (free.len() + led.len(), led.len()),
        };
        return Ok(Json(json!({
            "seq": seq, "keys": [], "others": [],
            "silent": silent, "soon": soon, "finder": runs,
            "project": app.project.is_some(),
        })));
    }
    let found = if signs.is_empty() {
        pressed::Pressed::default()
    } else {
        // the keys are those of the page, with the draft
        let names = names(&app);
        seen(&app, move |doc, _| pressed::resolve(doc, &names, &signs)).await?
    };
    Ok(Json(
        json!({"seq": seq, "keys": found.keys, "others": found.others}),
    ))
}

/// Lead every key that nothing reports to the key finder, in the draft.
async fn post_finder(State(app): S) -> Api {
    let names = names(&app);
    let history = app.hub.house().with_history.clone();
    change(&app, move |ws, c| {
        let (free, led) = silent_keys(&c.doc, &names, &history)?;
        let keys: Vec<String> = led.into_iter().chain(free).collect();
        finder::edit(ws, c, &keys)
    })
    .await
}

async fn delete_finder(State(app): S) -> Api {
    change(&app, finder::remove).await
}

async fn get_switches(State(app): S) -> Api {
    let names = names(&app);
    looked(&app, move |doc, source| {
        switches::drafted(doc, source, &names)
    })
    .await
}

async fn get_settings(State(app): S, Path(uuid): Path<String>) -> Api {
    let names = names(&app);
    looked(&app, move |doc, source| {
        settings::view(doc, source, &uuid, &names)
    })
    .await
}

/// What the icons of the app are called.
async fn get_icons() -> Json<Vec<&'static str>> {
    Json(loxone_config::icons::search(""))
}

/// The picture of an icon. The Miniserver has them all.
async fn get_icon(
    State(app): S,
    Path(name): Path<String>,
) -> std::result::Result<Response, Failure> {
    if !loxone_config::icons::search(&name).contains(&name.as_str()) {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let path = format!("/IconsFilled/{name}.svg");
    let svg = (app.hub.with_client(move |c| Ok(c.get_bytes(&path)?)).await).map_err(refused)?;
    // the Miniserver sends its files packed, whether one asks for that or not
    let packed = svg.starts_with(&[0x1f, 0x8b]);
    let mut r = svg.into_response();
    let mut head = |name, value| {
        r.headers_mut()
            .insert(name, HeaderValue::from_static(value))
    };
    head(header::CONTENT_TYPE, "image/svg+xml");
    head(header::CACHE_CONTROL, "private, max-age=604800");
    if packed {
        head(header::CONTENT_ENCODING, "gzip");
    }
    Ok(r)
}

async fn get_blocks(State(app): S) -> Api {
    let names = names(&app);
    looked(&app, move |doc, source| {
        let was = source.map(|(_, c)| &c.base);
        let logic = crate::logic::Logic::parse(&doc.to_bytes())?;
        Ok(json!({"blocks": blocks::all(doc, was, &logic, &names)}))
    })
    .await
}

async fn get_connections(State(app): S, Path(uuid): Path<String>) -> Api {
    let names = names(&app);
    looked(&app, move |doc, source| {
        wiring::view(doc, source, &uuid, &names)
    })
    .await
}

async fn put_connections(State(app): S, Json(edit): Json<wiring::Edit>) -> Api {
    change(&app, move |ws, c| wiring::edit(ws, c, &edit)).await
}

/// What can be created.
async fn get_kinds(State(app): S) -> Api {
    let names = names(&app);
    looked(&app, move |doc, source| create::view(doc, source, &names)).await
}

async fn post_block(State(app): S, Json(new): Json<create::New>) -> Api {
    let uuid = changed(&app, move |ws, c| create::create(ws, c, &new)).await?;
    Ok(Json(json!({"ok": true, "uuid": uuid})))
}

async fn delete_block(State(app): S, Path(uuid): Path<String>) -> Api {
    change(&app, move |ws, c| create::delete(ws, c, &uuid)).await
}

async fn get_groups(State(app): S) -> Api {
    looked(&app, |doc, source| Ok(groups::list(doc, source))).await
}

async fn get_group(State(app): S, Path(uuid): Path<String>) -> Api {
    looked(&app, move |doc, source| groups::view(doc, source, &uuid)).await
}

async fn post_group(State(app): S, Json(new): Json<groups::Edit>) -> Api {
    let uuid = changed(&app, move |ws, c| groups::create(ws, c, &new)).await?;
    Ok(Json(json!({"ok": true, "uuid": uuid})))
}

async fn put_group(State(app): S, Path(uuid): Path<String>, Json(edit): Json<groups::Edit>) -> Api {
    let me = app.hub.cfg.user.clone();
    change(&app, move |ws, c| groups::edit(ws, c, &uuid, &edit, &me)).await
}

async fn get_automations(State(app): S) -> Api {
    let names = names(&app);
    looked(&app, move |doc, source| rules::view(doc, source, &names)).await
}

/// Change the source with `edit`, which refuses what it cannot do.
async fn change(
    app: &App,
    edit: impl FnOnce(&mut Workspace, &workspace::Compiled) -> Result<()> + Send + 'static,
) -> Api {
    changed(app, edit).await?;
    Ok(Json(json!({"ok": true})))
}

/// The same, with what `edit` returns.
async fn changed<T: Send + 'static>(
    app: &App,
    edit: impl FnOnce(&mut Workspace, &workspace::Compiled) -> Result<T> + Send + 'static,
) -> std::result::Result<T, Failure> {
    let project = app.project().map_err(refused)?;
    let _busy = (tokio::time::timeout(PATIENCE, app.busy.clone().lock_owned()).await)
        .map_err(|_| busy())?;
    let before = app.draft.lock().unwrap().clone();
    let (new, out) = blocking(move || {
        let mut ws = Workspace::open(&project, &before)?;
        let compiled = ws.compile()?;
        let out = edit(&mut ws, &compiled)?;
        // only what compiles gets into the draft
        ws.compile()?;
        Ok((ws.draft(), out))
    })
    .await?;
    set_draft(app, new)?;
    Ok(out)
}

async fn put_switch(
    State(app): S,
    Path(uuid): Path<String>,
    Json(acts): Json<Vec<switches::Act>>,
) -> Api {
    change(&app, move |ws, c| switches::edit(ws, c, &uuid, &acts)).await
}

async fn put_tile(
    State(app): S,
    Path((panel, index)): Path<(String, u32)>,
    Json(edits): Json<Vec<tiles::TileEdit>>,
) -> Api {
    change(&app, move |ws, c| tiles::edit(ws, c, &panel, index, &edits)).await
}

async fn put_settings(
    State(app): S,
    Path(uuid): Path<String>,
    Json(edits): Json<Vec<settings::SettingEdit>>,
) -> Api {
    change(&app, move |ws, c| settings::edit(ws, c, &uuid, &edits)).await
}

async fn put_rights(
    State(app): S,
    Path(uuid): Path<String>,
    Json(all): Json<Vec<rights::Right>>,
) -> Api {
    change(&app, move |ws, c| rights::edit(ws, c, &uuid, &all)).await
}

async fn post_rule(State(app): S, Json(edit): Json<rules::RuleEdit>) -> Api {
    change(&app, move |ws, c| rules::edit(ws, c, None, &edit)).await
}

async fn put_rule(State(app): S, Path(id): Path<String>, Json(edit): Json<rules::RuleEdit>) -> Api {
    change(&app, move |ws, c| rules::edit(ws, c, Some(&id), &edit)).await
}

async fn delete_rule(State(app): S, Path(id): Path<String>) -> Api {
    change(&app, move |ws, c| rules::delete(ws, c, &id)).await
}

async fn put_schedule(
    State(app): S,
    Path(id): Path<String>,
    Json(lines): Json<Vec<rules::Line>>,
) -> Api {
    change(&app, move |ws, c| rules::edit_schedule(ws, c, &id, &lines)).await
}

/// The times of day at which a blind moves.
async fn get_day(State(app): S, Path(uuid): Path<String>) -> Api {
    let names = names(&app);
    let today = now() as i64;
    looked(&app, move |doc, source| {
        let mut v = day::view(doc, source, &uuid, &names)?;
        // the place stays here: the pages get the two times only
        v.sun = sun::place(doc).and_then(|(lat, lon)| sun::rise_and_set(lat, lon, today));
        Ok(v)
    })
    .await
}

#[derive(Deserialize)]
struct DayEdit {
    edit: day::Edit,
    /// Minutes since midnight
    at: u16,
}

async fn put_day(State(app): S, Path(uuid): Path<String>, Json(body): Json<DayEdit>) -> Api {
    change(&app, move |ws, c| {
        day::edit(ws, c, &uuid, &body.edit, body.at)
    })
    .await
}

async fn get_draft(State(app): S) -> Api {
    let Some(project) = app.project.clone() else {
        return Ok(Json(json!({"files": {}, "changes": null, "error": null})));
    };
    let draft = app.draft.lock().unwrap().clone();
    if draft.files.is_empty() {
        return Ok(Json(json!({"files": {}, "changes": null, "error": null})));
    }
    let (d, p) = (draft.clone(), project.clone());
    let names = names(&app);
    let changes = blocking(move || {
        let compiled = Workspace::open(&p, &d)?.compile()?;
        Ok((
            moods::changes(&compiled, &names)?,
            outside::delicate(&compiled.base, &compiled.doc)?,
        ))
    })
    .await;
    Ok(Json(match changes {
        Ok((changes, delicate)) => {
            json!({"files": draft.files, "changes": changes, "delicate": delicate, "error": null})
        }
        Err(e) => {
            let (d, message) = (draft.clone(), editor::plain_error(&e.1));
            let m = message.clone();
            let place = blocking(move || Ok(editor::mistake(&project, &d, &m))).await?;
            json!({"files": draft.files, "changes": null, "error": message, "place": place})
        }
    }))
}

/// The names of the keys of wall switches, by their UUIDs.
fn key_names(doc: &LoxoneDoc, names: &HashMap<String, String>) -> HashMap<String, String> {
    let panels = switches::view(doc, None, names).map_or(Vec::new(), |v| v.panels);
    panels
        .into_iter()
        .flat_map(|p| {
            (p.keys.into_iter()).map(move |k| (k.uuid, format!("{} ({})", k.name, p.name)))
        })
        .collect()
}

/// What two programs do differently over a day, simulated.
fn day_of(was: &LoxoneDoc, now: &LoxoneDoc, names: &HashMap<String, String>) -> simulate::Day {
    let today = chrono::Local::now().date_naive();
    simulate::simulate(&simulate::Asked {
        was,
        now,
        names,
        keys: &key_names(now, names),
        rules: (rules::differing(was, now).into_iter())
            .map(|(_, title, _)| title)
            .collect(),
        day: (today - chrono::NaiveDate::default()).num_days(),
    })
}

/// What the draft does differently over a day.
async fn get_simulated(State(app): S) -> Api {
    let project = app.project().map_err(refused)?;
    let draft = app.draft.lock().unwrap().clone();
    let names = names(&app);
    let day = blocking(move || {
        let c = Workspace::open(&project, &draft)?.compile()?;
        Ok(day_of(&c.base, &c.doc, &names))
    })
    .await?;
    Ok(Json(json!(day)))
}

async fn discard(State(app): S) -> Api {
    let _busy = idle(&app)?;
    set_draft(&app, Draft::default())?;
    // without a draft there is nothing to clash with
    let clashed = !std::mem::take(&mut app.outside.lock().unwrap().files).is_empty();
    if clashed {
        app.hub.send("outside", &Value::Null);
    }
    Ok(Json(json!({"ok": true})))
}

async fn save_state(State(app): S) -> Json<Value> {
    Json(json!(*app.saving.lock().unwrap()))
}

fn progress(app: &App, s: Saving) {
    app.hub.send("save", &json!(s));
    *app.saving.lock().unwrap() = s;
}

/// Save in the background; the pages follow the `save` events.
fn start_save(
    app: Arc<App>,
    busy: tokio::sync::OwnedMutexGuard<()>,
    draft: Draft,
    subject: Option<String>,
    undoes: Option<String>,
    // changes of the app that somebody took over
    taken: Option<Outside>,
) -> Api {
    let project = app.project().map_err(refused)?;
    if let Some(why) = app.upkeep.stops_saves() {
        return Err(refused(anyhow::anyhow!(why)));
    }
    if draft.files.is_empty() && app.kept.lock().unwrap().is_empty() && taken.is_none() {
        return Err(refused(anyhow::anyhow!("There is nothing to save.")));
    }
    let span = app.trace.start("save", "CHAIN");
    span.count("files", draft.files.len() as u64);
    let started = std::time::Instant::now();
    let running = |step: &str| Saving {
        running: true,
        step: step.into(),
        ..Saving::default()
    };
    progress(&app, running("Starting"));
    tokio::spawn(async move {
        let _busy = busy;
        tryout::stop(&app).await;
        app.pairing.stop();
        let (a, s) = (app.clone(), span.clone());
        let done = tokio::task::spawn_blocking(move || {
            let ms = (a.miniserver)();
            let say = |step: &str| {
                s.event(step);
                progress(&a, running(step))
            };
            say("Looking for changes from outside");
            let (found, fitted) = outside::look(&*ms, &project, &draft, &Choices::new())?;
            if undoes.is_some() {
                if !found.files.is_empty() {
                    bail!("Somebody changed the same lines since.");
                }
            } else if fitted != draft {
                set_draft(&a, fitted.clone())?;
            }
            let draft = fitted;
            set_outside(&a, found.clone());
            if let Some(e) = &found.error {
                bail!("{e}");
            }
            let app_goes = taken
                .as_ref()
                .is_some_and(|t| t.same_app(&found) && found.app_can_go());
            if !found.settled() && !app_goes {
                bail!("Something changed outside your draft. Look at it first, then save again.");
            }
            let only_app = draft.files.is_empty() && a.kept.lock().unwrap().is_empty();
            if only_app && !app_goes {
                bail!("Nothing is left to save: somebody made the same changes.");
            }
            // the source names people as the program will
            let app = found.of_app().filter(|_| app_goes).unwrap_or_default();
            let draft = if app_goes {
                people::followed(&project, &draft, &app)?
            } else {
                draft
            };
            let compiled = (Workspace::open(&project, &draft)?)
                .with_app(app.clone())
                .compile()?;
            let changes = moods::changes(&compiled, &names(&a))?;
            let subject = match subject {
                Some(s) => s,
                None if only_app => "Take over changes from the app".into(),
                None => changes.subject(),
            };
            s.input(&subject);
            save::save(
                &found.reuse(&*ms),
                &project,
                &draft,
                &app,
                &subject,
                undoes.as_deref(),
                &say,
            )
            .inspect(|saved| {
                if let Some(commit) = &saved.commit {
                    a.history.record(commit, Some(&changes));
                }
                set_outside(&a, found.settled_by_save());
                match &undoes {
                    Some(commit) => ai::undone(&a, commit),
                    None => ai::saved(&a, &draft, saved.commit.as_deref()),
                }
            })
        })
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
        match &done {
            Ok(saved) => {
                span.ok();
                if let Some(w) = &saved.warning {
                    telemetry::report(Severity::Warn, "loxli web: saved, but", w);
                    span.event("warning");
                }
            }
            Err(e) => {
                telemetry::report(
                    Severity::Error,
                    "loxli web: the save failed",
                    &format!("{e:#}"),
                );
                span.failed("save failed", &format!("{e:#}"));
            }
        }
        span.end();
        let outcome = if done.is_ok() { "ok" } else { "failed" };
        telemetry::took(
            &telemetry::metrics().saves,
            started,
            &[opentelemetry::KeyValue::new("outcome", outcome)],
        );
        let end = match done {
            Ok(saved) => Saving {
                step: "Saved".into(),
                warning: set_draft(&app, Draft::default())
                    .and_then(|()| set_kept(&app, Vec::new()))
                    .err()
                    .map(|e| format!("{e:#}"))
                    .or(saved.warning),
                ..Saving::default()
            },
            Err(e) => Saving {
                error: Some(format!("{e:#}")),
                ..Saving::default()
            },
        };
        progress(&app, end);
    });
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
struct SaveBody {
    /// Somebody said yes to what is delicate or gets overwritten
    confirmed: bool,
}

/// Refuse to save something delicate, or to overwrite something, unless
/// somebody said yes to it.
async fn confirm(
    app: &App,
    draft: &Draft,
    body: Option<Json<SaveBody>>,
) -> std::result::Result<(), Failure> {
    if body.is_some_and(|b| b.confirmed) {
        return Ok(());
    }
    let (p, d) = (app.project().map_err(refused)?, draft.clone());
    let delicate = !draft.files.is_empty()
        && blocking(move || {
            // the save tells what does not compile
            match Workspace::open(&p, &d).and_then(|ws| ws.compile()) {
                Ok(c) => Ok(!outside::delicate(&c.base, &c.doc)?.is_empty()),
                Err(_) => Ok(false),
            }
        })
        .await?;
    if delicate || !app.kept.lock().unwrap().is_empty() {
        return Err(refused(anyhow::anyhow!("This needs a confirmation.")));
    }
    Ok(())
}

async fn save_draft(State(app): S, body: Option<Json<SaveBody>>) -> Api {
    let busy = idle(&app)?;
    let draft = app.draft.lock().unwrap().clone();
    confirm(&app, &draft, body).await?;
    start_save(app, busy, draft, None, None, None)
}

/// Save, and keep what the app changed.
async fn take_app(State(app): S, Json(body): Json<SettleBody>) -> Api {
    let busy = idle(&app)?;
    let found = app.outside.lock().unwrap().clone();
    if found.checked != body.checked {
        return Err(refused(anyhow::anyhow!(
            "Something new came up. Look at it again."
        )));
    }
    if found.app.is_empty() || !found.app_can_go() {
        return Err(refused(anyhow::anyhow!(
            "Something else has to be settled first."
        )));
    }
    if !body.confirmed {
        return Err(refused(anyhow::anyhow!("This needs a confirmation.")));
    }
    let draft = app.draft.lock().unwrap().clone();
    start_save(app, busy, draft, None, None, Some(found))
}

// ── Changes from outside ──────────────────────────────────────────────────────

const KEPT_FILE: &str = "kept.json";

fn load_kept(path: &std::path::Path) -> Result<Vec<String>> {
    match std::fs::read(path) {
        Ok(b) => {
            serde_json::from_slice(&b).with_context(|| format!("Cannot read {}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
    }
}

fn set_kept(app: &App, kept: Vec<String>) -> Result<()> {
    if *app.kept.lock().unwrap() == kept {
        return Ok(());
    }
    let path = app.draft_file.with_file_name(KEPT_FILE);
    if let Some(dir) = path.parent() {
        loxone_client::private_file::create_dir_all(dir)?;
    }
    loxone_client::private_file::write(&path, &serde_json::to_vec(&kept)?)?;
    *app.kept.lock().unwrap() = kept;
    app.hub.send("outside", &Value::Null);
    Ok(())
}

async fn get_outside(State(app): S) -> Json<Value> {
    let mut v = json!(*app.outside.lock().unwrap());
    v["kept"] = json!(*app.kept.lock().unwrap());
    v["project"] = json!(app.project.is_some());
    Json(v)
}

fn set_outside(app: &App, outside: Outside) {
    *app.outside.lock().unwrap() = outside;
    app.hub.send("outside", &Value::Null);
}

/// Opening a page looks again after this time.
const OUTSIDE_FRESH_SECS: i64 = 5 * 60;

#[derive(Deserialize)]
struct CheckBody {
    /// Nobody asked for it: a fresh enough result will do
    #[serde(default)]
    auto: bool,
}

async fn check(State(app): S, Json(body): Json<CheckBody>) -> Api {
    if body.auto {
        let last = app.outside.lock().unwrap().checked;
        let now = chrono::Utc::now().timestamp();
        if app.project.is_none() || last.is_some_and(|t| now - t < OUTSIDE_FRESH_SECS) {
            return Ok(get_outside(State(app)).await);
        }
    }
    look(app, Choices::new()).await
}

#[derive(Deserialize)]
struct SettleBody {
    /// The look it answers
    checked: Option<i64>,
    /// By file name or UUID
    #[serde(default)]
    choices: Choices,
    /// Somebody said yes to what is delicate or gets overwritten
    #[serde(default)]
    confirmed: bool,
}

async fn settle(State(app): S, Json(body): Json<SettleBody>) -> Api {
    let found = app.outside.lock().unwrap().clone();
    if found.checked != body.checked {
        return Err(refused(anyhow::anyhow!(
            "Something new came up. Look at it again."
        )));
    }
    if !found.files.is_empty() {
        return look(app, body.choices).await;
    }
    let project = app.project().map_err(refused)?;
    let busy = idle(&app)?;
    let a = app.clone();
    tokio::spawn(blocking(move || {
        let _busy = busy;
        let draft = a.draft.lock().unwrap().clone();
        let done = outside::settle(&found, &project, &draft, &body.choices, body.confirmed)?;
        if done.draft != draft {
            set_draft(&a, done.draft)?;
        }
        let mut kept = a.kept.lock().unwrap().clone();
        kept.extend(done.kept);
        kept.dedup();
        set_kept(&a, kept)?;
        set_outside(&a, found.done(done.warning));
        Ok(())
    }))
    .await??;
    Ok(get_outside(State(app)).await)
}

async fn look(app: Arc<App>, choices: Choices) -> Api {
    let project = app.project().map_err(refused)?;
    let busy = idle(&app)?;
    let a = app.clone();
    // goes on when the page closes
    tokio::spawn(blocking(move || {
        let _busy = busy;
        let draft = a.draft.lock().unwrap().clone();
        let (found, fitted) = outside::look(&*(a.miniserver)(), &project, &draft, &choices)?;
        if fitted != draft {
            set_draft(&a, fitted)?;
        }
        set_outside(&a, found);
        Ok(())
    }))
    .await??;
    Ok(get_outside(State(app)).await)
}

/// How far back a control's page looks for its changes.
const SAVES_OF_A_CONTROL: usize = 100;

#[derive(Deserialize)]
struct SavesQuery {
    limit: Option<usize>,
    /// Only the saves that changed this control
    control: Option<String>,
}

async fn list_saves(app: &Arc<App>, limit: usize) -> std::result::Result<Vec<save::Save>, Failure> {
    let Some(project) = app.project.clone() else {
        return Ok(Vec::new());
    };
    blocking(move || save::list(&Project::load(&project)?, limit)).await
}

async fn saves(State(app): S, Query(q): Query<SavesQuery>) -> Api {
    let limit = match q.control {
        Some(_) => SAVES_OF_A_CONTROL,
        None => q.limit.unwrap_or(30).min(1000),
    };
    let list = list_saves(&app, limit).await?;
    history::catch_up(&app, &list);
    Ok(Json(json!(app.history.view(list, q.control.as_deref()))))
}

/// A save, and the source before and after it.
async fn get_save(State(app): S, Path(commit): Path<String>) -> Api {
    let project = app.project().map_err(refused)?;
    let list = list_saves(&app, 1000).await?;
    let Some(at) = list.iter().position(|s| s.commit == commit) else {
        return Err(Failure(
            StatusCode::NOT_FOUND,
            anyhow::anyhow!("There is no such save."),
        ));
    };
    let files =
        blocking(move || Ok(save::edits(&Project::load(&project)?, &commit)?.files)).await?;
    history::catch_up(&app, &list[at..=at]);
    let save = app.history.view(list, None).swap_remove(at);
    Ok(Json(json!({"save": save, "files": files})))
}

async fn undo(State(app): S, Path(commit): Path<String>, body: Option<Json<SaveBody>>) -> Api {
    let project = app.project().map_err(refused)?;
    let busy = idle(&app)?;
    if !app.draft.lock().unwrap().files.is_empty() || !app.kept.lock().unwrap().is_empty() {
        return Err(refused(anyhow::anyhow!(
            "Save or discard your changes first."
        )));
    }
    let c = commit.clone();
    let (draft, subject) = blocking(move || {
        let p = Project::load(&project)?;
        Ok((save::undo(&p, &c)?, save::subject(&p, &c)?))
    })
    .await?;
    confirm(&app, &draft, body).await?;
    let subject = format!("Undo: {subject}");
    start_save(app, busy, draft, Some(subject), Some(commit), None)
}

#[cfg(test)]
mod access_tests {
    use super::*;

    /// A running server, and where it listens.
    async fn serve(password: Option<&str>) -> (String, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_path_buf();
        let hub = tokio::task::spawn_blocking(move || hub::tests::hub(&d))
            .await
            .unwrap();
        let app = Arc::new(App {
            hub: Arc::new(hub),
            login: password.map(|p| Login::open(p.into(), dir.path().join(SESSIONS_FILE))),
            project: None,
            miniserver: Box::new(|| unreachable!("nothing saves")),
            draft: Mutex::default(),
            busy: Arc::default(),
            draft_file: dir.path().join("draft.json"),
            saving: Mutex::default(),
            outside: Mutex::default(),
            kept: Mutex::default(),
            ai: None,
            trace: Default::default(),
            trying: Default::default(),
            pairing: Default::default(),
            users: Default::default(),
            upkeep: Default::default(),
            history: history::History::open(dir.path().join("saves.jsonl")),
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, router(app)).await });
        (url, dir)
    }

    async fn get(url: &str, header: Option<(&str, &str)>) -> reqwest::Response {
        let mut r = reqwest::Client::new().get(url);
        if let Some((k, v)) = header {
            r = r.header(k, v);
        }
        r.send().await.unwrap()
    }

    #[tokio::test]
    async fn the_password_opens_the_api() {
        let (url, _dir) = serve(Some("secret")).await;
        // the app itself loads, to show the login
        assert_eq!(get(&url, None).await.status(), 200);
        for p in [
            "house",
            "events",
            "activity",
            "why/c1",
            "devices",
            "source",
            "source/c1",
        ] {
            let r = get(&format!("{url}/api/{p}"), None).await;
            assert_eq!(r.status(), 401, "{p}");
            let forged = Some(("cookie", "lox_web=nonsense"));
            assert_eq!(get(&format!("{url}/api/{p}"), forged).await.status(), 401);
        }
        let post = |pw: &str| {
            reqwest::Client::new()
                .post(format!("{url}/api/login"))
                .json(&json!({"password": pw}))
                .send()
        };
        assert_eq!(post("wrong").await.unwrap().status(), 401);
        let ok = post("secret").await.unwrap();
        assert_eq!(ok.status(), 200);
        let cookie = ok.headers()["set-cookie"].to_str().unwrap().to_string();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        let pair = cookie.split(';').next().unwrap();
        let r = get(&format!("{url}/api/house"), Some(("cookie", pair))).await;
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["cache-control"], "no-store");
        assert_eq!(r.json::<Value>().await.unwrap()["name"], "Demo");
    }

    fn visit(token: &str) -> HeaderMap {
        let v = HeaderValue::from_str(&format!("{COOKIE}={token}")).unwrap();
        HeaderMap::from_iter([(header::COOKIE, v)])
    }

    #[test]
    fn sessions_survive_a_restart_but_not_a_new_password() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("web").join(SESSIONS_FILE);
        let open = |pw: &str| Login::open(pw.into(), file.clone());
        let token = open("secret").enter("secret").unwrap();
        assert!(open("secret").knows(&visit(&token)));
        assert!(!open("other").knows(&visit(&token)));
        assert!(!std::fs::read_to_string(&file).unwrap().contains(&token));
        // a broken file costs a login, not the start
        std::fs::write(&file, "{").unwrap();
        assert!(!open("secret").knows(&visit(&token)));
    }

    #[tokio::test]
    async fn a_visit_renews_the_session_until_it_ends() {
        let (url, dir) = serve(Some("secret")).await;
        let login = Login::open("secret".into(), dir.path().join("other.json"));
        let token = login.enter("secret").unwrap();
        let key = login.key(&token);
        login.sessions.lock().unwrap().insert(key, now() - 1);
        assert!(!login.knows(&visit(&token)));
        let r = get(
            &format!("{url}/api/session"),
            Some(("cookie", "lox_web=nonsense")),
        )
        .await;
        assert!(!r.headers().contains_key("set-cookie"));

        let ok = reqwest::Client::new()
            .post(format!("{url}/api/login"))
            .json(&json!({"password": "secret"}))
            .send()
            .await
            .unwrap();
        let set = ok.headers()["set-cookie"].to_str().unwrap().to_string();
        let pair = set.split(';').next().unwrap();
        let r = get(&format!("{url}/api/session"), Some(("cookie", pair))).await;
        assert_eq!(r.headers()["set-cookie"].to_str().unwrap(), set);
    }

    #[tokio::test]
    async fn without_a_password_only_local_names_work() {
        let (url, _dir) = serve(None).await;
        let house = format!("{url}/api/house");
        assert_eq!(get(&house, None).await.status(), 200);
        assert_eq!(
            get(&house, Some(("host", "localhost:1"))).await.status(),
            200
        );
        for evil in [
            "evil.example",
            "127.0.0.1.evil.example",
            "localhost.evil.example:80",
        ] {
            assert_eq!(
                get(&house, Some(("host", evil))).await.status(),
                403,
                "{evil}"
            );
        }
    }

    #[tokio::test]
    async fn serves_the_app_for_its_pages_and_json_errors_for_the_api() {
        let (url, _dir) = serve(None).await;
        let page = get(&format!("{url}/room/r1"), None).await;
        assert!(
            page.headers()["content-type"]
                .to_str()
                .unwrap()
                .contains("html")
        );
        assert!(page.headers().contains_key("content-security-policy"));
        let tag = page.headers()["etag"].to_str().unwrap().to_string();
        let again = get(&url, Some(("if-none-match", &tag))).await;
        assert_eq!(again.status(), 304);
        assert_eq!(get(&format!("{url}/api/nope"), None).await.status(), 404);
    }
}
