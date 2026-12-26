//! Making a block, and deleting one.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use loxone_config::access::PrincipalKind;
use loxone_config::connectors;
use loxone_config::kinds::{self, Place};
use loxone_config::logic::{
    Attr, AttrDecl, BlockDecl, Item, Module, RemovedDecl, Value, calendar_mode, groups,
};
use loxone_config::xml::Element;
use loxone_config::{LoxoneDoc, logic::ExternDecl};
use serde::{Deserialize, Serialize};

use super::guard::{self, Meant};
use super::kind_words;
use super::parts::{Decl, Parts};
use super::settings::{assigned, element, inside, titles};
use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;

// ── What there is to make ─────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct View {
    pub kinds: Vec<KindView>,
    pub rooms: Vec<String>,
    pub categories: Vec<String>,
    /// The pages that a new block can go on
    pub pages: Vec<Page>,
    /// Whether it can go on a page of its own
    pub new_page: bool,
    /// The operating modes
    pub modes: Vec<Thing>,
}

#[derive(Debug, Serialize)]
pub struct KindView {
    #[serde(rename = "type")]
    pub typ: &'static str,
    pub name: String,
    pub help: String,
    pub group: &'static str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub common: bool,
    /// It goes on a page
    pub page: bool,
    /// It can be in a room and a category
    pub placed: bool,
    pub needs: Vec<&'static Need>,
    /// What it can go into, when it has to
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<Vec<Thing>>,
    /// The name of the kind it goes into
    #[serde(skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Thing {
    pub uuid: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub title: String,
    /// The rooms that have more blocks on it than on another page
    pub rooms: Vec<String>,
}

/// Something that a new one cannot do without.
#[derive(Debug, Serialize)]
pub struct Need {
    #[serde(skip)]
    types: &'static [&'static str],
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    /// `text`, `number`, `seconds`, `mode`, `date` or `yes`
    pub is: &'static str,
    /// What it starts with
    pub value: &'static str,
}

const CALENDAR: &[&str] = &["CalendarEntry"];

const NEEDS: &[Need] = &[
    Need {
        types: CALENDAR,
        key: "switches",
        name: "Switches on",
        help: "",
        is: "mode",
        value: "",
    },
    Need {
        types: CALENDAR,
        key: "from",
        name: "First day",
        help: "",
        is: "date",
        value: "",
    },
    Need {
        types: CALENDAR,
        key: "to",
        name: "Last day",
        help: "",
        is: "date",
        value: "",
    },
    Need {
        types: CALENDAR,
        key: "yearly",
        name: "Every year",
        help: "",
        is: "yes",
        value: "",
    },
    Need {
        types: &["Constant"],
        key: "Value",
        name: "Value",
        help: "",
        is: "number",
        value: "",
    },
    Need {
        types: &["Mailer"],
        key: "Recipient",
        name: "To",
        help: "The address the mail goes to",
        is: "text",
        value: "",
    },
    Need {
        types: &["VirtualHttpIn"],
        key: "Address",
        name: "Web address",
        help: "For example http://192.168.1.20/status",
        is: "text",
        value: "",
    },
    Need {
        types: &["VirtualHttpIn"],
        key: "Poll",
        name: "Ask every",
        help: "",
        is: "seconds",
        value: "60",
    },
    Need {
        types: &["VirtualOut"],
        key: "Address",
        name: "Address",
        help: "For example http://192.168.1.20",
        is: "text",
        value: "",
    },
    Need {
        types: &["ModbusServer"],
        key: "Address",
        name: "Address",
        help: "For example 192.168.1.20:502",
        is: "text",
        value: "",
    },
    Need {
        types: &["VirtualHttpInCmd", "VirtualUdpInCmd"],
        key: "Check",
        name: "What to look for",
        help: "The text in front of the value, then \\v where the value is",
        is: "text",
        value: "\\v",
    },
    Need {
        types: &["VirtualUdpIn"],
        key: "Port",
        name: "Port",
        help: "The number the other device sends to",
        is: "number",
        value: "",
    },
    Need {
        types: &["ModbusASensor", "ModbusSensor", "ModbusAActor"],
        key: "ModbusAddress",
        name: "Register",
        help: "Its number, from the manual of the device",
        is: "number",
        value: "",
    },
];

