//! The tiles of a Touch Pure Flex: where they are on its face, what the panel
//! does by itself when one is touched, and giving a tile something else to do.
//!
//! The program file holds the layout and a picture of the face; the format is
//! in the Lox Logic docs (loxone-format.md, *Touch Pure Flex tiles*).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Context, Result, bail};
use loxone_config::LoxoneDoc;
use loxone_config::logic::{
    ArgItem, Item, Module, TileDecl, TilesClaim, TilesDecl, TilesItem, Value,
};
use loxone_config::xml::Element;
use serde::{Deserialize, Serialize};

use super::changes::{Group, Said};
use super::guard::{self, Meant};
use super::parts::{Decl, Parts};
use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;

/// The face is 90 wide and high, in the unit of the tiles (loxone-format.md,
/// *Touch Pure Flex tiles*).
const FACE: f32 = 90.0;

/// Tap, and the arrows up and down: `f1`, `f2` and `f3` of a tile.
const SLOTS: [(&str, &str, &str); 3] = [
    ("click", "f1", "Tap"),
    ("up", "f2", "Arrow up"),
    ("down", "f3", "Arrow down"),
];

/// The commands of the format docs, with their status text: a blind
/// toggles, opens and closes, a light goes to its next mood.
const KNOWN: &[(&str, Option<&str>)] = &[
    ("SET(As;Tg;pulse)", Some("=ECHO(As)")),
    ("SET(As;Co;pulse)", Some("=ECHO(As)")),
    ("SET(As;Cc;pulse)", Some("=ECHO(As)")),
    ("SET(Lico;M+;pulse)&WAIT(500)&MENU(Lico;Mood)", None),
];

/// The face of a Touch Pure Flex.
#[derive(Debug, Serialize)]
pub struct Flex {
    /// The device, which the picture and the tiles are asked by
    pub uuid: String,
    /// Width and height of the face, in the unit of the tiles
    pub size: f32,
    /// The program has a picture of the face
    pub picture: bool,
    pub tiles: Vec<Tile>,
    /// What its tiles can control
    pub linked: Vec<Linked>,
    /// Other panels that have the same tiles in the source, and change with it
    pub shared: Vec<String>,
    /// Why the tiles cannot change here
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Tile {
    pub index: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Tap, arrow up, arrow down
    pub functions: Vec<Function>,
}

/// What the panel does itself.
#[derive(Debug, Serialize)]
pub struct Function {
    pub slot: &'static str,
    pub title: &'static str,
    pub command: Option<String>,
    pub does: &'static str,
    /// The blocks it is for; none: all of its kind that the panel reaches
    pub to: Vec<String>,
    /// The names of those it reaches
    pub names: Vec<String>,
}

/// A block a tile can control.
#[derive(Debug, Serialize)]
pub struct Linked {
    pub uuid: String,
    pub name: String,
    pub room: Option<String>,
    #[serde(rename = "type")]
    pub typ: String,
}

/// Something a tile can be told to do.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Command {
    pub command: String,
    pub does: &'static str,
    /// The types of blocks it is for; none: loxli does not know
    pub types: Vec<&'static str>,
    #[serde(skip)]
    text: Option<String>,
}

/// A function of a tile, as it shall be.
#[derive(Debug, Clone, Deserialize)]
pub struct TileEdit {
    pub slot: String,
    pub command: Option<String>,
    #[serde(default)]
    pub to: Vec<String>,
}

/// A command in words, as far as loxli knows it.
pub fn said(api: &str) -> &'static str {
    match api
        .split(';')
        .nth(1)
        .unwrap_or_default()
        .trim_end_matches(')')
    {
        "Co" => "open",
        "Cc" => "close",
        "Tg" => "toggle",
        "M+" => "next mood",
        "M-" => "previous mood",
        "So" => "shade",
        "Off" => "off",
        x if x.starts_with("Lc") => "a lamp on and off",
        x if x.starts_with("T5") => "a mood",
        _ => "a function of the panel",
    }
}

