//! What the Miniserver wants somebody to see: its system messages, and whom
//! its firewall keeps out.
//!
//! None of it is part of the draft: the Miniserver does it at once.

use anyhow::{Context, Result, anyhow, bail};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use loxone_client::client::LoxClient;
use loxone_client::firewall::{Client, FirewallStatus};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::asking::{Question, may_change, ready, sentence};
use super::{Api, App, Failure, S, system};
use crate::firewall;
use crate::messages::{self, Inbox, MessageInfo};

/// Ask the Miniserver. A client of its own: the messages need the structure
/// file, which a client reads on its own.
async fn ask_ms<T: Send + 'static>(
    app: &App,
    f: impl FnOnce(&mut LoxClient) -> Result<T> + Send + 'static,
) -> std::result::Result<T, Failure> {
    let cfg = app.hub.cfg.clone();
    tokio::task::spawn_blocking(move || f(&mut cfg.client()?))
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r)
        .map_err(|e| {
            Failure(
                StatusCode::BAD_GATEWAY,
                anyhow!(sentence(&format!("{e:#}"))),
            )
        })
}

/// The answer to a change: what to say yes to, or that it is done.
fn answer(asked: Option<Question>, warnings: Vec<String>) -> Json<Value> {
    Json(match asked {
        Some(q) => json!({ "ask": q }),
        None => json!({ "warnings": warnings }),
    })
}

// ── System messages ───────────────────────────────────────────────────────────

/// A message on the page.
#[derive(Debug, Serialize)]
struct Shown {
    uuid: String,
    /// `open`, `confirmed` (the cause is still there) or `past`
    state: String,
    /// 1 info, 2 warning, 3 important, 4 critical
    severity: i64,
    /// The device or control it is about
    name: String,
    title: String,
    text: String,
    /// What it is about: blocks and devices
    about: Vec<String>,
    place: Option<String>,
    time: Option<String>,
    /// How often it happened
    times: usize,
    /// The one of `actions` that confirms it
    confirm: Option<i64>,
    /// What the Miniserver does when asked; not what only the app can
    actions: Vec<Offer>,
    help: Option<String>,
}

#[derive(Debug, Serialize)]
struct Offer {
    id: i64,
    title: String,
}

/// Messages that are over: the newest are enough.
const PAST: usize = 20;

fn shown(m: MessageInfo) -> Shown {
    let open = m.is_open();
    let actions: Vec<Offer> = (m.actions.iter())
        .filter(|a| !a.app_only && !a.secured && m.state != "past")
        // to confirm it again does nothing
        .filter(|a| open || Some(a.id) != m.confirm_action)
        .map(|a| Offer {
            id: a.id,
            title: a.title.clone(),
        })
        .collect();
    Shown {
        place: m.location(),
        confirm: (m.confirm_action).filter(|id| actions.iter().any(|a| a.id == *id)),
        uuid: m.uuid,
        state: m.state,
        severity: m.severity,
        name: m.name,
        title: m.title,
        text: m.description,
        about: m.affected_uuids,
        time: m.time_text,
        times: m.timestamps.len(),
        actions,
        // only what a browser may open
        help: m.help_link.filter(|l| l.starts_with("https://")),
    }
}

/// The messages; `None` when the Miniserver has none to give.
fn inbox(lox: &mut LoxClient) -> Result<Option<Inbox>> {
    match messages::read(lox) {
        Ok(inbox) => Ok(Some(inbox)),
        Err(e) if crate::categorize_error(&e) == "no_message_center" => Ok(None),
        Err(e) => Err(e),
    }
}

pub async fn list(State(app): S) -> Api {
    ready(&app)?;
    let Some(inbox) = ask_ms(&app, inbox).await? else {
        return Ok(Json(Value::Null));
    };
    let (past, mut now): (Vec<_>, Vec<_>) =
        (inbox.messages.into_iter()).partition(|m| m.state == "past");
    now.sort_by_key(|m| !m.is_open());
    let show = |list: Vec<MessageInfo>, most| -> Vec<Shown> {
        list.into_iter().take(most).map(shown).collect()
    };
    Ok(Json(json!({
        "over": past.len(),
        "past": show(past, PAST),
        "now": show(now, usize::MAX),
    })))
}

/// The open messages, for Home.
pub(super) fn open(lox: &mut LoxClient) -> Result<Vec<String>> {
    let open = |i: Inbox| -> Vec<String> {
        (i.messages.iter())
            .filter(|m| m.is_open())
            .map(MessageInfo::label)
            .collect()
    };
    Ok(inbox(lox)?.map(open).unwrap_or_default())
}