fn needs(typ: &str) -> impl Iterator<Item = &'static Need> {
    NEEDS.iter().filter(move |n| n.types.contains(&typ))
}

/// Whether it can be in a room and in a category.
pub(super) fn placed(typ: &str) -> bool {
    !matches!(
        typ,
        "Place" | "Category" | "CalendarEntry" | "Constant" | groups::TYPE
    )
}

/// Types that come with a group for the rights on them.
fn grouped(typ: &str) -> bool {
    matches!(typ, "Place" | "Category")
}

/// The pages by title, without those whose title is there twice.
fn pages(doc: &LoxoneDoc) -> Vec<(String, Vec<usize>)> {
    let all: Vec<_> = (doc.objects().into_iter())
        .filter(|o| o.block_type == "Page")
        .filter_map(|o| Some((o.title?, o.path)))
        .collect();
    (all.iter())
        .filter(|(t, _)| all.iter().filter(|(x, _)| x == t).count() == 1)
        .cloned()
        .collect()
}

/// The only page that a source of one file writes to.
fn only_page(ws: &Workspace, parts: &Parts) -> Option<String> {
    if ws.project.module.is_dir() {
        return None;
    }
    page_of(parts, 0)
}

/// The page that a file's blocks go on.
fn page_of(parts: &Parts, file: usize) -> Option<String> {
    parts.items(file)?.iter().find_map(|i| match i {
        Item::Page(p) => Some(p.title.clone()),
        _ => None,
    })
}

/// What can be made, and where it can go.
pub fn view(
    doc: &LoxoneDoc,
    source: Option<(&Workspace, &Compiled)>,
    names: &HashMap<String, String>,
) -> Result<View> {
    let (ws, c) = source.context("There is no project to change")?;
    let logic = Logic::parse(&doc.to_bytes())?;
    let parts = Parts::new(ws, c, &logic)?;
    let objects = doc.objects();
    let name = |uuid: &str, title: &Option<String>| {
        (names.get(uuid).or(title.as_ref()).cloned()).unwrap_or_default()
    };
    let kinds = (kind_words::all().into_iter())
        .map(|s| {
            let typ = s.kind.block_type;
            let on = match s.kind.place {
                Place::In(types) => Some(types),
                _ => None,
            };
            KindView {
                typ,
                name: s.name,
                help: s.help,
                group: s.group,
                common: kind_words::COMMON.contains(&typ),
                page: s.kind.place == Place::Page,
                placed: placed(typ),
                needs: needs(typ).collect(),
                into: on.map(|t| super::setting_words::kind_name(t[0])),
                on: on.map(|types| {
                    (objects.iter())
                        .filter(|o| types.contains(&o.block_type.as_str()))
                        .map(|o| Thing {
                            uuid: o.uuid.clone(),
                            name: name(&o.uuid, &o.title),
                        })
                        .collect()
                }),
            }
        })
        .collect();

    // how many blocks of a room are on a page
    let rooms = titles(doc, "Place");
    let all = pages(doc);
    let mut count: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    for (page, path) in &all {
        for o in &objects {
            if o.path.len() > path.len()
                && o.path.starts_with(path)
                && !guard::reference(&o.block_type)
                && let Some(room) =
                    (doc.element_at(&o.path)).and_then(|el| rooms.get(assigned(el).0?))
            {
                *count.entry(room).or_default().entry(page).or_default() += 1;
            }
        }
    }
    let most: Vec<(&str, &str)> = (count.iter())
        .filter_map(|(room, on)| Some((*room, *on.iter().max_by_key(|(_, n)| **n)?.0)))
        .collect();
    let only = only_page(ws, &parts);
    let mut pages: Vec<Page> = (all.iter())
        .filter(|(t, _)| only.as_ref().is_none_or(|o| o == t))
        .map(|(title, _)| Page {
            title: title.clone(),
            rooms: (most.iter())
                .filter(|(_, p)| p == title)
                .map(|(r, _)| r.to_string())
                .collect(),
        })
        .collect();
    pages.sort_by_key(|p| p.title.to_lowercase());
    let sorted = |typ| {
        let mut all: Vec<String> = titles(doc, typ).into_values().collect();
        all.sort_by_key(|t| t.to_lowercase());
        all.dedup();
        all
    };
    Ok(View {
        kinds,
        rooms: sorted("Place"),
        categories: sorted("Category"),
        pages,
        new_page: ws.project.module.is_dir(),
        modes: (objects.iter())
            .filter(|o| o.block_type == "Mode")
            .map(|o| Thing {
                uuid: o.uuid.clone(),
                name: o.title.clone().unwrap_or_default(),
            })
            .collect(),
    })
}