/// A function as the program file has it.
#[derive(Debug, Clone, Default, PartialEq)]
struct Now {
    api: Option<String>,
    text: Option<String>,
    to: Vec<String>,
}

fn now(btn: &Element) -> [Now; 3] {
    SLOTS.map(|(_, element, _)| {
        let Some(f) = btn.child_elements().find(|e| e.name == element) else {
            return Now::default();
        };
        let text = |name: &str| f.attr_decoded(name).map(|v| v.into_owned());
        Now {
            api: text("api"),
            text: text("cT"),
            to: (text("ctrls").unwrap_or_default().split(','))
                .filter(|u| !u.is_empty())
                .map(String::from)
                .collect(),
        }
    })
}

fn buttons(device: &Element) -> impl Iterator<Item = (u32, &Element)> {
    device
        .child_elements()
        .filter(|e| e.name == "btns")
        .flat_map(|e| e.child_elements())
        .filter(|b| b.name == "btn")
        .filter_map(|b| Some((b.attr("i")?.parse().ok()?, b)))
}

/// A device with tiles.
pub fn is_flex(device: &Element) -> bool {
    device.child_elements().any(|e| e.name == "btns")
}

/// The picture of the face that the program file holds, a PNG.
pub fn picture(doc: &LoxoneDoc, panel: &str) -> Option<Vec<u8>> {
    let o = doc.objects().into_iter().find(|o| o.uuid == panel)?;
    picture_of(doc.element_at(&o.path)?)
}

fn picture_of(device: &Element) -> Option<Vec<u8>> {
    let hex = device.attr("img")?;
    let bytes: Option<Vec<u8>> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
        .collect();
    bytes.filter(|b| b.starts_with(b"\x89PNG\r\n\x1a\n"))
}

/// What a tile does itself, by the blocks it is for: the words of
/// `Other` in the list of keys. `linked` are the blocks the panel reaches,
/// which a command without a block is for.
pub fn doing(
    device: &Element,
    index: u32,
    logic: &Logic,
    linked: &[String],
) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let Some((_, btn)) = buttons(device).find(|(i, _)| *i == index) else {
        return out;
    };
    let typ = |u: &String| logic.blocks.get(u).map(|b| b.typ.as_str());
    for f in now(btn) {
        let Some(api) = f.api else { continue };
        let does = said(&api);
        let types = loxone_config::logic::addressed_types(&api).unwrap_or_default();
        let targets: Vec<String> = match f.to.is_empty() {
            true => (linked.iter())
                .filter(|u| typ(u).is_some_and(|t| types.contains(&t)))
                .cloned()
                .collect(),
            false => f.to.into_iter().filter(|u| typ(u).is_some()).collect(),
        };
        match out.iter_mut().find(|(_, t)| *t == targets) {
            Some((d, _)) if d.split(", ").any(|x| x == does) => {}
            Some((d, _)) => *d = format!("{d}, {does}"),
            None => out.push((does.to_string(), targets)),
        }
    }
    out
}

/// Everything the tiles of this program can be told: what public configs
/// show, and what its own tiles do already.
pub fn commands(doc: &LoxoneDoc) -> Vec<Command> {
    let mut all: Vec<(String, Option<String>)> = (KNOWN.iter())
        .map(|(api, text)| (api.to_string(), text.map(String::from)))
        .collect();
    for o in doc.objects() {
        let Some(device) = doc.element_at(&o.path).filter(|d| is_flex(d)) else {
            continue;
        };
        for (_, btn) in buttons(device) {
            for f in now(btn) {
                if let Some(api) = f.api
                    && !all.iter().any(|(a, _)| *a == api)
                {
                    all.push((api, f.text));
                }
            }
        }
    }
    (all.into_iter())
        .map(|(command, text)| Command {
            does: said(&command),
            types: loxone_config::logic::addressed_types(&command).unwrap_or_default(),
            command,
            text,
        })
        .collect()
}

