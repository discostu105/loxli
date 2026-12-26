//! The groups of users: what their members may do on the Miniserver.
//!
//! A group is part of the program, so a change to it goes into the draft and
//! counts after a save. Who is in a group is not: that is up to `users`.

use std::collections::BTreeSet;

use anyhow::{Context, Result, anyhow, bail};
use loxone_config::LoxoneDoc;
use loxone_config::form::Content;
use loxone_config::logic::Value;
use loxone_config::logic::groups::{self, DENIED, GRANTED, RIGHTS, TYPE};
use loxone_config::xml::Element;
use serde::{Deserialize, Serialize};

use super::changes::{Group, Said};
use super::create::{self, Deletable, New};
use super::guard::Meant;
use super::settings::{self, SettingEdit, TITLE, element};
use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;
use crate::push_users::{LockedOut, check_rights};

/// The display name, and no messages about the state of the system.
const DESC: &str = "Desc";
const SILENT: &str = "NoStatusPush";

// ── Words ─────────────────────────────────────────────────────────────────────

/// A right, in words for everyone.
#[derive(Debug, Serialize)]
pub struct Right {
    /// As the source has it
    pub word: &'static str,
    /// What members do with it, to follow "Members may"
    pub name: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub help: &'static str,
    /// Why to think twice
    #[serde(skip_serializing_if = "str::is_empty")]
    pub warning: &'static str,
    /// Its name in Loxone Config
    pub label: &'static str,
    /// It is about looking after the Miniserver, not about using the house
    pub care: bool,
    /// The right that brings it along
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with: Option<&'static str>,
    /// Members can be forbidden it and still have that other right
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deniable: bool,
}

/// The rights in the order of the page: word, name, help, warning.
const WORDS: [(&str, &str, &str, &str); 11] = [
    (
        "apps",
        "Use the app and the website",
        "Without it, members cannot log in there",
        "",
    ),
    (
        "own password",
        "Change their own password",
        "Also their own NFC tags and codes",
        "",
    ),
    (
        "scenes",
        "Make automatic rules and scenes",
        "In the app",
        "",
    ),
    (
        "operating times",
        "Change when operating modes are on",
        "Such as the days of a vacation",
        "",
    ),
    (
        "edit interface",
        "Change names and icons in the app",
        "For everybody in the house",
        "",
    ),
    (
        "system messages",
        "Get system messages",
        "Such as a device that does not answer",
        "",
    ),
    (
        "users",
        "Manage users",
        "Add, change and delete them",
        "Members can let anybody in and change passwords.",
    ),
    (
        "config",
        "Change the program",
        "With Loxone Config or loxli",
        "Members can change everything the house does.",
    ),
    (
        "ftp",
        "Read and write the files of the Miniserver",
        "Over FTP. Changing the program with loxli needs it",
        "Members can read the program with the hashes of all passwords.",
    ),
    ("update", "Update the Miniserver", "", ""),
    (
        "backup",
        "Make backups of the Miniserver",
        "",
        "A backup has the program with the hashes of all passwords.",
    ),
];

/// Where looking after the Miniserver begins.
const CARE: usize = 6;

fn right(word: &str) -> Option<&'static groups::Right> {
    RIGHTS.iter().find(|r| r.word == word)
}

/// Every right there is to give.
fn rights() -> Vec<Right> {
    (WORDS.iter().enumerate())
        .filter_map(|(i, &(word, name, help, warning))| {
            Some(Right {
                word,
                name,
                help,
                warning,
                label: right(word)?.label,
                care: i >= CARE,
                with: match word {
                    "update" | "backup" => Some("config"),
                    "own password" => Some("users"),
                    _ => None,
                },
                deniable: word == "own password",
            })
        })
        .collect()
}

/// "use the app and the website, manage users": to follow "Members may".
fn in_words(words: &[&str]) -> String {
    let name = |(word, name, ..): &(&str, &str, &str, &str)| {
        let (first, rest) = name.split_at(1);
        words
            .contains(word)
            .then(|| format!("{}{rest}", first.to_lowercase()))
    };
    WORDS.iter().filter_map(name).collect::<Vec<_>>().join(", ")
}

// ── Showing ───────────────────────────────────────────────────────────────────

