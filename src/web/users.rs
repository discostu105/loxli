//! The users of the house: their groups and access, passwords, NFC tags and
//! codes.
//!
//! None of it is part of the draft: the Miniserver does it at once. Like a
//! paired device, it becomes a change from outside that the program takes
//! over. The passwords and codes are never logged, sent back or shown to the
//! assistant.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use loxone_client::client::LoxClient;
use loxone_client::time::lox_timestamp_to_string;
use loxone_config::access::PrincipalKind;
use opentelemetry::logs::Severity;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::asking::{Question, may_change, ready, sentence};
use super::upstream::Choices;
use super::{Api, App, Failure, PATIENCE, S, blocking, busy, look, people, refused, telemetry};
use crate::nfc_learn::{self, LearnConnector, LearnedTag};
use crate::usermgmt::edit::{
    self, Directory, Gives, Interrupted, LocksOut, Needed, NewUser, PasswordKind, Target,
    Unverified, UserEdit,
};
use crate::usermgmt::{self, Group, LlCodeError, User, UserChange, UserSummary};
use crate::visu;

/// How long a Code Touch waits for a tag.
const READING: Duration = Duration::from_secs(120);
/// A page that is open asks more often than this. Without one the reading ends.
const SILENCE: Duration = Duration::from_secs(20);

pub struct Users {
    /// How a Code Touch is asked for a tag
    pub learn: LearnConnector,
    reading: Mutex<Reading>,
}

impl Default for Users {
    fn default() -> Self {
        Users {
            learn: nfc_learn::websocket(),
            reading: Mutex::default(),
        }
    }
}

/// For the log. The detail may name people or quote the Miniserver.
fn warn(what: &str, detail: &str) {
    telemetry::report(Severity::Warn, what, detail);
}

/// An error in the words of the pages: the shared ones speak of commands.
fn said(e: anyhow::Error) -> anyhow::Error {
    if e.is::<Interrupted>() {
        return anyhow!(
            "The connection broke off after the change was sent, so it may be done. Look here again in a moment before you repeat it."
        );
    }
    if let Some(e) = e.downcast_ref::<Unverified>() {
        return anyhow!(
            "The Miniserver accepted the change, but then it shows something else: {}. Load the page again before you repeat it.",
            e.found()
        );
    }
    if e.is::<LocksOut>() {
        return anyhow!(
            "This could lock loxli out of the Miniserver. Change it in the Loxone app."
        );
    }
    match e.downcast_ref::<LlCodeError>().map(|e| e.code.as_str()) {
        Some("401" | "403") => anyhow!(
            "The Miniserver refused it. The user loxli connects as needs the right to manage users, and only an administrator may change administrators."
        ),
        Some("504") => {
            anyhow!("The user comes from another Miniserver, which is not reachable right now.")
        }
        // the request itself says nothing on a page, and has the tag's name
        Some(code) => anyhow!("The Miniserver refused it, with code {code}."),
        None => anyhow!(sentence(&format!("{e:#}"))),
    }
}

/// A question to the Miniserver, in the words of the pages when it fails.
async fn ask_ms<T: Send + 'static>(
    app: &App,
    f: impl FnOnce(&LoxClient) -> Result<T> + Send + 'static,
) -> std::result::Result<T, Failure> {
    ready(app)?;
    (app.hub.with_client(f).await).map_err(|e| Failure(StatusCode::BAD_GATEWAY, said(e)))
}

// ── Showing ───────────────────────────────────────────────────────────────────

fn state(code: i64) -> &'static str {
    match code {
        0 => "on",
        1 => "off",
        _ => "limited",
    }
}

/// `2026-12-24T18:00`, as the input field of a browser has it. In the time of
/// the computer loxli runs on, like all times here.
fn moment(t: i64) -> String {
    let s = lox_timestamp_to_string(t);
    s.get(..16).unwrap_or(&s).replacen(' ', "T", 1)
}