/// The blocks a command reaches when it names none.
fn reached<'a>(api: &str, linked: &'a [Linked]) -> Vec<&'a Linked> {
    let types = loxone_config::logic::addressed_types(api).unwrap_or_default();
    (linked.iter())
        .filter(|l| types.contains(&l.typ.as_str()))
        .collect()
}

/// The face of a panel with tiles. `linked` are the blocks it reaches,
/// `name` what the app calls a block.
pub fn face(
    device: &Element,
    logic: &Logic,
    linked: &[String],
    name: &dyn Fn(&str) -> String,
) -> Flex {
    let linked: Vec<Linked> = (linked.iter())
        .filter_map(|u| logic.blocks.get(u))
        .map(|b| Linked {
            uuid: b.uuid.clone(),
            name: name(&b.uuid),
            room: b.room.clone(),
            typ: b.typ.clone(),
        })
        .collect();
    let number = |b: &Element, key: &str| b.attr(key).and_then(|v| v.parse::<f32>().ok());
    let mut tiles = Vec::new();
    for (index, b) in buttons(device) {
        let (Some(x), Some(y), Some(w), Some(h)) = (
            number(b, "x"),
            number(b, "y"),
            number(b, "w"),
            number(b, "h"),
        ) else {
            continue;
        };
        let functions = (now(b).into_iter().zip(SLOTS))
            .map(|(f, (slot, _, title))| {
                let names = match &f.api {
                    None => Vec::new(),
                    Some(api) if f.to.is_empty() => reached(api, &linked)
                        .iter()
                        .map(|l| l.name.clone())
                        .collect(),
                    // a public config can name blocks it no longer has
                    Some(_) => (f.to.iter())
                        .filter(|u| logic.blocks.contains_key(*u))
                        .map(|u| name(u))
                        .collect(),
                };
                Function {
                    slot,
                    title,
                    does: f.api.as_deref().map_or("", said),
                    command: f.api,
                    to: f.to,
                    names,
                }
            })
            .collect();
        tiles.push(Tile {
            index,
            x,
            y,
            w,
            h,
            functions,
        });
    }
    let reach = tiles.iter().map(|t| (t.x + t.w).max(t.y + t.h));
    Flex {
        uuid: device.attr("U").unwrap_or_default().to_string(),
        size: reach.fold(FACE, f32::max),
        picture: picture_of(device).is_some(),
        tiles,
        linked,
        shared: Vec::new(),
        fixed: None,
    }
}

// ── The source ────────────────────────────────────────────────────────────────

/// Where the source says the tiles of a panel: the set, and the panels that have it.
struct Claim {
    /// File and item of the set
    set: (usize, usize),
    /// The devices that claim it
    devices: Vec<String>,
}

fn claim(parts: &Parts, panel: &str) -> Option<Claim> {
    let claims = || {
        (parts.files.iter())
            .flat_map(|(_, m)| &m.items)
            .filter_map(|i| match i {
                Item::TilesClaim(c) => Some(c),
                _ => None,
            })
    };
    let mine = claims().find(|c| parts.uuid(&c.slug) == Some(panel))?;
    let set = parts.files.iter().enumerate().find_map(|(f, (_, m))| {
        let at =
            (m.items.iter()).position(|i| matches!(i, Item::Tiles(t) if t.name == mine.tiles))?;
        Some((f, at))
    })?;
    Some(Claim {
        set,
        devices: claims()
            .filter(|c| c.tiles == mine.tiles)
            .filter_map(|c| parts.uuid(&c.slug).map(String::from))
            .collect(),
    })
}