/// A group, as the list has it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub uuid: String,
    pub name: String,
    /// Its display name
    pub description: String,
    /// What members may do, as the source says it
    pub rights: Vec<&'static str>,
    /// What they never may, even when another group lets them
    pub denies: Vec<&'static str>,
    /// Members get no messages about the state of the system
    pub silent: bool,
    /// Members may do everything
    pub everything: bool,
    /// Loxone Config made it with the project, and it stays as it is
    pub built_in: bool,
    /// What the draft does: `new` or `changed`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub groups: Vec<Line>,
    pub rights: Vec<Right>,
    /// Why there are no changes here
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct View {
    #[serde(flatten)]
    pub line: Line,
    /// All there are to choose from
    pub all: Vec<Right>,
    /// Why the group cannot change
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
    /// Why its rights cannot, when the rest can
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_rights: Option<String>,
    /// Why what it denies cannot
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_denies: Option<String>,
    pub delete: Deletable,
}

const NO_PROJECT: &str = "loxli has no project here, so it only shows the groups.";

/// The rights of a group: the words, with those another right brings along.
fn words(el: &Element, attr: &str) -> Vec<&'static str> {
    let bits: i64 = el.attr(attr).and_then(|v| v.parse().ok()).unwrap_or(0);
    let has = |word: &&str| right(word).is_some_and(|r| bits & r.bit != 0);
    WORDS.iter().map(|w| w.0).filter(has).collect()
}

fn line(uuid: &str, el: &Element) -> Line {
    let text = |attr| el.attr_decoded(attr).unwrap_or_default().into_owned();
    Line {
        uuid: uuid.into(),
        name: text("Title"),
        description: text("Desc"),
        rights: words(el, GRANTED),
        denies: words(el, DENIED),
        silent: el.attr("SL") == Some("true"),
        everything: el.attr(GRANTED) == Some("-1"),
        built_in: groups::is_built_in(el),
        draft: None,
    }
}

/// The groups of a program, in its order.
fn lines(doc: &LoxoneDoc) -> Vec<Line> {
    (doc.objects().into_iter())
        .filter(|o| o.block_type == TYPE)
        .filter_map(|o| Some(line(&o.uuid, doc.element_at(&o.path)?)))
        .collect()
}

/// The groups, with what the draft does to each.
fn drafted(doc: &LoxoneDoc, base: Option<&LoxoneDoc>) -> Vec<Line> {
    let before = base.map(lines);
    let mut all = lines(doc);
    for l in &mut all {
        let Some(before) = &before else { continue };
        l.draft = match before.iter().find(|b| b.uuid == l.uuid) {
            None => Some("new"),
            Some(b) if b != l => Some("changed"),
            Some(_) => None,
        };
    }
    all
}

pub fn list(doc: &LoxoneDoc, source: Option<(&Workspace, &Compiled)>) -> Overview {
    Overview {
        groups: drafted(doc, source.map(|(_, c)| &c.base)),
        rights: rights(),
        fixed: source.is_none().then(|| NO_PROJECT.into()),
    }
}

/// The groups in a group, however deep.
fn inside(doc: &LoxoneDoc, uuid: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut open = vec![uuid.to_string()];
    while let Some(u) = open.pop() {
        let list = element(doc, &u)
            .and_then(|(_, el)| el.attr("UserGroups").map(String::from))
            .unwrap_or_default();
        for inner in list.split(',').map(str::trim).filter(|u| !u.is_empty()) {
            if found.insert(inner.to_string()) {
                open.push(inner.to_string());
            }
        }
    }
    found
}

pub fn view(doc: &LoxoneDoc, source: Option<(&Workspace, &Compiled)>, uuid: &str) -> Result<View> {
    let all = drafted(doc, source.map(|(_, c)| &c.base));
    let line = (all.iter().find(|l| l.uuid == uuid))
        .cloned()
        .context("The program has no such group")?;
    let named = |test: &dyn Fn(&Line) -> bool| -> Option<&str> {
        all.iter().find(|l| test(l)).map(|l| l.name.as_str())
    };
    let outer = named(&|l| l.uuid != uuid && inside(doc, &l.uuid).contains(uuid));
    let inner = inside(doc, uuid);
    let inner = named(&|l| inner.contains(&l.uuid));
    let fixed = match (source, line.built_in) {
        (None, _) => Some(NO_PROJECT.to_string()),
        (_, true) => Some("This group comes with every Miniserver, and stays as it is.".into()),
        _ => None,
    };
    let delete = match (source, &fixed) {
        (Some((ws, c)), None) => {
            let logic = Logic::parse(&doc.to_bytes())?;
            create::deletable(ws, c, &logic, uuid, &Default::default())
        }
        _ => Deletable::no(""),
    };
    Ok(View {
        fixed_rights: outer.map(|o| {
            format!("This group is in the group {o} and has its rights as well. Change them in Loxone Config.")
        }),
        fixed_denies: inner.map(|i| {
            format!("The group {i} is in this one. Change this list in Loxone Config.")
        }),
        line,
        all: rights(),
        fixed,
        delete,
    })
}