pub async fn list(State(app): S) -> Api {
    let dir = ask_ms(&app, Directory::load).await?;
    let users: Vec<Value> = (dir.users().iter())
        .map(|u| {
            json!({
                "uuid": u.uuid, "name": u.name, "state": state(u.state),
                "admin": u.is_admin, "me": dir.is_loxlis(&u.name),
            })
        })
        .collect();
    let groups: Vec<Value> = (dir.groups().iter())
        .filter(|g| edit::is_joinable(g))
        .map(group)
        .collect();
    Ok(Json(json!({"users": users, "groups": groups})))
}

fn group(g: &Group) -> Value {
    json!({"uuid": g.uuid, "name": g.name, "description": g.description, "gives": Gives::of(g)})
}

/// Who is in a group, and who could be. The Miniserver has it, not the draft.
pub async fn members(State(app): S, Path(uuid): Path<String>) -> Api {
    let users = ask_ms(&app, move |lox| {
        let dir = Directory::load(lox)?;
        let there = |g: &&Group| g.uuid.eq_ignore_ascii_case(&uuid) && edit::is_joinable(g);
        let Some(group) = dir.groups().iter().find(there) else {
            return Ok(None);
        };
        let one = |u: &UserSummary| -> Result<Value> {
            let user = dir.target(lox, &u.uuid)?.user;
            let member = (user.groups.iter()).any(|g| g.uuid.eq_ignore_ascii_case(&uuid));
            Ok(json!({
                "uuid": user.uuid, "name": user.name, "state": state(user.state),
                "admin": user.is_admin, "me": dir.is_loxlis(&user.name), "member": member,
                "needed": member.then(|| dir.needed_in(&user, group)).flatten(),
            }))
        };
        let users: Result<Vec<Value>> = dir.users().iter().map(one).collect();
        users.map(Some)
    })
    .await?;
    // a new group is not there before it is saved, and nobody joins Nobody
    Ok(Json(
        json!({"there": users.is_some(), "users": users.unwrap_or_default()}),
    ))
}

/// A Code Touch that can read a tag.
#[derive(Serialize)]
struct Reader {
    uuid: String,
    name: String,
    room: Option<String>,
}

fn readers(structure: &Value) -> Vec<Reader> {
    let mut all: Vec<Reader> = (structure["controls"].as_object().into_iter().flatten())
        .filter(|(_, c)| c["type"] == "NfcCodeTouch" && c["states"]["nfcLearnResult"].is_string())
        .map(|(uuid, c)| Reader {
            uuid: uuid.clone(),
            name: c["name"].as_str().unwrap_or("Code Touch").into(),
            room: (c["room"].as_str())
                .and_then(|r| structure["rooms"][r]["name"].as_str())
                .map(str::to_string),
        })
        .collect();
    all.sort_by_key(|r| r.name.to_lowercase());
    all
}

pub async fn show(State(app): S, Path(uuid): Path<String>) -> Api {
    let (dir, target) = ask_ms(&app, move |lox| {
        let dir = Directory::load(lox)?;
        let target = find(&dir, lox, &uuid)?;
        Ok((dir, target))
    })
    .await?;
    let Some(target) = target else {
        return Err(no_such_user());
    };
    let user = &target.user;
    let member = |g: &Group| (user.groups.iter()).any(|m| m.uuid.eq_ignore_ascii_case(&g.uuid));
    let groups: Vec<Value> = (dir.groups().iter())
        .filter(|g| edit::is_joinable(g))
        .map(|g| {
            let mut v = group(g);
            let is = member(g);
            v["member"] = is.into();
            v["needed"] = json!(is.then(|| dir.needed_in(user, g)).flatten());
            v
        })
        .collect();
    let sets = named_in(&app, &user.name).await;
    Ok(Json(json!({
        "uuid": user.uuid,
        "name": user.name,
        "description": user.description,
        "state": state(user.state),
        "from": user.valid_from.filter(|_| matches!(user.state, 3 | 4)).map(moment),
        "until": user.valid_until.filter(|_| matches!(user.state, 2 | 4)).map(moment),
        "over": is_over(user),
        "deleted_at_end": target.is_deleted_at_end(),
        "admin": user.is_admin,
        "me": dir.is_loxlis(&user.name),
        "needed": dir.needed(user),
        "elsewhere": user.trust_member.is_some(),
        "no_password": target.lacks(PasswordKind::Login),
        "groups": groups,
        "tags": user.nfc_tags,
        "code": user.access_codes > 0,
        "readers": readers(&app.hub.house().structure),
        "sets": sets,
    })))
}