/// The panels that share their tiles with others in the source: the others, by panel.
pub fn shared(ws: &Workspace, c: &Compiled, logic: &Logic) -> Result<HashMap<String, Vec<String>>> {
    let parts = Parts::new(ws, c, logic)?;
    let mut sets: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (_, m) in &parts.files {
        for claim in m.tiles_claims() {
            if let Some(uuid) = parts.uuid(&claim.slug) {
                sets.entry(claim.tiles.clone())
                    .or_default()
                    .push(uuid.to_string());
            }
        }
    }
    let mut out = HashMap::new();
    for devices in sets.into_values() {
        for d in &devices {
            let others = devices.iter().filter(|o| *o != d).cloned().collect();
            out.insert(d.clone(), others);
        }
    }
    Ok(out)
}

/// A name no set has yet.
fn free_set(parts: &Parts, words: &str) -> String {
    let base = parts.free(words);
    let taken = |s: &str| {
        (parts.files.iter())
            .flat_map(|(_, m)| &m.items)
            .any(|i| match i {
                Item::Tiles(t) => t.name == s,
                Item::Moods(x) => x.name == s,
                Item::Schedule(x) => x.name == s,
                Item::Access(x) => x.name == s,
                _ => false,
            })
    };
    (1..)
        .map(|i| match i {
            1 => base.clone(),
            i => format!("{base}_{i}"),
        })
        .find(|s| !taken(s))
        .expect("unbounded")
}

/// `tile <i>(…)` for these functions, with the names of the blocks.
fn statement(index: u32, functions: &[(Now, Vec<String>); 3]) -> Result<TileDecl> {
    let quote = |s: &str| Value::Str(s.to_string()).to_string();
    let with: Vec<usize> = (0..3).filter(|&i| functions[i].0.api.is_some()).collect();
    let same = |f: &dyn Fn(usize) -> String| with.windows(2).all(|w| f(w[0]) == f(w[1]));
    let mut args = Vec::new();
    for &i in &with {
        let api = functions[i].0.api.as_deref().unwrap_or_default();
        args.push(format!("{}: {}", SLOTS[i].0, quote(api)));
    }
    // one text and one list of blocks for all, where they agree
    let texts = |i: usize| functions[i].0.text.clone().unwrap_or_default();
    let all = same(&texts);
    for &i in with.iter().take(if all { 1 } else { 3 }) {
        if !texts(i).is_empty() {
            let key = if all {
                String::new()
            } else {
                format!("{}_", SLOTS[i].0)
            };
            args.push(format!("{key}text: {}", quote(&texts(i))));
        }
    }
    let to = |i: usize| functions[i].1.join(",");
    let all = same(&to);
    for &i in with.iter().take(if all { 1 } else { 3 }) {
        let key = if all {
            String::new()
        } else {
            format!("{}_", SLOTS[i].0)
        };
        args.extend(functions[i].1.iter().map(|slug| format!("{key}to: {slug}")));
    }
    let text = format!("tiles x\n\ttile {index}({})\nend\n", args.join(", "));
    let tile = (Module::parse_fragment(&text)?.items.into_iter()).find_map(|i| match i {
        Item::Tiles(t) => t.tiles().next().cloned(),
        _ => None,
    });
    tile.context("loxli cannot write this tile")
}