// ── Changing ──────────────────────────────────────────────────────────────────

/// A group as the form has it.
#[derive(Debug, Clone, Deserialize)]
pub struct Edit {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub rights: Vec<String>,
    #[serde(default)]
    pub denies: Vec<String>,
    #[serde(default)]
    pub silent: bool,
}

/// The words of a list, in the order of the source.
fn list_of(words: &[String]) -> Result<String> {
    if let Some(w) = words.iter().find(|w| right(w).is_none()) {
        bail!("There is no right {w}");
    }
    let all: Vec<&str> = (RIGHTS.iter())
        .map(|r| r.word)
        .filter(|w| words.iter().any(|x| x == w))
        .collect();
    Ok(match all.is_empty() {
        true => "none".into(),
        false => all.join(", "),
    })
}

/// A right cannot be in both lists. The compiler says so as well, in words for
/// the source.
fn apart(edit: &Edit) -> Result<()> {
    let has = |list: &[String], word: &str| {
        list.iter().any(|w| w == word)
            || (rights().iter())
                .any(|r| r.word == word && !r.deniable && list.iter().any(|w| Some(&**w) == r.with))
    };
    let both: Vec<&str> = (WORDS.iter().map(|w| w.0))
        .filter(|w| has(&edit.rights, w) && has(&edit.denies, w))
        .collect();
    if !both.is_empty() {
        bail!(
            "Members cannot be allowed and forbidden the same: {}.",
            in_words(&both)
        );
    }
    Ok(())
}

/// Refuse what takes loxli's own rights away, in the words of the page.
fn keeps_rights(c: &Compiled, after: &LoxoneDoc, me: &str) -> Result<()> {
    check_rights(&c.doc, after, Some(me)).map_err(locked_out)
}

pub fn locked_out(e: LockedOut) -> anyhow::Error {
    let words: Vec<&str> = (RIGHTS.iter())
        .filter(|r| e.rights.contains(&r.label))
        .map(|r| r.word)
        .collect();
    let what = in_words(&words);
    match e.user {
        Some(user) => anyhow!(
            "loxli connects to the Miniserver as {user} and would lock itself out: this user has to be able to {what}."
        ),
        None => {
            anyhow!("Then nobody could do this any more: {what}. Let another group do it first.")
        }
    }
}

/// Make a group, in the source. Returns its UUID.
pub fn create(ws: &mut Workspace, c: &Compiled, edit: &Edit) -> Result<String> {
    apart(edit)?;
    let text = |s: String| Value::Str(s);
    let mut says = vec![(GRANTED, text(list_of(&edit.rights)?))];
    if !edit.denies.is_empty() {
        says.push((DENIED, text(list_of(&edit.denies)?)));
    }
    if edit.silent {
        says.push((SILENT, Value::Bool(true)));
    }
    let description = edit.description.trim();
    if description.chars().any(char::is_control) {
        bail!("The display name is one line");
    }
    if !description.is_empty() {
        says.push((DESC, text(description.into())));
    }
    let new = New {
        typ: TYPE.into(),
        name: edit.name.clone(),
        ..New::default()
    };
    let says = (says.into_iter()).map(|(key, value)| format!("{key}: {value}"));
    create::create_with(ws, c, &new, says.collect())
}