fn no_such_user() -> Failure {
    Failure(
        StatusCode::NOT_FOUND,
        anyhow!("The Miniserver has no such user."),
    )
}

fn find(dir: &Directory, lox: &LoxClient, uuid: &str) -> Result<Option<Target>> {
    let there = |u: &UserSummary| u.uuid.eq_ignore_ascii_case(uuid);
    if !dir.users().iter().any(there) {
        return Ok(None);
    }
    dir.target(lox, uuid).map(Some)
}

fn is_over(user: &User) -> bool {
    matches!(user.state, 2 | 4) && (user.valid_until).is_some_and(|t| t <= usermgmt::lox_now())
}

/// The sets of the source that name a user. None when the source cannot be read:
/// other pages say so.
async fn named_in(app: &App, name: &str) -> Vec<String> {
    let Some(project) = app.project.clone() else {
        return Vec::new();
    };
    let (draft, name) = (app.draft.lock().unwrap().clone(), name.to_string());
    blocking(move || people::sets_with(&project, &draft, PrincipalKind::User, &name))
        .await
        .unwrap_or_default()
}

// ── Changing ──────────────────────────────────────────────────────────────────

/// When a user gets in.
#[derive(Deserialize)]
pub struct Access {
    on: bool,
    from: Option<String>,
    until: Option<String>,
}

impl Default for Access {
    fn default() -> Self {
        Access {
            on: true,
            from: None,
            until: None,
        }
    }
}

type Times = (Option<i64>, Option<i64>);

impl Access {
    /// The times. One that is as it was keeps its seconds.
    fn times(&self, user: Option<&User>) -> Result<Times> {
        let time = |given: &Option<String>, was: Option<i64>, parse: fn(&str) -> Result<i64>| {
            let Some(s) = given.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(None);
            };
            if let Some(t) = was.filter(|t| moment(*t) == s) {
                return Ok(Some(t));
            }
            (parse(s).map(Some)).map_err(|_| anyhow!("loxli does not understand the time {s}."))
        };
        if !self.on {
            return Ok((None, None));
        }
        let from = time(
            &self.from,
            user.and_then(|u| u.valid_from),
            edit::parse_valid_from,
        )?;
        let until = time(
            &self.until,
            user.and_then(|u| u.valid_until),
            edit::parse_valid_until,
        )?;
        if let (Some(f), Some(u)) = (from, until)
            && f >= u
        {
            bail!("The access would end before it begins.");
        }
        Ok((from, until))
    }
}

/// `from 2026-12-24 18:00 until 2026-12-26 12:00`
fn span((from, until): Times) -> String {
    let word = |w: &str, t: Option<i64>| t.map(|t| format!("{w} {}", moment(t).replace('T', " ")));
    let parts: Vec<String> = [word("from", from), word("until", until)]
        .into_iter()
        .flatten()
        .collect();
    parts.join(" ")
}