/// Give a tile exactly these functions, in the source.
pub fn edit(
    ws: &mut Workspace,
    c: &Compiled,
    panel: &str,
    index: u32,
    edits: &[TileEdit],
) -> Result<()> {
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let o = c.doc.objects().into_iter().find(|o| o.uuid == panel);
    let Some(device) = o.as_ref().and_then(|o| c.doc.element_at(&o.path)) else {
        bail!("The program has no such panel");
    };
    let o = o.as_ref().expect("found with its element");
    let Some((_, btn)) = buttons(device).find(|(i, _)| *i == index) else {
        bail!("This panel has no such tile");
    };
    if o.block_type != "TreeDevice" {
        bail!("The tiles of an Air panel change in Loxone Config.");
    }
    let reach = loxone_config::logic::api_linked(&c.doc);
    let linked = reach.get(panel).cloned().unwrap_or_default();
    let offered = commands(&c.doc);
    let before = now(btn);
    let mut after = before.clone();
    for e in edits {
        let Some(i) = SLOTS.iter().position(|(slot, ..)| *slot == e.slot) else {
            bail!("A tile has no function {}", e.slot);
        };
        let Some(command) = &e.command else {
            after[i] = Now::default();
            continue;
        };
        let kept = before[i].api.as_ref() == Some(command);
        // as it is, whatever it is for
        if kept && before[i].to == e.to {
            continue;
        }
        let known = offered.iter().find(|x| x.command == *command);
        let text = match known {
            _ if kept => before[i].text.clone(),
            Some(x) => x.text.clone(),
            None => bail!("loxli does not know the command {command}"),
        };
        let fits = |uuid: &String| {
            let typ = logic.blocks.get(uuid).map_or("", |b| b.typ.as_str());
            known.is_none_or(|x| x.types.is_empty() || x.types.contains(&typ))
        };
        if let Some(u) = (e.to.iter()).find(|u| !linked.contains(u) || !fits(u)) {
            bail!("This tile cannot do that to {}", logic.label(u));
        }
        after[i] = Now {
            api: Some(command.clone()),
            text,
            to: e.to.clone(),
        };
    }
    if after == before {
        return Ok(());
    }

    let mut parts = Parts::new(ws, c, &logic)?;
    let found = claim(&parts, panel);
    // panels with the same tiles get the same blocks
    for other in found.iter().flat_map(|f| &f.devices) {
        let theirs = reach.get(other).map_or(&[][..], Vec::as_slice);
        if let Some(u) = (after.iter().flat_map(|f| &f.to)).find(|u| !theirs.contains(u)) {
            bail!(
                "{} has the same tiles in the source, and does not reach {}. Give it tiles of its own in the source.",
                logic.label(other),
                logic.label(u)
            );
        }
    }
    let mut named: Vec<(Now, Vec<String>)> = Vec::new();
    // a new name goes where the tiles are, or will be
    let file = match (&found, parts.find(panel)) {
        (Some(c), _) => c.set.0,
        (None, Some(Decl::Own { file, .. } | Decl::Template { file, .. })) => file,
        (None, None) => (after.iter().flat_map(|f| &f.to))
            .find_map(|u| match parts.find(u)? {
                Decl::Own { file, .. } | Decl::Template { file, .. } => Some(file),
            })
            .unwrap_or(0),
    };
    if parts.files.is_empty() {
        bail!("The project has no source file");
    }
    for f in after {
        let mut slugs = Vec::new();
        for u in &f.to {
            if !logic.blocks.contains_key(u) {
                bail!(
                    "This tile is for something the program no longer has. Change it in the source."
                );
            }
            slugs.push(parts.name(u, file)?);
        }
        named.push((f, slugs));
    }
    let named: [(Now, Vec<String>); 3] = named.try_into().expect("three functions");
    let mut tile = statement(index, &named)?;

    let mut meant = Meant::default();
    let key = format!("tile {index} ");
    match found {
        Some(Claim { set, devices }) => {
            let Item::Tiles(t) = &mut parts.touch(set.0).items[set.1] else {
                unreachable!("found as a set of tiles")
            };
            let old = t.body.iter_mut().find_map(|i| match i {
                TilesItem::Tile(x) if x.index == index => Some(x),
                _ => None,
            });
            match old {
                Some(old) => {
                    // what somebody wrote next to it stays
                    tile.comment = old.comment.take();
                    tile.close_comment = old.close_comment.take();
                    let notes = old.args.drain(..);
                    let notes = notes.filter(|a| matches!(a, ArgItem::Comment(_)));
                    tile.args.splice(0..0, notes);
                    *old = tile;
                }
                None => t.body.push(TilesItem::Tile(tile)),
            }
            meant.settings = devices.into_iter().map(|d| (d, key.clone())).collect();
        }
        None => {
            let title = device.attr_decoded("Title").unwrap_or_default();
            let slug = match parts.name_of(panel) {
                Some(s) => s,
                None => parts.declare(panel, "TreeDevice", &title, file),
            };
            let name = free_set(&parts, &format!("{slug} tiles"));
            let items = &mut parts.touch(file).items;
            items.push(Item::Tiles(TilesDecl {
                name: name.clone(),
                body: vec![TilesItem::Tile(tile)],
                comment: None,
                end_comment: None,
            }));
            items.push(Item::TilesClaim(TilesClaim {
                slug,
                tiles: name,
                comment: None,
            }));
            meant.settings = vec![(panel.to_string(), key)];
        }
    }
    parts.store(ws);
    let after = ws.compile_after(c).context("This does not work")?;
    guard::only(&c.doc, &after.doc, &meant)
}