/// The kinds that can go into a block of this type.
pub fn adds(typ: &str) -> Vec<super::wiring::Add> {
    (kind_words::all().into_iter())
        .filter(|s| matches!(s.kind.place, Place::In(types) if types.contains(&typ)))
        .map(|s| super::wiring::Add {
            typ: s.kind.block_type,
            name: s.name,
        })
        .collect()
}

// ── Making one ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
pub struct New {
    #[serde(rename = "type")]
    pub typ: String,
    pub name: String,
    pub room: Option<String>,
    pub category: Option<String>,
    /// The title of a page
    pub page: Option<String>,
    /// The page is new
    #[serde(default)]
    pub new_page: bool,
    /// What it goes into
    pub on: Option<String>,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

/// A name for the app and the program, on one line.
fn title(typ: &str, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!("It needs a name");
    }
    if name.chars().any(char::is_control) {
        bail!("A name is one line");
    }
    if let Some(kept) = connectors::title_save_rewrite(typ, name) {
        bail!("Loxone Config would make this {kept:?}. Use that, or another name.");
    }
    Ok(name.to_string())
}

/// What the source says for a value that somebody typed.
fn written(need: &Need, text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        bail!("{}: it needs this", need.name);
    }
    if text.chars().any(char::is_control) {
        bail!("{}: takes one line", need.name);
    }
    if need.is == "text" {
        return Ok(Value::Str(text.into()).to_string());
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    let number = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.ends_with(|c: char| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && text.parse::<f64>().is_ok();
    if !number {
        bail!("{}: takes a number", need.name);
    }
    Ok(match need.is {
        "seconds" => format!("{text}s"),
        _ => text.to_string(),
    })
}

/// The mode and the days of an entry in the calendar.
fn days(parts: &Parts, doc: &LoxoneDoc, values: &BTreeMap<String, String>) -> Result<Vec<String>> {
    let value = |key: &str| values.get(key).map_or("", |v| v.trim());
    let mode = (doc.objects().into_iter())
        .find(|o| o.block_type == "Mode" && o.uuid == value("switches"))
        .context("Pick an operating mode")?;
    let own = (parts.name_of(&mode.uuid).into_iter())
        .map(|slug| (slug, mode.uuid.clone()))
        .collect();
    let mode = calendar_mode(&mode.uuid, mode.title.as_deref().unwrap_or(""), &own);
    let day = |key: &str| {
        NaiveDate::parse_from_str(value(key), "%Y-%m-%d")
            .ok()
            .context("Pick the first and the last day")
    };
    let (from, to) = (day("from")?, day("to")?);
    let mut out = vec![format!("switches: {mode}")];
    if value("yearly") != "yes" {
        if to < from {
            bail!("The last day is before the first");
        }
        out.push(format!("from: {from}, to: {to}"));
    } else if from == to {
        out.push(format!("every: {}", from.format("%m-%d")));
    } else {
        out.push(format!(
            "from: {}, to: {}",
            from.format("%m-%d"),
            to.format("%m-%d")
        ));
    }
    Ok(out)
}

/// An empty file for new blocks, named after `words`.
fn new_file(parts: &mut Parts, words: &str, head: &str) -> Result<usize> {
    let stem = parts.free(words);
    let name = (1..)
        .map(|i| match i {
            1 => format!("{stem}.loxl"),
            i => format!("{stem}_{i}.loxl"),
        })
        .find(|n| parts.file(n).is_none())
        .expect("unbounded");
    parts.files.push((name, Module::parse_fragment(head)?));
    Ok(parts.files.len() - 1)
}

/// The file for a block on this page.
fn file_of_page(ws: &Workspace, parts: &mut Parts, new: &New, doc: &LoxoneDoc) -> Result<usize> {
    let page = (new.page.as_deref().map(str::trim))
        .filter(|p| !p.is_empty())
        .context("Pick a page")?;
    let there = pages(doc).iter().any(|(t, _)| t == page);
    let any = || {
        (doc.objects().iter()).any(|o| o.block_type == "Page" && o.title.as_deref() == Some(page))
    };
    if new.new_page && any() {
        bail!("There is a page {page} already");
    }
    if !new.new_page && !there {
        bail!("There is no page {page}");
    }
    if !new.new_page
        && let Some(f) =
            (0..parts.files.len()).find(|f| page_of(parts, *f).as_deref() == Some(page))
    {
        return Ok(f);
    }
    if !ws.project.module.is_dir() {
        bail!("The source is one file, which writes to one page. Pick that page.");
    }
    let quoted = |s: &str| Value::Str(s.into()).to_string();
    let head = match (new.new_page, &new.room) {
        (true, Some(room)) => format!("page {} (room: {})\n", quoted(page), quoted(room)),
        (true, None) => bail!("A new page needs a room"),
        _ => format!("page {}\n", quoted(page)),
    };
    new_file(parts, page, &head)
}

/// The file for something that is on no page: where its like or its parent is.
fn file_of_thing(ws: &Workspace, parts: &mut Parts, typ: &str, on: Option<&str>) -> Result<usize> {
    let has = |f: &usize| {
        let items = parts.items(*f).unwrap_or_default();
        items
            .iter()
            .any(|i| matches!(i, Item::Block(b) if b.block_type == typ))
    };
    if let Some(f) = (0..parts.files.len()).find(has) {
        return Ok(f);
    }
    if let Some(Decl::Own { file, .. } | Decl::Template { file, .. }) =
        on.and_then(|u| parts.find(u))
    {
        return Ok(file);
    }
    if !ws.project.module.is_dir() {
        return Ok(0);
    }
    let name = kind_words::all()
        .into_iter()
        .find(|s| s.kind.block_type == typ)
        .map_or_else(|| typ.to_string(), |s| s.name);
    new_file(parts, &name, "")
}

/// Make a block, in the source. Returns its UUID.
pub fn create(ws: &mut Workspace, c: &Compiled, new: &New) -> Result<String> {
    create_with(ws, c, new, Vec::new())
}

/// The same, with more that its declaration says: `Key: value`.
pub(super) fn create_with(
    ws: &mut Workspace,
    c: &Compiled,
    new: &New,
    settings: Vec<String>,
) -> Result<String> {
    let kind = kinds::kind(&new.typ).context("loxli cannot make this")?;
    let typ = kind.block_type;
    let name = title(typ, &new.name)?;
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let mut parts = Parts::new(ws, c, &logic)?;
    if parts.files.is_empty() {
        bail!("The project has no source");
    }
    if (grouped(typ) || typ == groups::TYPE) && titles(&c.doc, typ).values().any(|t| *t == name) {
        bail!("There is one with this name already");
    }
    let on = new
        .on
        .as_deref()
        .filter(|_| matches!(kind.place, Place::In(_)));
    if let Place::In(types) = kind.place {
        let on = on.context("Pick what it belongs to")?;
        if !types.contains(&parts.type_of(on)) {
            bail!("It cannot go in there");
        }
    }
    let pages_before = pages(&c.doc).len();
    let file = match kind.place {
        Place::Page => file_of_page(ws, &mut parts, new, &c.doc)?,
        _ => file_of_thing(ws, &mut parts, typ, on)?,
    };

    let mut args = vec![Value::Str(name.clone()).to_string()];
    if let Some(on) = on {
        args.push(format!("device: {}", parts.name(on, file)?));
    }
    if typ == "CalendarEntry" {
        args.extend(days(&parts, &c.doc, &new.values)?);
    }
    for need in needs(typ).filter(|_| typ != "CalendarEntry") {
        let text = new.values.get(need.key).map_or("", String::as_str);
        args.push(format!("{}: {}", need.key, written(need, text)?));
    }
    args.extend(settings);
    let slug = parts.free(&name);
    let block = Module::parse_fragment(&format!("{slug} = {typ}({})\n", args.join(", ")))?;
    let mut items: Vec<Item> = block.items;
    for (attr, of, to) in [
        (Attr::Room, "Place", &new.room),
        (Attr::Category, "Category", &new.category),
    ] {
        let Some(to) = to.as_deref().filter(|_| placed(typ)) else {
            continue;
        };
        let uuid = (titles(&c.doc, of).into_iter())
            .find(|(_, t)| t == to)
            .map(|(u, _)| u)
            .with_context(|| format!("There is no {to}"))?;
        items.push(Item::Attr(AttrDecl {
            slug: slug.clone(),
            attr,
            value: match parts.name_of(&uuid) {
                Some(slug) => Value::Ref(slug),
                None => Value::Str(to.into()),
            },
            comment: None,
            bulk: None,
        }));
    }
    parts.append(file, items);
    parts.store(ws);

    let after = ws.compile_after(c).context("This does not work")?;
    let uuid = (after.lock.objects.get(&slug))
        .map(|o| o.uuid.clone())
        .context("loxli cannot make this here")?;
    // some come with parts of their own
    let mut meant = Meant {
        free: (inside(&after.doc, &uuid).into_iter())
            .chain([uuid.clone()])
            .collect(),
        ..Meant::default()
    };
    // a room comes with a group for its rights
    if grouped(typ) {
        meant.objects = &["RightGroup"];
    }
    if pages(&after.doc).len() > pages_before && new.new_page {
        meant.objects = &["Page"];
    }
    guard::only(&c.doc, &after.doc, &meant)?;
    if element(&after.doc, &uuid).is_none() {
        bail!("loxli cannot make this here");
    }
    Ok(uuid)
}

// ── Deleting one ──────────────────────────────────────────────────────────────

/// Whether a block can be deleted here.
#[derive(Debug, Serialize)]
pub struct Deletable {
    pub can: bool,
    /// Why not
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What goes along
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Thing>,
}

impl Deletable {
    pub fn no(why: impl Into<String>) -> Deletable {
        Deletable {
            can: false,
            why: Some(why.into()),
            also: Vec::new(),
        }
    }
}

/// What the source declares of what is to be deleted.
#[derive(Debug, Default)]
struct Doomed {
    uuids: BTreeSet<String>,
    /// The declarations: file and item, and what `removed` has to name
    items: BTreeMap<(usize, usize), Vec<(String, String)>>,
    /// The names in the source
    names: BTreeSet<String>,
}

impl Doomed {
    /// Whether the source means one of them by `name`.
    fn has(&self, name: &str) -> bool {
        self.names.contains(name)
            || (name.split_once('.')).is_some_and(|(first, _)| self.names.contains(first))
    }
}

/// A part of the block it is in, which nobody declares: the meter that an
/// energy monitor has for the rest, or a type that only comes with others.
fn is_part(doc: &LoxoneDoc, uuid: &str) -> bool {
    element(doc, uuid)
        .is_some_and(|(typ, el)| el.attr("NOEFM") == Some("true") || kinds::kind(&typ).is_none())
}

/// Everything that goes when this object goes.
fn doomed(parts: &Parts, doc: &LoxoneDoc, uuid: &str) -> Result<Doomed> {
    const CONFIG: &str = "Loxone Config made this. Delete it there.";
    let mut out = Doomed::default();
    let mut next = vec![uuid.to_string()];
    while let Some(u) = next.pop() {
        if !out.uuids.insert(u.clone()) {
            continue;
        }
        let typ = parts.type_of(&u).to_string();
        if connectors::adopt_only(&typ) {
            bail!("Loxone Config paired this device. Delete it there.");
        }
        match parts.find(&u) {
            None if parts.is_managed(&u) => {
                bail!("The source calculates this. Change it there.")
            }
            None if u != uuid && is_part(doc, &u) => continue,
            None => bail!(CONFIG),
            Some(Decl::Own { file, item }) => {
                let Item::Block(b) = &parts.files[file].1.items[item] else {
                    bail!(CONFIG);
                };
                out.names.insert(b.slug.clone());
                out.items
                    .insert((file, item), vec![(b.slug.clone(), u.clone())]);
            }
            Some(Decl::Template {
                file,
                item,
                template,
                ..
            }) => {
                let (Item::Block(b) | Item::Instance(b)) = &parts.files[file].1.items[item] else {
                    bail!(CONFIG);
                };
                let blocks: Vec<(String, String)> = (parts.template(&template).into_iter())
                    .flat_map(|t| &t.body)
                    .filter_map(|i| match i {
                        Item::Block(x) | Item::Instance(x) => {
                            Some(format!("{}.{}", b.slug, x.slug))
                        }
                        _ => None,
                    })
                    .map(|s| {
                        let uuid = parts.uuid(&s).map(String::from);
                        Ok((
                            s,
                            uuid.context(
                                "Its template uses another one. Change it in the source.",
                            )?,
                        ))
                    })
                    .collect::<Result<_>>()?;
                next.extend(blocks.iter().map(|(_, u)| u.clone()));
                out.names.insert(b.slug.clone());
                out.items.insert((file, item), blocks);
            }
        }
        next.extend(inside(doc, &u));
    }
    Ok(out)
}

/// The object that a statement is about, unless it declares it.
fn subject(i: &Item) -> Option<&str> {
    Some(match i {
        Item::Wire(w) => &w.to.slug,
        Item::ExprWire(w) => &w.to.slug,
        Item::Set(s) => &s.target.slug,
        Item::Attr(a) => &a.slug,
        Item::TilesClaim(x) => &x.slug,
        Item::ScheduleClaim(x) => &x.slug,
        Item::MoodsClaim(x) => &x.slug,
        Item::MembersClaim(x) => &x.slug,
        Item::TreeClaim(x) => &x.slug,
        Item::AccessClaim(x) => &x.slug,
        Item::Moved(m) => &m.to,
        _ => return None,
    })
}

/// The named list that a statement gives to its object.
fn list_of(i: &Item) -> Option<&str> {
    Some(match i {
        Item::TilesClaim(x) => &x.tiles,
        Item::ScheduleClaim(x) => &x.schedule,
        Item::MoodsClaim(x) => &x.moods,
        Item::AccessClaim(x) => &x.set,
        _ => return None,
    })
}

/// The name of a list, where it is written.
fn list(i: &Item) -> Option<&str> {
    Some(match i {
        Item::Tiles(x) => &x.name,
        Item::Schedule(x) => &x.name,
        Item::Moods(x) => &x.name,
        Item::Access(x) => &x.name,
        _ => return None,
    })
}

/// What still needs a block, in words.
fn user(parts: &Parts, logic: &Logic, i: &Item) -> String {
    let titled = |slug: &str| {
        let block = parts.uuid(slug).and_then(|u| logic.blocks.get(u));
        block.map_or_else(|| slug.to_string(), |b| b.title.clone())
    };
    match i {
        Item::Rule(r) => format!(
            "The automation \"{}\" uses it. Change that first.",
            r.title.as_deref().unwrap_or(&r.slug)
        ),
        Item::Schedule(s) => format!("The schedule {} follows it. Change that first.", s.name),
        Item::TreeClaim(t) => {
            format!("\"{}\" shows it. Take it out there first.", titled(&t.slug))
        }
        Item::Tiles(_) => "A tile of a wall panel uses it. Change that first.".into(),
        Item::Test(t) => format!("The test \"{}\" uses it. Change it in the source.", t.name),
        Item::Block(BlockDecl { slug, .. }) | Item::Extern(ExternDecl { slug, .. }) => format!(
            "The source calculates something for \"{}\" with it. Change it there.",
            titled(slug)
        ),
        Item::ExprWire(w) => format!(
            "The source calculates something for \"{}\" with it. Change it there.",
            titled(&w.to.slug)
        ),
        Item::Template(t) => format!("The template {} uses it. Change it in the source.", t.name),
        _ => "The source still uses it. Change it there.".into(),
    }
}

/// Take a block out of the source, with everything that is about it. Returns
/// the objects that go.
fn take_out(
    parts: &mut Parts,
    c: &Compiled,
    logic: &Logic,
    uuid: &str,
) -> Result<BTreeSet<String>> {
    let typ = parts.type_of(uuid).to_string();
    if matches!(typ.as_str(), "Place" | "Category") {
        let is = |el: &Element| {
            let (room, category) = assigned(el);
            let (own, of) = if typ == "Place" {
                (room, "room")
            } else {
                (category, "category")
            };
            (own == Some(uuid)).then_some(of)
        };
        let used: Vec<&str> = (c.doc.objects().iter())
            .filter(|o| !guard::reference(&o.block_type))
            .filter_map(|o| is(c.doc.element_at(&o.path)?))
            .collect();
        if let Some(of) = used.first() {
            let (n, are) = match used.len() {
                1 => ("One thing".to_string(), "is"),
                n => (format!("{n} things"), "are"),
            };
            bail!("{n} {are} in this {of}. Give them another one first.");
        }
    }
    let mut doomed = doomed(parts, &c.doc, uuid)?;
    if typ == groups::TYPE {
        let full = |attr| {
            let (_, el) = element(&c.doc, uuid)?;
            el.attr(attr).filter(|list| !list.trim().is_empty())
        };
        if full("User").or_else(|| full("UserGroups")).is_some() {
            bail!("Somebody is still in it. Take the members out first.");
        }
        parts.rename_in_sets(PrincipalKind::Group, &logic.blocks[uuid].title, None);
    }

    // what is connected loses it
    let gone = |s: &super::parts::Site| {
        doomed.uuids.contains(&s.from) || s.to.iter().all(|(u, _)| doomed.uuids.contains(u))
    };
    let sites: Vec<_> = (parts.sites().into_iter())
        .filter(|s| gone(s) && !doomed.items.contains_key(&s.at()))
        .collect();
    let mut drop: BTreeSet<(usize, usize)> = (sites.iter().filter(|s| s.is_statement()))
        .map(|s| s.at())
        .collect();
    parts.disconnect(sites.into_iter().filter(|s| !s.is_statement()).collect());

    let mut lists = BTreeSet::new();
    for f in 0..parts.files.len() {
        for i in 0..parts.files[f].1.items.len() {
            let item = &parts.files[f].1.items[i];
            if subject(item).is_some_and(|s| doomed.has(s)) {
                lists.extend(list_of(item).map(String::from));
                drop.insert((f, i));
            }
            match item {
                // another name for one of its outputs goes too
                Item::Let(l) if matches!(&l.value, Value::Port(p) if doomed.has(&p.slug)) => {
                    let name = l.name.clone();
                    doomed.names.insert(name);
                    drop.insert((f, i));
                }
                Item::MembersClaim(m) if m.members.iter().any(|s| doomed.has(s)) => {
                    if m.members.iter().all(|s| doomed.has(s)) {
                        drop.insert((f, i));
                    } else if let Item::MembersClaim(m) = &mut parts.touch(f).items[i] {
                        m.members.retain(|s| !doomed.has(s));
                    }
                }
                _ => {}
            }
        }
    }
    // a list that nothing else has
    fn has(i: &Item, name: &str) -> bool {
        match i {
            Item::Block(b) | Item::Instance(b) => b.bindings().any(|x| x.kind.to_string() == name),
            Item::Template(t) => t.body.iter().any(|i| has(i, name)),
            i => list_of(i) == Some(name),
        }
    }
    let left = |parts: &Parts, name: &str| {
        (parts.files.iter().enumerate()).any(|(f, (_, m))| {
            (m.items.iter().enumerate())
                .filter(|(i, _)| !drop.contains(&(f, *i)) && !doomed.items.contains_key(&(f, *i)))
                .any(|(_, i)| has(i, name))
        })
    };
    let unused: Vec<String> = lists.into_iter().filter(|n| !left(parts, n)).collect();
    for (f, (_, m)) in parts.files.iter().enumerate() {
        for (i, item) in m.items.iter().enumerate() {
            if list(item).is_some_and(|n| unused.iter().any(|u| u == n)) {
                drop.insert((f, i));
            }
        }
    }
    for (f, (_, m)) in parts.files.iter().enumerate() {
        for (i, item) in m.items.iter().enumerate() {
            if !drop.contains(&(f, i))
                && !doomed.items.contains_key(&(f, i))
                && item.uses().iter().any(|n| doomed.has(n))
            {
                bail!(user(parts, logic, item));
            }
        }
    }

    // only what the Miniserver has must be taken away there
    let there: BTreeSet<String> = c.base.objects().into_iter().map(|o| o.uuid).collect();
    for f in 0..parts.files.len() {
        for i in (0..parts.files[f].1.items.len()).rev() {
            let removed: Vec<Item> = match doomed.items.get(&(f, i)) {
                Some(slugs) => (slugs.iter())
                    .filter(|(_, u)| there.contains(u))
                    .map(|(slug, _)| {
                        Item::Removed(RemovedDecl {
                            slug: slug.clone(),
                            comment: None,
                        })
                    })
                    .collect(),
                None if drop.contains(&(f, i)) => Vec::new(),
                None => continue,
            };
            let items = &mut parts.touch(f).items;
            // a comment right above is about it
            let above = (items[..i].iter().rev())
                .take_while(|x| matches!(x, Item::Comment(_)))
                .count();
            items.splice(i - above..=i, removed);
            while matches!(items.last(), Some(Item::Gap)) {
                items.pop();
            }
        }
    }
    Ok(doomed.uuids)
}

/// Whether [`delete`] can delete a block, and what goes along.
pub fn deletable(
    ws: &Workspace,
    c: &Compiled,
    logic: &Logic,
    uuid: &str,
    names: &HashMap<String, String>,
) -> Deletable {
    let gone = Parts::new(ws, c, logic).and_then(|mut p| take_out(&mut p, c, logic, uuid));
    match gone {
        Ok(uuids) => Deletable {
            can: true,
            why: None,
            also: (uuids.into_iter())
                .filter(|u| u != uuid)
                .filter_map(|u| {
                    let title = logic.blocks.get(&u)?.title.clone();
                    let name = names.get(&u).cloned().unwrap_or(title);
                    Some(Thing { uuid: u, name })
                })
                .collect(),
        },
        Err(e) => Deletable::no(e.to_string()),
    }
}

/// Delete a block, in the source.
pub fn delete(ws: &mut Workspace, c: &Compiled, uuid: &str) -> Result<()> {
    let logic = Logic::parse(&c.doc.to_bytes())?;
    if !logic.blocks.contains_key(uuid) {
        bail!("The Miniserver does not have this");
    }
    let mut parts = Parts::new(ws, c, &logic)?;
    let gone = take_out(&mut parts, c, &logic, uuid)?;
    parts.store(ws);
    ws.drop_empty();
    let after = ws.compile_after(c).context("This does not work")?;
    if let Some(name) = still_used(&after.doc, &gone) {
        bail!("\"{name}\" still uses it. Change that first.");
    }
    guard::only(
        &c.doc,
        &after.doc,
        &Meant {
            objects: match has_group(&c.doc, uuid) {
                true => &["RightGroup"],
                false => &[],
            },
            free: gone,
            ..Meant::default()
        },
    )
}

/// A room or category has a group for its rights.
fn has_group(doc: &LoxoneDoc, uuid: &str) -> bool {
    element(doc, uuid).is_some_and(|(typ, _)| grouped(&typ))
}

/// Something in the program that still names one of these objects.
fn still_used(doc: &LoxoneDoc, gone: &BTreeSet<String>) -> Option<String> {
    fn names(el: &Element, gone: &BTreeSet<String>) -> bool {
        (el.attrs.iter()).any(|a| gone.iter().any(|u| a.value.contains(u.as_str())))
            || (el.child_elements())
                .filter(|c| c.name != "C")
                .any(|c| names(c, gone))
    }
    let text = doc.to_bytes();
    let text = String::from_utf8_lossy(&text);
    if !gone.iter().any(|u| text.contains(u.as_str())) {
        return None;
    }
    (doc.objects().into_iter())
        .filter(|o| !guard::reference(&o.block_type))
        .find(|o| doc.element_at(&o.path).is_some_and(|el| names(el, gone)))
        .map(|o| o.title.unwrap_or(o.block_type))
}