#[derive(Deserialize)]
pub struct New {
    name: String,
    password: String,
    /// By UUID
    #[serde(default)]
    groups: Vec<String>,
    #[serde(default)]
    access: Access,
    #[serde(default)]
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
enum Change {
    Rename {
        name: String,
    },
    Access(Access),
    /// By UUID
    Join {
        group: String,
    },
    Leave {
        group: String,
    },
    Password {
        password: String,
    },
    VisuPassword {
        password: String,
    },
    AddTag {
        id: String,
        name: String,
    },
    RemoveTag {
        id: String,
    },
    SetCode {
        code: String,
    },
    RemoveCode,
    Delete,
}

#[derive(Deserialize)]
pub struct ChangeBody {
    #[serde(flatten)]
    change: Change,
    /// Somebody said yes to the question
    #[serde(default)]
    confirmed: bool,
}

struct Plan {
    change: UserChange,
    secret: Option<String>,
    question: Option<Question>,
}

enum End {
    Ask(Question),
    Done {
        uuid: String,
        warnings: Vec<String>,
    },
    /// Something was sent, so it may be done
    Failed(anyhow::Error),
}

/// Why a user has to stay as they are.
fn kept(needed: Needed, name: &str) -> anyhow::Error {
    match needed {
        Needed::Loxli => anyhow!(
            "loxli connects to the Miniserver as {name} and would lock itself out. Change this in the Loxone app."
        ),
        Needed::Admin => anyhow!(
            "{name} is the last administrator who always gets in. Make somebody else an administrator first."
        ),
        Needed::Unknown => anyhow!(
            "loxli does not find its own user in the user list, so it cannot rule out that this locks it out. Change this in the Loxone app."
        ),
    }
}

/// What the members of a group may do besides using the house.
fn gives(g: &Group, name: &str) -> Vec<String> {
    let said = |what| match what {
        Gives::Files => format!(
            "{} also lets {name} read the program of the Miniserver, with the hashes of everyone's passwords.",
            g.name
        ),
        Gives::Users => format!(
            "{} also lets {name} add, change and delete other users.",
            g.name
        ),
        Gives::Everything => format!(
            "{} makes {name} an administrator with access to everything: the whole house, its program and all users.",
            g.name
        ),
    };
    Gives::of(g).into_iter().map(said).collect()
}

fn name_of(given: &str) -> Result<&str> {
    let name = given.trim();
    if name.is_empty() {
        bail!("The user needs a name.");
    }
    if name.contains('/') || name.chars().any(char::is_control) {
        bail!("The name cannot contain '/'.");
    }
    Ok(name)
}

fn free(dir: &Directory, name: &str, but: Option<&User>) -> Result<()> {
    let taken = |u: &&UserSummary| {
        u.name.to_lowercase() == name.to_lowercase() && but.is_none_or(|b| b.uuid != u.uuid)
    };
    match dir.users().iter().find(taken) {
        Some(u) => bail!("There is a user {} already.", u.name),
        None => Ok(()),
    }
}

fn group_in<'a>(dir: &'a Directory, uuid: &str) -> Result<&'a Group> {
    (dir.groups().iter())
        .find(|g| edit::is_joinable(g) && g.uuid.eq_ignore_ascii_case(uuid))
        .context("The Miniserver has no such group.")
}

fn password_of(given: &str) -> Result<()> {
    edit::validate_password(given).map_err(|_| anyhow!("The user needs a password."))
}

const OVER: &str = "This time is over already, so they do not get in.";

fn plan_new(dir: &Directory, new: &New) -> Result<Plan> {
    let name = name_of(&new.name)?;
    free(dir, name, None)?;
    password_of(&new.password)?;
    let (from, until) = new.access.times(None)?;
    let groups: Vec<&Group> = (new.groups.iter())
        .map(|g| group_in(dir, g))
        .collect::<Result<_>>()?;
    let change = dir.plan_add(&NewUser {
        name: name.into(),
        groups: groups.iter().map(|g| g.uuid.clone()).collect(),
        from,
        until,
        disabled: !new.access.on,
    })?;
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    let question = (!groups.is_empty()).then(|| Question {
        title: format!("Add {name} to {}?", listed(&names)),
        text: vec![format!(
            "{name} gets everything that members may see and use."
        )],
        yes: "Add",
    });
    let more: Vec<String> = groups.iter().flat_map(|g| gives(g, name)).collect();
    let question = question.map(|mut q| {
        q.text.extend(more);
        q
    });
    Ok(Plan {
        change,
        secret: None,
        question,
    })
}