#[derive(Deserialize)]
pub struct Run {
    action: i64,
    /// Somebody said yes to the question
    #[serde(default)]
    confirmed: bool,
}

/// Run an action of a message. Confirming it changes nothing in the house;
/// what else a message offers is asked about first.
pub async fn run(State(app): S, Path(uuid): Path<String>, Json(run): Json<Run>) -> Api {
    may_change(&app)?;
    let (asked, note) = ask_ms(&app, move |lox| {
        let inbox = inbox(lox)?.context("The Miniserver has no messages.")?;
        let Some(m) = inbox.messages.iter().find(|m| m.uuid == uuid) else {
            bail!("The message is not there any more.");
        };
        if !m.actions.iter().any(|a| a.id == run.action) {
            bail!("The message does not offer this any more.");
        }
        let mut change = inbox.plan_action(&uuid, run.action)?;
        if !crate::actions::is_message_confirm(run.action) && !run.confirmed {
            let q = Question::new(
                "Go ahead",
                format!("{}?", change.action.trim_end_matches(['.', '?'])),
                format!(
                    "The Miniserver offers this for the message {}, and does it at once.",
                    m.label()
                ),
            );
            return Ok((Some(q), None));
        }
        messages::send(lox, &mut change)?;
        Ok((None, change.note))
    })
    .await?;
    system::look_again();
    Ok(answer(asked, note.into_iter().collect()))
}

// ── Firewall ──────────────────────────────────────────────────────────────────

/// Who is meant: an address, or whoever logs in with a name.
fn who(c: &Client) -> String {
    match c.address.strip_prefix("name:") {
        Some(name) => format!("Login as {name}"),
        None => c.address.clone(),
    }
}

fn view(status: &FirewallStatus) -> Value {
    let kept: Vec<Value> = (status.restricted())
        .map(|c| {
            json!({
                "ref": c.reference,
                "who": who(c),
                "state": sentence(&firewall::state(c)).trim_end_matches('.'),
                "wrong": c.failed_logins,
            })
        })
        .collect();
    json!({
        "lockdown": status.lockdown.active.then(|| firewall::time_left(status.lockdown.remaining)),
        "kept": kept,
    })
}

/// `null` on a firmware without the firewall.
pub async fn firewall(State(app): S) -> Api {
    ready(&app)?;
    let status = ask_ms(&app, |lox| firewall::read(lox)).await?;
    Ok(Json(status.as_ref().map_or(Value::Null, view)))
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
enum Lift {
    /// Let one client in again
    One {
        #[serde(rename = "ref")]
        reference: String,
    },
    All,
    Lockdown,
}

#[derive(Deserialize)]
pub struct LiftBody {
    #[serde(flatten)]
    lift: Lift,
    /// Somebody said yes to the question
    #[serde(default)]
    confirmed: bool,
}

const GUESSES: &str = "If somebody is guessing passwords from there, they can go on at once.";

pub async fn lift(State(app): S, Json(body): Json<LiftBody>) -> Api {
    may_change(&app)?;
    let asked = ask_ms(&app, move |lox| {
        let status = firewall::read(lox)?.context("This Miniserver has no firewall.")?;
        let ask = |title: String, text: &str| Ok(Some(Question::new("Let in", title, text)));
        match body.lift {
            Lift::One { reference } => {
                let Some(c) = status.restricted().find(|c| c.reference == reference) else {
                    // it ended on its own
                    return Ok(None);
                };
                if !body.confirmed {
                    return ask(format!("Let {} in again?", who(c)), GUESSES);
                }
                firewall::unblock(lox, c)?;
            }
            Lift::All => {
                if status.restricted().next().is_none() {
                    return Ok(None);
                }
                if !body.confirmed {
                    return ask("Let everybody in again?".into(), GUESSES);
                }
                firewall::unblock_all(lox)?;
            }
            Lift::Lockdown => {
                if !status.lockdown.active {
                    return Ok(None);
                }
                if !body.confirmed {
                    return ask(
                        "End the lockdown?".into(),
                        "The Miniserver keeps everybody out because of too many wrong logins. Whoever tries them can go on at once.",
                    );
                }
                firewall::end_lockdown(lox)?;
            }
        }
        Ok(None)
    })
    .await?;
    Ok(answer(asked, Vec::new()))
}