// ── What a draft changes ──────────────────────────────────────────────────────

fn tiles_of(doc: &LoxoneDoc) -> BTreeMap<(String, u32), (String, [Now; 3])> {
    let mut out = BTreeMap::new();
    for o in doc.objects() {
        let Some(device) = doc.element_at(&o.path).filter(|d| is_flex(d)) else {
            continue;
        };
        let title = device.attr_decoded("Title").unwrap_or_default();
        for (i, btn) in buttons(device) {
            out.insert((o.uuid.clone(), i), (title.to_string(), now(btn)));
        }
    }
    out
}

/// What changes for the tiles, by tile. `keys` are the keys of the tiles, by
/// panel and tile.
pub fn changes(
    c: &Compiled,
    names: &HashMap<String, String>,
    keys: &HashMap<(String, u32), (String, String)>,
    after: &Logic,
    said_already: &mut Said,
) -> Vec<Group> {
    let (old, new) = (tiles_of(&c.base), tiles_of(&c.doc));
    let words = |f: &Now| {
        let api = f.api.as_deref()?;
        let on: BTreeSet<String> = (f.to.iter())
            .map(|u| names.get(u).cloned().unwrap_or_else(|| after.label(u)))
            .collect();
        let on: Vec<String> = on.into_iter().collect();
        Some(match on.is_empty() {
            true => said(api).to_string(),
            false => format!("{}, {}", on.join(" and "), said(api)),
        })
    };
    let mut groups = Vec::new();
    for (at, (panel, now)) in &new {
        let Some((_, was)) = old.get(at) else {
            continue;
        };
        let mut lines = Vec::new();
        // the blinds and lights it was and is for
        let mut about: Vec<String> = Vec::new();
        for i in (0..3).filter(|&i| was[i] != now[i]) {
            for u in was[i].to.iter().chain(&now[i].to) {
                if names.contains_key(u) && !about.contains(u) {
                    about.push(u.clone());
                }
            }
            let title = SLOTS[i].2;
            match (words(&was[i]), words(&now[i])) {
                (Some(a), Some(b)) if a == b => lines.push(format!("{title}: its command or text")),
                (a, b) => {
                    lines.extend(a.map(|a| format!("{title} no longer: {a}")));
                    lines.extend(b.map(|b| format!("{title} now: {b}")));
                }
            }
        }
        if lines.is_empty() {
            continue;
        }
        let key = keys.get(at);
        said_already
            .params
            .push((at.0.clone(), format!("tile {} ", at.1)));
        groups.push(Group {
            title: match key {
                Some((_, name)) => format!("{panel}, {name}"),
                None => format!("{panel}, tile {}", at.1),
            },
            // the key of the tile opens it
            to: Some(match key {
                Some((uuid, _)) => format!("/switches#{uuid}"),
                None => format!("/switches#{}/{}", at.0, at.1),
            }),
            at: Some(at.0.clone()),
            about,
            subject: format!("Tiles of {panel}"),
            lines,
        });
    }
    groups
}