/// `A, B and C`
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// What a change does, and what to ask before.
fn plan(dir: &Directory, target: &Target, change: Change) -> Result<Plan> {
    let user = &target.user;
    let name = &user.name;
    let elsewhere = (user.trust_member.as_ref())
        .map(|_| format!("{name} comes from another Miniserver, which may change this back."));
    let mut secret = None;
    let (change, question) = match change {
        Change::Rename { name: new } => {
            let new = name_of(&new)?;
            if dir.is_loxlis(name) {
                return Err(kept(Needed::Loxli, name));
            }
            free(dir, new, Some(user))?;
            if new == name {
                bail!("That is the name already.");
            }
            let edit = UserEdit {
                name: Some(new.into()),
                ..UserEdit::default()
            };
            (dir.plan_edit(target, &edit)?, None)
        }
        Change::Access(a) => access(dir, target, &a)?,
        Change::Join { group } => {
            let g = group_in(dir, &group)?;
            let question = Question::new(
                "Add",
                format!("Add {name} to {}?", g.name),
                format!("{name} gets everything that members may see and use."),
            )
            .and(if user.is_admin {
                Vec::new()
            } else {
                gives(g, name)
            });
            (dir.plan_group(target, &g.uuid, true)?, Some(question))
        }
        Change::Leave { group } => {
            let g = group_in(dir, &group)?;
            if let Some(why) = dir.needed_in(user, g) {
                return Err(kept(why, name));
            }
            let admin = user.is_admin && Gives::of(g).contains(&Gives::Everything);
            let question = Question::new(
                "Take out",
                format!("Take {name} out of {}?", g.name),
                format!("{name} loses what only this group lets them see and use."),
            )
            .and(admin.then(|| format!("{name} may no longer be an administrator then.")));
            (dir.plan_group(target, &g.uuid, false)?, Some(question))
        }
        Change::Password { password } => {
            password_of(&password)?;
            if dir.is_loxlis(name) {
                return Err(kept(Needed::Loxli, name));
            }
            secret = Some(password);
            (dir.plan_password(target, PasswordKind::Login)?, None)
        }
        Change::VisuPassword { password } => {
            password_of(&password)?;
            secret = Some(password);
            let question = dir.is_loxlis(name).then(|| {
                Question::new(
                    "Set password",
                    format!("Set the visualization password of {name}?"),
                    "loxli uses it for secured blocks. Set the new one in loxli's settings too, or it cannot switch them any more.",
                )
            });
            (dir.plan_password(target, PasswordKind::Visu)?, question)
        }
        Change::AddTag { id, name: tag } => {
            let tag = tag.trim();
            if tag.is_empty() || tag.contains('/') || tag.chars().any(char::is_control) {
                bail!("The tag needs a name without '/'.");
            }
            let id = usermgmt::normalize_nfc_id(&id).map_err(|_| {
                anyhow!("This is not the ID of a tag. It looks like 04 A1 B2 C3 D4 E5 F6.")
            })?;
            let same = |t: &str| usermgmt::normalize_nfc_id(t).is_ok_and(|t| t == id);
            if let Some(t) = user.nfc_tags.iter().find(|t| same(&t.id)) {
                bail!("{name} has this tag already. It is called {}.", t.name);
            }
            let question = Question::new(
                "Add tag",
                format!("Give {name} the tag {tag}?"),
                format!("Whoever holds the tag gets in at every Code Touch that {name} may use."),
            );
            (usermgmt::plan_add_nfc(user, &id, tag)?, Some(question))
        }
        Change::RemoveTag { id } => {
            let plan = usermgmt::plan_remove_nfc(user, &id)
                .map_err(|_| anyhow!("{name} does not have this tag any more."))?;
            let tag = plan.tag.as_ref().map_or("", |t| t.name.as_str());
            let question = Question::new(
                "Remove tag",
                format!("Remove the tag {tag}?"),
                format!("{name} no longer gets in with it."),
            );
            (plan, Some(question))
        }
        Change::SetCode { code } => {
            usermgmt::validate_access_code(&code)
                .map_err(|_| anyhow!("A code has 2 to 8 digits."))?;
            secret = Some(code);
            let old = (user.access_codes > 0).then(|| "The code they have now ends.".to_string());
            let question = Question::new(
                "Set code",
                format!("Set a new code for {name}?"),
                format!("Whoever knows the code gets in at every Code Touch that {name} may use."),
            )
            .and(old);
            (usermgmt::plan_set_code(user), Some(question))
        }
        Change::RemoveCode => {
            let plan = usermgmt::plan_remove_code(user)
                .map_err(|_| anyhow!("{name} has no code any more."))?;
            let question = Question::new(
                "Remove code",
                format!("Remove the code of {name}?"),
                format!("{name} no longer gets in with it."),
            );
            (plan, Some(question))
        }
        Change::Delete => {
            if let Some(why) = dir.needed(user) {
                return Err(kept(why, name));
            }
            if user.trust_member.is_some() {
                bail!(
                    "{name} comes from another Miniserver. Remove them from the trust in Loxone Config."
                );
            }
            let question = Question::new(
                "Delete",
                format!("Delete {name}?"),
                "Their password, NFC tags, code, groups and rights go too. This cannot be undone.",
            )
            // seen live on 17.3.12.11, cause unknown
            .and(Some("Look again after a minute whether they are gone: in our tests, one of ten deletions restarted the Miniserver, and the user was back.".into()));
            (dir.plan_delete(target)?, Some(question))
        }
    };
    Ok(Plan {
        change,
        secret,
        question: question.map(|q| q.and(elsewhere)),
    })
}