/// Change a group, in the source. `me` is the user loxli connects as.
pub fn edit(ws: &mut Workspace, c: &Compiled, uuid: &str, edit: &Edit, me: &str) -> Result<()> {
    let v = view(&c.doc, Some((ws, c)), uuid)?;
    if let Some(why) = v.fixed {
        bail!(why);
    }
    apart(edit)?;
    let was = v.line;
    let mut edits = Vec::new();
    let mut set = |key: &str, value| {
        edits.push(SettingEdit {
            key: key.into(),
            value,
            all: false,
        });
    };
    if edit.name.trim() != was.name {
        let name = edit.name.trim();
        if lines(&c.doc)
            .iter()
            .any(|l| l.uuid != uuid && l.name == name)
        {
            bail!("There is one with this name already");
        }
        set(TITLE, Content::Text(name.into()));
    }
    if edit.description.trim() != was.description {
        set(DESC, Content::Text(edit.description.trim().into()));
    }
    if edit.silent != was.silent {
        set(SILENT, Content::On(edit.silent));
    }
    for (key, words, was, fixed) in [
        (GRANTED, &edit.rights, &was.rights, &v.fixed_rights),
        (DENIED, &edit.denies, &was.denies, &v.fixed_denies),
    ] {
        let same = words.len() == was.len() && words.iter().all(|w| was.contains(&w.as_str()));
        if same {
            continue;
        }
        if let Some(why) = v.fixed_rights.as_ref().or(fixed.as_ref()) {
            bail!("{why}");
        }
        set(key, Content::Text(list_of(words)?));
    }
    if edits.is_empty() {
        return Ok(());
    }
    // the groups in it have its rights as well
    let mut meant = Meant::default();
    for u in inside(&c.doc, uuid) {
        meant.settings.push((u.clone(), GRANTED.into()));
        meant.groups.insert(u);
    }
    meant.groups.insert(uuid.into());
    let after = settings::edit_meaning(ws, c, uuid, &edits, meant)?;
    keeps_rights(c, &after.doc, me)
}

// ── What a draft does ─────────────────────────────────────────────────────────

/// What a draft changes about groups.
pub fn changes(c: &Compiled, covered: &mut Said) -> Vec<Group> {
    let (was, is) = (lines(&c.base), lines(&c.doc));
    let group = |l: &Line, subject: String, to: bool, lines: Vec<String>| Group {
        subject,
        title: format!("Group {}", l.name),
        to: to.then(|| format!("/users/groups/{}", l.uuid)),
        at: None,
        lines,
        about: Vec::new(),
    };
    let mut out = Vec::new();
    for l in &is {
        let old = was.iter().find(|o| o.uuid == l.uuid);
        if old == Some(l) {
            continue;
        }
        covered.objects.insert(l.uuid.clone());
        let mut lines = Vec::new();
        let subject = match old {
            None => {
                lines.push("New. Nobody is in it yet.".to_string());
                format!("New group {}", l.name)
            }
            Some(o) => {
                if o.name != l.name {
                    lines.push(format!("Name: {} → {}", o.name, l.name));
                }
                format!("Rights of the group {}", l.name)
            }
        };
        let none = Vec::new();
        let differ = |of: fn(&Line) -> &Vec<&'static str>| {
            let (a, b) = (old.map_or(&none, of), of(l));
            let only = |x: &Vec<&'static str>, y: &Vec<&'static str>| {
                in_words(&(x.iter().filter(|w| !y.contains(w)).copied()).collect::<Vec<_>>())
            };
            (only(b, a), only(a, b))
        };
        let (more, less) = differ(|l| &l.rights);
        let (denied, free) = differ(|l| &l.denies);
        for (what, words) in [
            (
                if old.is_none() {
                    "Members may"
                } else {
                    "Members may now"
                },
                more,
            ),
            ("Members may no longer", less),
            ("Even when another group lets them, members may not", denied),
            ("No longer forbidden", free),
        ] {
            if !words.is_empty() {
                lines.push(format!("{what}: {words}"));
            }
        }
        let description = old.map_or("", |o| &o.description);
        if description != l.description {
            let or = |s: &str| if s.is_empty() { "none" } else { s }.to_string();
            let from = old.map_or(String::new(), |o| format!("{} → ", or(&o.description)));
            lines.push(format!("Display name: {from}{}", or(&l.description)));
        }
        if old.is_some_and(|o| o.silent) != l.silent {
            lines.push(match l.silent {
                true => "Members get no push messages about the state of the system".into(),
                false => "Members get push messages about the state of the system again".into(),
            });
        }
        out.push(group(l, subject, true, lines));
    }
    for o in was.iter().filter(|o| is.iter().all(|l| l.uuid != o.uuid)) {
        covered.objects.insert(o.uuid.clone());
        let lines = vec!["Deleted".to_string()];
        out.push(group(
            o,
            format!("Delete the group {}", o.name),
            false,
            lines,
        ));
    }
    out
}
