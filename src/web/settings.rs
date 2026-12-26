//! The settings of a block: what they are called, what each one is, and the
//! change of one in the source.
//!
//! Which settings there are comes from `loxone_config::form`. The words come
//! from `setting_words`. Name, room and category are settings here as well.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use loxone_config::form::{self, Content, Field, Kind};
use loxone_config::logic::{Attr, RightKind, Value};
use loxone_config::port_meta::port_meta;
use loxone_config::port_names::{key_or_raw, name_of};
use loxone_config::xml::{Element, Node};
use loxone_config::{LoxoneDoc, blockdoc, connectors, kinds};
use serde::{Deserialize, Serialize};

use super::changes::{Group, Said};
use super::guard::{self, Meant};
use super::parts::{Origin, Parts};
use super::rights::{self, Rights};
use super::setting_words::{self as words, Section, Words};
use super::workspace::{Compiled, Workspace};
use crate::logic::{DiffLine, Logic};

pub const TITLE: &str = ".title";
pub const ROOM: &str = ".room";
pub const CATEGORY: &str = ".category";

/// One of what a setting can be.
#[derive(Debug, Clone, Serialize)]
pub struct Choice {
    pub value: Content,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Setting {
    /// Its name in the source
    pub key: String,
    pub name: String,
    /// What Loxone Config calls it
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loxone: Option<&'static str>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub help: String,
    pub section: Section,
    /// `number`, `switch`, `choice`, `text`, `clock` (minutes since midnight),
    /// `stars` or `icon`
    pub kind: &'static str,
    /// `s`, `min`, `°`, `lux`, …
    pub unit: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// The longest text
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,
    /// A text may be empty
    pub empty: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// Shown only on request
    pub advanced: bool,
    /// `None`: something loxli has no word for
    pub value: Option<Content>,
    /// What a new block has
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Content>,
    /// The draft changes it: what the Miniserver has
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<Content>,
    /// More than one: a template says it for so many
    pub shared: usize,
    /// Something is connected, which decides it
    pub connected: bool,
    /// Only Loxone Config can change it, as the source does not declare the block
    pub fixed: bool,
}

#[derive(Debug, Serialize)]
pub struct View {
    pub uuid: String,
    pub title: String,
    /// What kind of block it is, in words
    pub kind: String,
    #[serde(rename = "type")]
    pub typ: String,
    /// What it does
    pub purpose: String,
    /// Its page in Loxone's documentation
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// Its name in the source
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub settings: Vec<Setting>,
    /// What starts and stops the automatic
    pub facts: Vec<String>,
    /// Who sees it in the app
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rights: Option<Rights>,
    pub editable: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingEdit {
    pub key: String,
    /// In the unit of the setting. A number also stands for on (1) and off
    /// (0), and for the choice at that place, from 0.
    pub value: Content,
    /// For every one that comes from the template
    #[serde(default)]
    pub all: bool,
}

pub fn element<'a>(doc: &'a LoxoneDoc, uuid: &str) -> Option<(String, &'a Element)> {
    let o = doc.objects().into_iter().find(|o| o.uuid == uuid)?;
    Some((o.block_type, doc.element_at(&o.path)?))
}

/// The fields of an object with their words, in the order they are shown.
fn worded(typ: &str, el: &Element) -> Vec<(Field, Words)> {
    let mut n = 0;
    let mut all: Vec<(Field, Words)> = form::fields(el)
        .into_iter()
        .map(|f| {
            let w = words::words(typ, &f, n);
            n += usize::from(w.section == Section::Main && !w.advanced);
            (f, w)
        })
        .collect();
    all.sort_by_key(|(_, w)| w.order);
    all
}

/// Two contents are the same but for how a number is rounded.
fn same(a: Option<&Content>, b: Option<&Content>) -> bool {
    match (a, b) {
        (Some(Content::Number(a)), Some(Content::Number(b))) => (a - b).abs() < 1e-6,
        (a, b) => a == b,
    }
}

fn shown((f, w): &(Field, Words)) -> Setting {
    let (unit, by) = words::unit(f);
    let (kind, length, empty) = match &f.kind {
        Kind::Number => ("number", None, false),
        Kind::Switch => ("switch", None, false),
        Kind::Choice(_) => ("choice", None, false),
        Kind::Text { empty, max } => ("text", *max, *empty),
        Kind::Clock => ("clock", None, false),
        Kind::Stars => ("stars", None, false),
        Kind::Icon => ("icon", None, false),
    };
    let choices = match &f.kind {
        Kind::Choice(all) => (all.iter().enumerate())
            .map(|(n, c)| Choice {
                value: c.content.clone(),
                name: w.choice(n, &c.name),
            })
            .collect(),
        _ => Vec::new(),
    };
    Setting {
        key: f.name.clone(),
        name: w.name.clone(),
        loxone: None,
        help: w.help.clone(),
        section: w.section,
        kind,
        unit,
        min: w.min.or(f.min.map(|n| n / by)),
        max: w.max.or(f.max.map(|n| n / by)),
        length,
        empty,
        choices,
        advanced: w.advanced,
        value: words::scaled(f.content.clone(), by),
        default: words::scaled(f.default.clone(), by),
        was: None,
        shared: 1,
        connected: f.wired,
        fixed: false,
    }
}

/// Name, room and category of an object.
struct Place {
    title: String,
    room: Option<String>,
    category: Option<String>,
}

/// The room and category an object is assigned to: their UUIDs.
pub fn assigned(el: &Element) -> (Option<&str>, Option<&str>) {
    let io = el.child_elements().find(|c| c.name == "IoData");
    let get = |a| io.and_then(|io| io.attr(a)).filter(|v| !v.is_empty());
    (get("Pr"), get("Cr"))
}

/// The titles of all rooms or categories, by UUID.
pub(super) fn titles(doc: &LoxoneDoc, typ: &str) -> BTreeMap<String, String> {
    (doc.objects().into_iter())
        .filter(|o| o.block_type == typ)
        .filter_map(|o| Some((o.uuid, o.title?)))
        .collect()
}

impl Place {
    fn of(doc: &LoxoneDoc, el: &Element) -> Place {
        let (room, category) = assigned(el);
        let name = |typ, uuid: Option<&str>| uuid.and_then(|u| titles(doc, typ).remove(u));
        Place {
            title: el.attr_decoded("Title").unwrap_or_default().into_owned(),
            room: name("Place", room),
            category: name("Category", category),
        }
    }
}

/// Name, room and category as settings.
fn place(doc: &LoxoneDoc, el: &Element) -> Vec<Setting> {
    let at = Place::of(doc, el);
    let one = |key: &str, name: &str, help: &str, kind, value: Option<String>| Setting {
        key: key.into(),
        name: name.into(),
        loxone: None,
        help: help.into(),
        section: Section::Place,
        kind,
        unit: "",
        min: None,
        max: None,
        length: None,
        empty: false,
        choices: Vec::new(),
        advanced: false,
        value: value.map(Content::Text),
        default: None,
        was: None,
        shared: 1,
        connected: false,
        fixed: false,
    };
    let mut out = vec![one(TITLE, "Name", "", "text", Some(at.title))];
    let (room, category) = assigned(el);
    let assign = |key, name, typ, now: Option<String>| {
        let mut names: Vec<String> = titles(doc, typ).into_values().collect();
        names.sort_by_key(|n| n.to_lowercase());
        // a name that two have does not say which
        let all = names.clone();
        names.retain(|n| all.iter().filter(|x| *x == n).count() == 1);
        Setting {
            choices: (names.into_iter())
                .map(|n| Choice {
                    value: Content::Text(n.clone()),
                    name: n,
                })
                .collect(),
            ..one(key, name, "", "choice", now)
        }
    };
    // something that has none yet can get one
    let typ = el.attr("Type").unwrap_or_default();
    let can = kinds::kind(typ).is_some() && super::create::placed(typ);
    if can || room.is_some() {
        out.push(assign(ROOM, "Room", "Place", at.room));
    }
    if can || category.is_some() {
        out.push(assign(CATEGORY, "Category", "Category", at.category));
    }
    out
}

/// The settings of a block.
pub fn view(
    doc: &LoxoneDoc,
    source: Option<(&Workspace, &Compiled)>,
    uuid: &str,
    names: &HashMap<String, String>,
) -> Result<View> {
    let (typ, el) = element(doc, uuid).context("The Miniserver does not have this")?;
    let logic = Logic::parse(&doc.to_bytes())?;
    let parts = source
        .map(|(ws, c)| Parts::new(ws, c, &logic))
        .transpose()?;
    let mut settings: Vec<Setting> = Vec::new();
    for f in worded(&typ, el) {
        let mut s = shown(&f);
        s.loxone = port_meta(&typ, &s.key).and_then(|m| m.label);
        if let Some(p) = &parts {
            let origin = p.origin(uuid, &s.key);
            s.connected |= origin == Origin::Connected;
            s.fixed = !f.0.anywhere && !p.declares(uuid);
            if origin == Origin::Template {
                s.shared = p.sharing(uuid, &s.key).len();
            }
        }
        settings.push(s);
    }
    for mut s in place(doc, el) {
        s.fixed = parts.as_ref().is_some_and(|p| match s.key.as_str() {
            TITLE => !p.renames(uuid),
            _ => false,
        });
        settings.push(s);
    }
    if let Some((_, c)) = source
        && let Some((_, el)) = element(&c.base, uuid)
    {
        let before: Vec<Setting> = (worded(&typ, el).iter().map(shown))
            .chain(place(&c.base, el))
            .collect();
        for s in &mut settings {
            let was = before.iter().find(|b| b.key == s.key);
            if let Some(was) = was.filter(|b| !same(b.value.as_ref(), s.value.as_ref())) {
                s.was = was.value.clone();
            }
        }
    }
    let editable = parts.as_ref().is_some_and(|p| p.reachable(uuid));
    let block = logic.blocks.get(uuid);
    Ok(View {
        uuid: uuid.into(),
        title: el.attr_decoded("Title").unwrap_or_default().into_owned(),
        kind: words::kind_name(&typ),
        purpose: words::purpose(&typ),
        docs: blockdoc::kb_url(&typ),
        room: block.and_then(|b| b.room.clone()),
        slug: parts.as_ref().and_then(|p| p.name_of(uuid)),
        settings,
        facts: match typ.as_str() {
            "CalendarEntry" => calendar(doc, el),
            _ => facts(&typ, &logic, uuid, names),
        },
        rights: RightKind::Permissions
            .takes(&typ)
            .then(|| rights::view(doc, el, uuid, parts.as_ref())),
        editable,
        typ,
    })
}

/// The mode and the days of a calendar entry.
fn calendar(doc: &LoxoneDoc, el: &Element) -> Vec<String> {
    let (mode, days) = form::calendar(doc, el);
    (mode.map(|m| format!("Switches on: {m}")).into_iter())
        .chain(days.map(|d| format!("When: {d}")))
        .collect()
}

/// What starts and stops the sun automatic of a blind.
fn facts(typ: &str, logic: &Logic, uuid: &str, names: &HashMap<String, String>) -> Vec<String> {
    let mut facts: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    if typ == "AutoJalousie" {
        for w in logic.connections().iter().filter(|w| w[2] == uuid) {
            let what = match name_of(typ, &w[3]) {
                "AutoShade" => "The sun automatic starts with",
                "DisableAutoShade" => "The sun automatic is off while on",
                "RestartAutoShade" => "The sun automatic starts again with",
                "Safety" => "Protected by",
                _ => continue,
            };
            let who = names.get(&w[0]).cloned().unwrap_or(logic.label(&w[0]));
            let all = facts.entry(what).or_default();
            if !all.contains(&who) {
                all.push(who);
            }
        }
    }
    (facts.into_iter())
        .map(|(what, who)| format!("{what}: {}", who.join(", ")))
        .collect()
}

/// A content as the setting takes it: a number stands for on and off, and for
/// a choice.
fn meant(field: &Field, by: f64, value: &Content) -> Content {
    match (&field.kind, value) {
        (Kind::Switch, Content::Number(n)) => Content::On(*n != 0.0),
        (Kind::Choice(all), Content::Number(n)) => {
            let known = all.iter().any(|c| c.content == *value);
            match all.get(*n as usize) {
                Some(c) if !known => c.content.clone(),
                _ => value.clone(),
            }
        }
        (_, Content::Number(n)) => Content::Number(n * by),
        _ => value.clone(),
    }
}

/// A value as the source writes it, like the one that was there: 90 stays a
/// plain number, and so does 1 for on.
fn like(value: &Value, content: &Content, old: Option<&Value>) -> Value {
    match (old, content) {
        (Some(Value::Number(_)), Content::Number(n)) if matches!(value, Value::Unit { .. }) => {
            Value::Number(((n * 1e6).round() / 1e6).to_string())
        }
        (Some(Value::Number(_)), Content::On(b)) => Value::Number(u8::from(*b).to_string()),
        _ => value.clone(),
    }
}

/// A range in words, in the unit that is shown.
fn range(s: &Setting) -> String {
    let unit = match s.unit {
        "" => String::new(),
        "°" => "°".into(),
        u => format!(" {u}"),
    };
    match (s.min, s.max) {
        (Some(a), Some(b)) => format!("not between {a} and {b}{unit}"),
        (Some(a), None) => format!("less than {a}{unit}"),
        (None, Some(b)) => format!("more than {b}{unit}"),
        (None, None) => "not a value for this".into(),
    }
}

/// Change settings of a block, in the source.
pub fn edit(ws: &mut Workspace, c: &Compiled, uuid: &str, edits: &[SettingEdit]) -> Result<()> {
    edit_meaning(ws, c, uuid, edits, Meant::default()).map(drop)
}

/// The same, when something else than the settings may change as well. Returns
/// the program after it.
pub(super) fn edit_meaning(
    ws: &mut Workspace,
    c: &Compiled,
    uuid: &str,
    edits: &[SettingEdit],
    mut allowed: Meant,
) -> Result<Arc<Compiled>> {
    let (typ, el) = element(&c.doc, uuid).context("The Miniserver does not have this")?;
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let mut parts = Parts::new(ws, c, &logic)?;
    if !parts.reachable(uuid) {
        bail!("loxli cannot change this here. Change it in the source.");
    }
    let mut expected: Vec<(String, Content)> = Vec::new();
    let fields = worded(&typ, el);
    let places = place(&c.doc, el);
    for e in edits {
        if let Some(s) = places.iter().find(|s| s.key == e.key) {
            let Content::Text(text) = &e.value else {
                bail!("{}: takes a text", s.name);
            };
            let text = text.trim();
            let value = Content::Text(text.into());
            if s.value.as_ref() == Some(&value) {
                continue;
            }
            put_place(&mut parts, &mut allowed, &c.doc, uuid, s, text)
                .with_context(|| s.name.clone())?;
            expected.push((e.key.clone(), value));
            continue;
        }
        let known = fields
            .iter()
            .find(|(f, _)| f.name == e.key)
            .with_context(|| format!("There is no setting {}", e.key))?;
        let (field, setting) = (&known.0, shown(known));
        let name = &setting.name;
        let by = words::unit(field).1;
        if let Content::Number(n) = e.value
            && field.kind == Kind::Number
            && !(n.is_finite()
                && setting.min.is_none_or(|m| n >= m)
                && setting.max.is_none_or(|m| n <= m))
        {
            bail!("{name}: {n} is {}", range(&setting));
        }
        let content = meant(field, by, &e.value);
        let value =
            (field.value(&typ, &content)).map_err(|why| anyhow::anyhow!("{name}: {why}"))?;
        // the number of a device is stored without its colons
        let content = match (&field.kind, &value) {
            (Kind::Text { .. }, Value::Str(text)) => Content::Text(text.clone()),
            _ => content,
        };
        if field.wired {
            bail!("{name}: something else decides this");
        }
        if same(field.content.as_ref(), Some(&content)) && !e.all {
            continue;
        }
        if !field.anywhere && !parts.declares(uuid) {
            bail!("{name}: the source does not declare this block. Change it in Loxone Config.");
        }
        let write = |old: Option<&Value>| like(&value, &content, old);
        let uuids = parts
            .set(uuid, &field.name, e.all, &write)
            .with_context(|| name.clone())?;
        let key = key_or_raw(&typ, &field.name).to_string();
        for u in uuids {
            // an energy flow monitor tells the meters in it
            for inner in inside(&c.doc, &u) {
                allowed.settings.push((inner, key.clone()));
            }
            allowed.settings.push((u, key.clone()));
        }
        expected.push((e.key.clone(), content));
    }
    parts.store(ws);
    let after = ws.compile_after(c).context("This does not work")?;
    guard::only(&c.doc, &after.doc, &allowed)?;
    let (_, el) = element(&after.doc, uuid).context("The block is gone")?;
    let places = place(&after.doc, el);
    for (key, content) in expected {
        let now = match places.iter().find(|s| s.key == key) {
            Some(s) => s.value.clone(),
            None => form::field(el, &key).and_then(|f| f.content),
        };
        if !same(now.as_ref(), Some(&content)) {
            bail!("loxli cannot set this here. Change it in the source.");
        }
    }
    Ok(after)
}

/// The objects in another.
pub(super) fn inside(doc: &LoxoneDoc, uuid: &str) -> Vec<String> {
    let all = doc.objects();
    let Some(at) = all.iter().find(|o| o.uuid == uuid).map(|o| o.path.clone()) else {
        return Vec::new();
    };
    (all.into_iter())
        .filter(|o| o.path.len() > at.len() && o.path.starts_with(&at))
        .map(|o| o.uuid)
        .collect()
}

/// Another name, room or category.
fn put_place(
    parts: &mut Parts,
    allowed: &mut Meant,
    doc: &LoxoneDoc,
    uuid: &str,
    s: &Setting,
    text: &str,
) -> Result<()> {
    let (typ, attr) = match s.key.as_str() {
        TITLE => {
            if text.is_empty() {
                bail!("It needs a name");
            }
            if text.chars().any(char::is_control) {
                bail!("A name is one line");
            }
            if let Some(kept) = connectors::title_save_rewrite(parts.type_of(uuid), text) {
                bail!("Loxone Config would make this {kept:?}. Use that, or another name.");
            }
            let old = match &s.value {
                Some(Content::Text(t)) => t.as_str(),
                _ => "",
            };
            parts.rename(uuid, old, text)?;
            allowed.renamed.insert(uuid.into());
            // the group that holds the rights of a room has its name
            let group = element(doc, uuid).and_then(|(_, el)| el.attr("RGR"));
            allowed.renamed.extend(group.map(Into::into));
            return Ok(());
        }
        ROOM => ("Place", Attr::Room),
        _ => ("Category", Attr::Category),
    };
    let target = (titles(doc, typ).into_iter())
        .find(|(_, t)| t == text)
        .map(|(u, _)| u)
        .with_context(|| format!("There is no {text}"))?;
    // a device takes its inputs and outputs along
    let all = doc.objects();
    let path = (all.iter().find(|o| o.uuid == uuid)).map_or(&[][..], |o| &o.path);
    let at = |path: &[usize]| {
        let (room, category) = assigned(doc.element_at(path)?);
        if attr == Attr::Room { room } else { category }
    };
    let old = at(path);
    parts.assign(uuid, attr, &target, text)?;
    for o in all.iter().filter(|o| o.path.starts_with(path)) {
        // the source may say the same of each
        if o.uuid != uuid && at(&o.path) == old && parts.assigns(&o.uuid, attr) {
            parts.assign(&o.uuid, attr, &target, text)?;
        }
        allowed.placed.insert(o.uuid.clone());
    }
    Ok(())
}

// ── What a draft changes ──────────────────────────────────────────────────────

/// A value in words.
pub fn said(s: &Setting, value: Option<&Content>) -> String {
    let Some(v) = value else {
        return match s.section {
            Section::Place => "none",
            _ => "something else",
        }
        .into();
    };
    if let Some(c) = s.choices.iter().find(|c| c.value == *v) {
        return match s.section {
            Section::Place => c.name.clone(),
            _ => c.name.to_lowercase(),
        };
    }
    match v {
        Content::On(b) => if *b { "on" } else { "off" }.into(),
        Content::Text(t) if t.is_empty() => "nothing".into(),
        Content::Text(t) => t.clone(),
        Content::Number(n) => match s.unit {
            _ if s.kind == "clock" => format!("{:02}:{:02}", *n as u32 / 60, *n as u32 % 60),
            "s" if *n >= 60.0 && n % 60.0 == 0.0 => format!("{} min", n / 60.0),
            "" => n.to_string(),
            "°" => format!("{n}°"),
            u => format!("{n} {u}"),
        },
    }
}

/// What changes about a setting.
fn line(from: &Setting, to: &Setting) -> String {
    format!(
        "{}: {} → {}",
        to.name,
        said(from, from.value.as_ref()),
        said(to, to.value.as_ref())
    )
}

/// The settings of an object that differ, before and after.
fn differing(typ: &str, a: &Element, b: &Element) -> Vec<(Setting, Setting)> {
    let mut before: Vec<Setting> = worded(typ, a).iter().map(shown).collect();
    let mut out = Vec::new();
    for to in worded(typ, b).iter().map(shown) {
        let Some(at) = before.iter().position(|f| f.key == to.key) else {
            continue;
        };
        let from = before.swap_remove(at);
        // a connection took the value's place, or gave it back
        if !same(from.value.as_ref(), to.value.as_ref()) && from.connected == to.connected {
            out.push((from, to));
        }
    }
    out
}

/// A line of the diff about a setting, in words.
pub fn in_words(a: &LoxoneDoc, b: &LoxoneDoc, l: &DiffLine) -> Option<String> {
    let uuid = l.block.as_deref()?;
    let ((typ, was), (_, is)) = (element(a, uuid)?, element(b, uuid)?);
    let (from, to) = (differing(&typ, was, is).into_iter())
        .find(|(_, to)| (l.text).contains(&format!(" · {}  ", key_or_raw(&typ, &to.key))))?;
    let title = is.attr_decoded("Title").unwrap_or_default();
    Some(format!("{title}: {}", line(&from, &to)))
}

/// The element without the objects in it says the same.
fn unchanged(a: &Element, b: &Element) -> bool {
    let own = |e: &Element| {
        (e.children.iter())
            .filter(|n| !matches!(n, Node::Element(c) if c.name == "C"))
            .cloned()
            .collect::<Vec<Node>>()
    };
    a.attrs == b.attrs && own(a) == own(b)
}

/// What changes about settings.
pub fn changes(c: &Compiled, names: &HashMap<String, String>, covered: &mut Said) -> Vec<Group> {
    // the blinds of a template change alike
    // UUID, name, kind
    type Who = (String, String, String);
    let mut by_lines: Vec<(Vec<String>, Vec<Who>)> = Vec::new();
    let old: HashMap<String, Vec<usize>> = (c.base.objects().into_iter())
        .map(|o| (o.uuid, o.path))
        .collect();
    // what each says, by its place in the program
    let mut moved: Vec<(Vec<usize>, Vec<String>)> = Vec::new();
    for o in c.doc.objects() {
        let typ = o.block_type.as_str();
        if guard::reference(typ) || super::blocks::OTHER.contains(&typ) {
            continue;
        }
        let (Some(a), Some(b)) = (
            old.get(&o.uuid).and_then(|p| c.base.element_at(p)),
            c.doc.element_at(&o.path),
        ) else {
            continue;
        };
        if unchanged(a, b) {
            continue;
        }
        let mut lines = Vec::new();
        // leaves out what went along with the object around it
        let mut along = |lines: &mut Vec<String>, from: &Setting, to: &Setting| {
            // each kind of block has its own words for a setting
            let what = format!("{}: {:?} → {:?}", to.key, from.value, to.value);
            let with = (moved.iter()).any(|(at, l)| o.path.starts_with(at) && l.contains(&what));
            match moved.iter_mut().find(|(at, _)| *at == o.path) {
                Some((_, l)) => l.push(what),
                None => moved.push((o.path.clone(), vec![what])),
            }
            if !with {
                lines.push(line(from, to));
            }
        };
        for (from, to) in differing(&o.block_type, a, b) {
            let key = key_or_raw(&o.block_type, &to.key).to_string();
            covered.params.push((o.uuid.clone(), key));
            along(&mut lines, &from, &to);
        }
        let (was, is) = (place(&c.base, a), place(&c.doc, b));
        for to in &is {
            let Some(from) = was.iter().find(|f| f.key == to.key) else {
                continue;
            };
            if from.value == to.value {
                continue;
            }
            if to.key == TITLE {
                let raw = |s: &Setting| match &s.value {
                    Some(Content::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                let line = format!("~ rename {} → {}", raw(from), raw(to));
                // a name that Loxone Config translates is marked in the diff
                covered.lines.insert(format!("{line}  (locale)"));
                covered.lines.insert(line);
                lines.push(self::line(from, to));
            } else {
                along(&mut lines, from, to);
            }
        }
        if lines.is_empty() {
            continue;
        }
        let name = names
            .get(&o.uuid)
            .or(o.title.as_ref())
            .cloned()
            .unwrap_or_default();
        let kind = match o.block_type.as_str() {
            "AutoJalousie" => "blinds".into(),
            "LightController2" => "lights".into(),
            _ => "things".to_string(),
        };
        match by_lines.iter_mut().find(|(l, _)| *l == lines) {
            Some((_, who)) => who.push((o.uuid, name, kind)),
            None => by_lines.push((lines, vec![(o.uuid, name, kind)])),
        }
    }
    let mut out: Vec<Group> = by_lines
        .into_iter()
        .flat_map(|(lines, who)| {
            let group = |title: String, at: Option<String>, about: Vec<String>| Group {
                subject: format!("Settings of {title}"),
                title,
                to: at.as_ref().map(|u| format!("/config/{u}")),
                at,
                lines: lines.clone(),
                about,
            };
            if who.len() > 3 {
                let all = who.iter().map(|w| w.0.clone()).collect();
                vec![group(format!("{} {}", who.len(), who[0].2), None, all)]
            } else {
                (who.into_iter())
                    .map(|(uuid, name, _)| group(name, Some(uuid), Vec::new()))
                    .collect()
            }
        })
        .collect();
    out.extend(rights::changes(c, names, covered));
    out
}