fn access(dir: &Directory, target: &Target, a: &Access) -> Result<(UserChange, Option<Question>)> {
    let user = &target.user;
    let name = &user.name;
    let times = a.times(Some(user))?;
    let was = (
        user.valid_from.filter(|_| matches!(user.state, 3 | 4)),
        user.valid_until.filter(|_| matches!(user.state, 2 | 4)),
    );
    if a.on == (user.state != 1) && (!a.on || times == was) {
        bail!("That is how it is already.");
    }
    let limited = times != (None, None);
    if (!a.on || limited)
        && let Some(why) = dir.needed(user)
    {
        return Err(kept(why, name));
    }
    let edit = UserEdit {
        enable: a.on,
        disable: !a.on,
        from: times.0,
        until: times.1,
        clear_validity: a.on,
        ..UserEdit::default()
    };
    let question =
        if !a.on {
            Question::new(
                "Disable",
                format!("Disable {name}?"),
                format!("{name} no longer gets in, until you enable them again."),
            )
        } else if limited {
            let over = times.1.is_some_and(|t| t <= usermgmt::lox_now());
            let deletes = times.1.is_some() && target.is_deleted_at_end();
            Question::new(
                "Set times",
                format!("Let {name} in only at this time?"),
                format!("{name} gets in {}.", span(times)),
            )
            .and(over.then(|| OVER.to_string()))
            .and(deletes.then(|| {
                format!("The Miniserver deletes {name} at the end, as it was set before.")
            }))
        } else {
            Question::new(
                if user.state == 1 {
                    "Enable"
                } else {
                    "Remove limit"
                },
                format!("Let {name} in without a time limit?"),
                format!("{name} gets everything back that their rights and groups allow."),
            )
        };
    Ok((dir.plan_edit(target, &edit)?, Some(question)))
}

/// Ask, or do it.
fn carry_out(lox: &LoxClient, plan: Plan, confirmed: bool) -> End {
    if let Some(q) = plan.question.filter(|_| !confirmed) {
        return End::Ask(q);
    }
    let mut change = plan.change;
    // the question said what the plan warns of
    change.warnings.clear();
    match usermgmt::apply(lox, &mut change, plan.secret.as_deref()) {
        Ok(()) => End::Done {
            uuid: change.user_uuid,
            warnings: change.warnings.iter().map(|w| sentence(w)).collect(),
        },
        Err(e) => End::Failed(said(e)),
    }
}

fn add(lox: &LoxClient, new: &New) -> Result<End> {
    let plan = plan_new(&Directory::load(lox)?, new)?;
    let mut end = carry_out(lox, plan, new.confirmed);
    if let End::Done { uuid, warnings } = &mut end {
        let set = || -> Result<()> {
            let dir = Directory::load(lox)?;
            let mut change = dir.plan_password(&dir.target(lox, uuid)?, PasswordKind::Login)?;
            usermgmt::apply(lox, &mut change, Some(&new.password))
        };
        if let Err(e) = set() {
            warn("Cannot set the password of a new user", &format!("{e:#}"));
            warnings.push(format!(
                "The user is there, but the password is not set. Set it here: without one, they cannot log in. {}",
                said(e)
            ));
        }
    }
    Ok(end)
}

/// Run a change to the end, also when the page closes, and then look what the
/// program has to take over.
async fn change(app: Arc<App>, f: impl FnOnce(&LoxClient) -> Result<End> + Send + 'static) -> Api {
    may_change(&app)?;
    // not while a save uploads a program without it
    let turn = (tokio::time::timeout(PATIENCE, app.busy.clone().lock_owned()).await)
        .map_err(|_| busy())?;
    let a = app.clone();
    let end = tokio::spawn(async move {
        let end = a.hub.with_client(f).await;
        drop(turn);
        if a.project.is_some() && matches!(end, Ok(End::Done { .. } | End::Failed(_))) {
            tokio::spawn(async move {
                if let Err(e) = look(a, Choices::new()).await {
                    warn("Cannot look for the changed user", &format!("{:#}", e.1));
                }
            });
        }
        end
    })
    .await?;
    match end {
        Ok(End::Ask(q)) => Ok(Json(json!({ "ask": q }))),
        Ok(End::Done { uuid, warnings }) => Ok(Json(json!({"uuid": uuid, "warnings": warnings}))),
        Ok(End::Failed(e)) => {
            warn("Cannot change a user", &format!("{e:#}"));
            Err(refused(e))
        }
        Err(e) => Err(refused(said(e))),
    }
}

pub async fn create(State(app): S, Json(new): Json<New>) -> Api {
    change(app, move |lox| add(lox, &new)).await
}

pub async fn update(State(app): S, Path(uuid): Path<String>, Json(body): Json<ChangeBody>) -> Api {
    change(app, move |lox| {
        let dir = Directory::load(lox)?;
        let target = find(&dir, lox, &uuid)?.context("The Miniserver has no such user.")?;
        let plan = plan(&dir, &target, body.change)?;
        Ok(carry_out(lox, plan, body.confirmed))
    })
    .await
}

// ── Reading a tag ─────────────────────────────────────────────────────────────

/// A tag that is held to a Code Touch.
#[derive(Default)]
struct Reading {
    /// Counts them, so that a page does not take another one for its own
    id: u64,
    stop: Arc<AtomicBool>,
    /// When a page asked last
    heard: Option<Instant>,
    ends: Option<Instant>,
    runs: bool,
    tag: Option<Tag>,
    error: Option<String>,
    warning: Option<String>,
}

#[derive(Clone, Serialize)]
struct Tag {
    id: String,
    /// Why nobody can get it
    taken: Option<String>,
}

impl Users {
    fn reading(&self) -> MutexGuard<'_, Reading> {
        self.reading.lock().unwrap()
    }
}

impl Reading {
    fn view(&self) -> Value {
        let left = (self.ends.filter(|_| self.runs))
            .map_or(0, |t| t.saturating_duration_since(Instant::now()).as_secs());
        json!({
            "id": self.id, "runs": self.runs, "left": left, "tag": self.tag,
            "error": self.error, "warning": self.warning,
        })
    }
}

#[derive(Deserialize)]
pub struct At {
    /// The Code Touch
    reader: String,
}

pub async fn reading(State(app): S) -> Json<Value> {
    let mut r = app.users.reading();
    r.heard = Some(Instant::now());
    Json(r.view())
}

pub async fn stop_reading(State(app): S) -> Json<Value> {
    let r = app.users.reading();
    r.stop.store(true, Ordering::SeqCst);
    Json(r.view())
}

/// Let a Code Touch wait for a tag. Another one ends.
pub async fn read_tag(State(app): S, Json(at): Json<At>) -> Api {
    ready(&app)?;
    let house = app.hub.house();
    let Some(at) = (readers(&house.structure).into_iter()).find(|r| r.uuid == at.reader) else {
        return Err(refused(anyhow!("The Miniserver has no such Code Touch.")));
    };
    let ctrl = &house.structure["controls"][at.uuid.as_str()];
    let me = app.hub.cfg.user.clone();
    let mut touch = nfc_learn::target_of(ctrl, at.uuid, at.name, me).map_err(refused)?;
    if touch.secured {
        touch.visu_password = visu::from_settings(None, &app.hub.cfg).map_err(refused)?;
        if touch.visu_password.is_none() {
            return Err(refused(anyhow!(
                "{} asks for the visualization password, and loxli has none. Set LOX_VISU_PASSWORD for the server, or type the ID of the tag.",
                touch.name
            )));
        }
    }
    let (id, stop) = {
        let mut r = app.users.reading();
        r.stop.store(true, Ordering::SeqCst);
        let now = Instant::now();
        *r = Reading {
            id: r.id + 1,
            runs: true,
            heard: Some(now),
            ends: Some(now + READING),
            ..Reading::default()
        };
        (r.id, r.stop.clone())
    };
    let a = app.clone();
    tokio::spawn(async move {
        let read = async {
            let mut io = (a.users.learn)(a.hub.cfg.clone()).await?;
            let cancel = async {
                while !stop.load(Ordering::SeqCst) && !left_alone(&a.users.reading()) {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            };
            let learned = nfc_learn::learn(&mut *io, &touch, READING, cancel).await?;
            let users = a.hub.with_client(usermgmt::user_list).await?;
            Ok::<_, anyhow::Error>(LearnedTag::new(&touch, learned, &users))
        };
        let end = read.await;
        let stopped = stop.load(Ordering::SeqCst);
        if let Err(e) = &end
            && !stopped
        {
            warn("Cannot read a tag", &format!("{e:#}"));
        }
        let mut r = a.users.reading();
        if r.id != id {
            return;
        }
        r.runs = false;
        match end {
            Ok(t) => {
                r.warning = t.warnings.first().map(|w| sentence(w));
                r.tag = Some(Tag {
                    taken: t.known.then(|| match &t.user {
                        Some(u) => format!("This tag belongs to {u} already. Remove it there first."),
                        None => "This tag is paired already, with a Code Touch or a user loxli does not see.".into(),
                    }),
                    id: t.id,
                });
            }
            Err(_) if stopped => {}
            Err(e) => r.error = Some(unread(&e, &touch.name)),
        }
    });
    Ok(Json(app.users.reading().view()))
}

fn left_alone(r: &Reading) -> bool {
    r.heard.is_none_or(|t| t.elapsed() > SILENCE)
}

/// Why no tag was read, without the commands in the shared errors.
fn unread(e: &anyhow::Error, touch: &str) -> String {
    let text = format!("{e:#}");
    if text.contains("paired already") {
        format!(
            "{touch} knows this tag already, so it opened the door instead of reading it. Remove the tag from its user first."
        )
    } else if text.contains("no NFC tag was read") {
        format!("Nobody held a tag to {touch}. Try again.")
    } else {
        sentence(&text)
    }
}
