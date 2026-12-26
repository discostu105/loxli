//! The wall switches: what a key does, and giving it something else to do.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Context, Result, bail};
use loxone_config::LoxoneDoc;
use loxone_config::port_names::{key_or_raw, name_of};
use loxone_config::xml::Element;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::changes::{Group, Said};
use super::finder;
use super::guard::{self, Meant};
use super::moods;
use super::parts::{Parts, Site};
use super::tiles::{self, Command, Flex};
use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;

#[derive(Debug, Serialize)]
pub struct View {
    pub panels: Vec<Panel>,
    pub targets: Vec<Target>,
    /// What a tile of a panel with a display can be told to do
    pub commands: Vec<Command>,
    /// The keys (their UUIDs) and the tiles without a key (`<panel>/<number>`)
    /// that do something else in the draft than in the house
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
}

impl View {
    /// What each key and tile does, by its address.
    fn does(&self) -> HashMap<String, Vec<String>> {
        let mut all: HashMap<String, Vec<String>> = HashMap::new();
        for p in &self.panels {
            for k in &p.keys {
                let acts = (k.acts.iter()).map(|a| format!("{} {}", a.target, a.action));
                let logic = (k.logic.iter()).map(|o| format!("{} {}", o.uuid, o.to.join(" ")));
                (all.entry(k.uuid.clone()).or_default()).extend(acts.chain(logic));
            }
            let Some(Face::Flex(flex)) = &p.face else {
                continue;
            };
            for t in &flex.tiles {
                let key = p.keys.iter().find(|k| k.tile == Some(t.index));
                let at = key.map_or_else(|| format!("{}/{}", p.id, t.index), |k| k.uuid.clone());
                let does = (t.functions.iter())
                    .map(|f| format!("{} {:?} {}", f.slot, f.command, f.to.join(" ")));
                all.entry(at).or_default().extend(does);
            }
        }
        all.values_mut().for_each(|v| v.sort());
        all
    }
}

#[derive(Debug, Serialize)]
pub struct Panel {
    pub id: String,
    pub name: String,
    pub room: Option<String>,
    pub keys: Vec<Key>,
    /// How it looks on the wall, where the program tells
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<Face>,
}

/// What a panel is, as far as that tells where its keys are.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Face {
    /// Five touch points, each key with its number. Where a number is on the
    /// wall is with the drawing (`Touch` in `web/src/switches.tsx`). A Touch
    /// that hangs turned is drawn like any other: the program file has an
    /// attribute for it (`TOr`) that no document explains.
    Touch,
    /// Tiles on a display
    Flex(Flex),
    /// Inputs with a push button each
    Buttons,
}

#[derive(Debug, Serialize)]
pub struct Key {
    pub uuid: String,
    pub name: String,
    /// The touch point of a Touch, 1 to 5
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<u8>,
    /// The tile of a panel with a display
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<u32>,
    pub acts: Vec<Doing>,
    /// What else hangs on it, which cannot change here
    pub logic: Vec<Other>,
}

/// One thing a key does.
#[derive(Debug, Serialize)]
pub struct Doing {
    pub target: String,
    pub name: String,
    pub room: Option<String>,
    /// The action's name for [`Act`]
    pub action: String,
    pub does: String,
    /// What else a press can do: "Double click", "off"
    pub also: Vec<(&'static str, String)>,
    /// The source makes the connection, in a way that can be edited
    pub editable: bool,
}

#[derive(Debug, Serialize)]
pub struct Other {
    pub uuid: String,
    pub name: String,
    /// What the panel itself controls
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<String>,
    /// What a tile does by itself, which changes with the tile
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tile: bool,
}

/// Something a key can control.
#[derive(Debug, Serialize)]
pub struct Target {
    pub uuid: String,
    pub name: String,
    pub room: Option<String>,
    /// `light`, `blind`, `switch` or `central`
    pub kind: &'static str,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Action {
    pub id: String,
    pub does: String,
    pub also: Vec<(&'static str, String)>,
}

/// What a key shall do.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Act {
    pub target: String,
    pub action: String,
}

// ── Actions ───────────────────────────────────────────────────────────────────

fn kind_of(typ: &str) -> Option<&'static str> {
    Some(match typ {
        "LightController2" => "light",
        "AutoJalousie" => "blind",
        "CentralLight" | "CentralShade" => "central",
        "PushButton" | "PButtonT" => "switch",
        _ => return None,
    })
}

/// What the types of targets can do; a light adds its moods and lamps.
fn fixed_actions(typ: &str) -> Vec<Action> {
    const DOUBLE: &str = "Double click";
    let a = |id: &str, does: &str, also: &[(&'static str, &str)]| Action {
        id: id.into(),
        does: does.into(),
        also: also.iter().map(|(g, d)| (*g, d.to_string())).collect(),
    };
    match typ {
        "LightController2" => vec![
            a("NextMood", "next mood", &[(DOUBLE, "off")]),
            a("PrevMood", "previous mood", &[(DOUBLE, "off")]),
            a("On", "all on", &[]),
            a("Reset", "off", &[]),
        ],
        "CentralLight" => vec![
            a("NextMood", "next mood", &[]),
            a("PrevMood", "previous mood", &[]),
            a("On", "all on", &[]),
            a("Reset", "all off", &[]),
        ],
        "AutoJalousie" | "CentralShade" => {
            let mut all = vec![
                a("Toggle", "open, stop and close in turn", &[]),
                a("TriggerUp", "up while held", &[(DOUBLE, "up all the way")]),
                a(
                    "TriggerDown",
                    "down while held",
                    &[(DOUBLE, "down all the way")],
                ),
                a("EndUp", "open", &[]),
                a("EndDown", "close", &[]),
                a("Shade", "shade, slightly open", &[]),
                a("AutoShade", "start the sun automatic", &[]),
                a("Stop", "stop", &[]),
            ];
            if typ == "AutoJalousie" {
                for x in all
                    .iter_mut()
                    .filter(|x| x.id == "EndUp" || x.id == "EndDown")
                {
                    x.also = vec![("While it moves", "stop".into())];
                }
            }
            all
        }
        "PushButton" => vec![
            a("Toggle", "on and off in turn", &[]),
            a("On", "on", &[]),
            a("Reset", "off", &[]),
        ],
        "PButtonT" => vec![a("Trigger", "start", &[])],
        _ => Vec::new(),
    }
}

pub(super) fn actions(doc: &LoxoneDoc, logic: &Logic, uuid: &str, typ: &str) -> Vec<Action> {
    let mut out = fixed_actions(typ);
    if typ != "LightController2" {
        return out;
    }
    if let Ok(m) = moods::controller(doc, uuid).and_then(moods::moods_of) {
        for mood in &m.moods {
            let n = mood.sid.as_deref().and_then(|s| s.parse::<u8>().ok());
            if let Some(n @ 1..=8) = n {
                out.push(Action {
                    id: format!("Sel{n}"),
                    does: format!("mood \"{}\"", mood.name),
                    also: vec![
                        ("Click again", "next mood".into()),
                        ("Hold", "add this mood".into()),
                    ],
                });
            }
        }
    }
    for lamp in moods::circuits(doc, logic, uuid, &Value::Null).unwrap_or_default() {
        if lamp.n <= 8 {
            let dims = lamp.kind != "switch";
            out.push(Action {
                id: format!("In{}", lamp.n),
                does: format!("{} on and off", lamp.name),
                also: dims
                    .then(|| ("Hold", "dim".to_string()))
                    .into_iter()
                    .collect(),
            });
        }
    }
    out
}

/// What an input of a target does; `None` for one that is no key's.
pub(super) fn action(actions: &[Action], typ: &str, key: &str) -> Option<Action> {
    let port = name_of(typ, key);
    if let Some(a) = actions.iter().find(|a| a.id == port) {
        return Some(a.clone());
    }
    let does = match port.strip_prefix("Sel").or(port.strip_prefix("In")) {
        Some(n) if n.parse::<u8>().is_ok() && kind_of(typ).is_some() => match port {
            p if p.starts_with("Sel") => format!("mood {n}"),
            _ => format!("lamp {n} on and off"),
        },
        _ if port == "T5" => "each key as Loxone sets it".to_string(),
        _ => return None,
    };
    Some(Action {
        id: port.to_string(),
        does,
        also: Vec::new(),
    })
}

// ── Keys ──────────────────────────────────────────────────────────────────────

/// Devices that are nothing but keys.
const TOUCH: &[&str] = &["32771", "32773", "32799", "22", "6", "74"];
/// Devices with inputs that a key may hang on.
const INPUTS: &[&str] = &["7", "2", "5", "76"];
/// Devices with five touch points and nothing else to press: the Touch Tree
/// (32771), the Touch Air (22), and 32773, which has the same inputs. Every one
/// of them in the public configs has the inputs I1 to I5 with the kinds 16 to
/// 20, and one more for all five (T5).
const FIVE: &[&str] = &["32771", "32773", "22"];

struct Found {
    uuid: String,
    name: String,
    panel: String,
    panel_name: String,
    room: Option<String>,
    /// A key for sure, not just an input
    touch: bool,
    /// Free inputs of this kind are worth showing
    input: bool,
    /// What the panel itself does
    tile: Vec<(String, Vec<String>)>,
    /// Its touch point, if it is one of five
    at: Option<u8>,
    /// Its tile on a display
    index: Option<u32>,
    /// The device it is a part of, which has the tiles
    device: String,
    /// On a panel with tiles
    flex: bool,
    analog: bool,
}

fn parent(doc: &LoxoneDoc, path: &[usize], up: usize) -> Option<Element> {
    let path = path.get(..path.len().checked_sub(up)?)?;
    doc.element_at(path).cloned()
}

fn find_keys(doc: &LoxoneDoc, logic: &Logic) -> Vec<Found> {
    let mut out = Vec::new();
    // only a house with tiles pays for it
    let linked = std::cell::LazyCell::new(|| loxone_config::logic::api_linked(doc));
    for o in doc.objects() {
        let analog = matches!(o.block_type.as_str(), "TreeAsensor" | "LoxAIRAsensor");
        let digital = matches!(
            o.block_type.as_str(),
            "TreeSensor" | "LoxAIRsensor" | "DigitalIn"
        );
        if !analog && !digital {
            continue;
        }
        let (Some(el), Some(b)) = (doc.element_at(&o.path), logic.blocks.get(&o.uuid)) else {
            continue;
        };
        // the low battery
        if el.attr("EnoceanSubType") == Some("68") {
            continue;
        }
        let Some(mut device) = parent(doc, &o.path, 1) else {
            continue;
        };
        let panel = device.attr("U").unwrap_or_default().to_string();
        let caption = device.attr("Type") == Some("LoxDeviceCaption");
        if caption {
            device = parent(doc, &o.path, 2).unwrap_or(device);
        }
        let sub = device.attr("SubType").unwrap_or_default();
        let touch = digital && (caption || TOUCH.contains(&sub));
        let iname = o.iname.clone().unwrap_or_default();
        let n = iname.trim_start_matches(|c: char| c.is_alphabetic());
        // The kind of input: 16 to 20 are the touch points 1 to 5, and 86
        // upward the tiles 2 upward of a panel with a display (loxone-format.md,
        // *Touch Pure Flex tiles*). The name of the input does not tell the tile.
        let kind = el
            .attr("EnoceanSubType")
            .and_then(|k| k.parse::<u32>().ok());
        let flex = tiles::is_flex(&device);
        let index = match kind {
            Some(k @ 86..) if flex && digital => Some(k - 84),
            _ => None,
        };
        let name = if analog {
            "All keys".to_string()
        } else if b.title == iname {
            format!("Key {n}")
        } else {
            b.title.clone()
        };
        let title = device
            .attr_decoded("Title")
            .unwrap_or_default()
            .into_owned();
        out.push(Found {
            name,
            panel_name: b.device.clone().unwrap_or(title),
            room: b.room.clone(),
            touch,
            input: digital && (INPUTS.contains(&sub) || o.block_type == "DigitalIn"),
            tile: index.map_or_else(Vec::new, |i| {
                let linked = linked.get(device.attr("U").unwrap_or_default());
                tiles::doing(&device, i, logic, linked.map_or(&[], Vec::as_slice))
            }),
            at: match kind {
                Some(k @ 16..=20) if digital && FIVE.contains(&sub) && !flex => {
                    Some((k - 15) as u8)
                }
                _ => None,
            },
            index,
            device: device.attr("U").unwrap_or_default().to_string(),
            flex,
            analog,
            panel,
            uuid: o.uuid,
        });
    }
    out
}

/// How each panel looks on the wall, where the program tells for certain.
fn faces(
    doc: &LoxoneDoc,
    found: &[Found],
    logic: &Logic,
    source: Option<(&Workspace, &Compiled)>,
    name: &dyn Fn(&str) -> String,
) -> Result<HashMap<String, Face>> {
    let mut out = HashMap::new();
    // only a house with tiles pays for it
    let any = found.iter().any(|k| k.flex);
    let mut linked = match any {
        true => loxone_config::logic::api_linked(doc),
        false => Default::default(),
    };
    let shared = match source {
        Some((ws, c)) if any => tiles::shared(ws, c, logic)?,
        _ => HashMap::new(),
    };
    let objects = doc.objects();
    for k in found {
        if out.contains_key(&k.panel) {
            continue;
        }
        let keys = || found.iter().filter(|x| x.panel == k.panel);
        let device = (objects.iter())
            .find(|o| o.uuid == k.device)
            .and_then(|o| Some((o, doc.element_at(&o.path)?)));
        let face = match device {
            Some((o, el)) if k.flex => {
                let linked = linked.remove(&k.device).unwrap_or_default();
                let mut flex = tiles::face(el, logic, &linked, name);
                let title = |uuid: &String| {
                    let o = objects.iter().find(|o| o.uuid == *uuid);
                    o.and_then(|o| o.title.clone()).unwrap_or_default()
                };
                flex.shared = (shared.get(&k.device).into_iter().flatten())
                    .map(title)
                    .collect();
                flex.fixed = match source {
                    None => Some("Without a project, the tiles change in Loxone Config."),
                    Some(_) if o.block_type != "TreeDevice" => {
                        Some("The tiles of an Air panel change in Loxone Config.")
                    }
                    Some(_) => None,
                };
                Face::Flex(flex)
            }
            _ => {
                // the five touch points, each once, and nothing else to press
                let mut points: Vec<u8> = keys().filter_map(|x| x.at).collect();
                points.sort_unstable();
                if points == [1, 2, 3, 4, 5] && keys().all(|x| x.at.is_some() || x.analog) {
                    Face::Touch
                } else if keys().all(|x| x.input) {
                    Face::Buttons
                } else {
                    continue;
                }
            }
        };
        out.insert(k.panel.clone(), face);
    }
    Ok(out)
}

/// The blocks that only pass a key on: the key itself, and a block that
/// makes a push-button of a rocker switch.
fn sources(wires: &BTreeSet<[String; 4]>, logic: &Logic, key: &str) -> Vec<String> {
    let mut out = vec![key.to_string()];
    for [from, _, to, input] in wires {
        let passes = from == key
            && (logic.blocks.get(to))
                .is_some_and(|b| b.typ == "Switch2Button" && name_of(&b.typ, input) == "Trigger")
            && wires.iter().filter(|w| w[2] == *to).count() == 1;
        if passes {
            out.push(to.clone());
        }
    }
    out
}

/// Everything a page of switches shows. `source` is the project; without it,
/// nothing can change.
pub fn view(
    doc: &LoxoneDoc,
    source: Option<(&Workspace, &Compiled)>,
    names: &HashMap<String, String>,
) -> Result<View> {
    let logic = Logic::parse(&doc.to_bytes())?;
    let wires = finder::wires(&logic);
    let helper = finder::helper(&logic);
    let sites: Vec<Site> = match source {
        Some((ws, c)) => Parts::new(ws, c, &logic)?.sites(),
        None => Vec::new(),
    };
    let name = |uuid: &str| {
        names
            .get(uuid)
            .cloned()
            .unwrap_or_else(|| logic.label(uuid))
    };
    let mut targets: BTreeMap<String, Target> = BTreeMap::new();
    for b in logic.blocks.values() {
        if let Some(kind) = kind_of(&b.typ)
            && Some(&b.uuid) != helper.as_ref()
        {
            targets.insert(
                b.uuid.clone(),
                Target {
                    uuid: b.uuid.clone(),
                    name: name(&b.uuid),
                    room: b.room.clone(),
                    kind,
                    actions: actions(doc, &logic, &b.uuid, &b.typ),
                },
            );
        }
    }
    let rules: Vec<(String, String, String)> = doc
        .objects()
        .into_iter()
        .filter(|o| o.block_type == "AutopilotRule")
        .filter_map(|o| {
            let apc = doc.element_at(&o.path)?.attr_decoded("APC")?.into_owned();
            Some((o.uuid, o.title.unwrap_or_default(), apc))
        })
        .collect();

    let found = find_keys(doc, &logic);
    let mut faces = faces(doc, &found, &logic, source, &name)?;
    let mut panels: Vec<Panel> = Vec::new();
    for k in found {
        let from = sources(&wires, &logic, &k.uuid);
        let (mut acts, mut other) = (Vec::new(), Vec::new());
        for [s, _, to, input] in wires.iter().filter(|w| from.contains(&w[0])) {
            if from.contains(to) {
                continue;
            }
            let act = targets
                .get(to)
                .and_then(|t| action(&t.actions, &logic.blocks[to].typ, input).map(|a| (t, a)));
            match act {
                Some((t, a)) => acts.push(Doing {
                    target: to.clone(),
                    name: t.name.clone(),
                    room: t.room.clone(),
                    editable: sites
                        .iter()
                        .any(|x| x.from == *s && x.to == [(to.clone(), input.clone())]),
                    action: a.id,
                    does: a.does,
                    also: a.also,
                }),
                None => other.push(Other {
                    uuid: to.clone(),
                    name: name(to),
                    to: Vec::new(),
                    tile: false,
                }),
            }
        }
        // two outputs of a key can go to the same input
        acts.dedup_by(|a, b| (&a.target, &a.action) == (&b.target, &b.action));
        for (does, to) in &k.tile {
            let on: Vec<String> = to.iter().map(|t| name(t)).collect();
            other.push(Other {
                uuid: k.uuid.clone(),
                name: if on.is_empty() {
                    format!("On the panel itself: {does}")
                } else {
                    format!("On the panel itself: {} ({does})", on.join(", "))
                },
                to: to.clone(),
                tile: true,
            });
        }
        for (uuid, title, apc) in &rules {
            if apc.contains(&k.uuid) {
                other.push(Other {
                    uuid: uuid.clone(),
                    name: format!("Automation \"{title}\""),
                    to: Vec::new(),
                    tile: false,
                });
            }
        }
        let wired = wires.iter().any(|w| from.contains(&w[0]));
        let shown = !acts.is_empty() || k.touch || k.input && !wired;
        if !shown {
            continue;
        }
        let key = Key {
            uuid: k.uuid,
            name: k.name,
            at: k.at,
            tile: k.index,
            acts,
            logic: other,
        };
        match panels.iter_mut().find(|p| p.id == k.panel) {
            Some(p) => p.keys.push(key),
            None => panels.push(Panel {
                face: faces.remove(&k.panel),
                id: k.panel,
                name: k.panel_name,
                room: k.room,
                keys: vec![key],
            }),
        }
    }
    panels.sort_by_key(|p| (p.room.is_none(), p.room.clone(), p.name.to_lowercase()));
    let mut targets: Vec<Target> = targets
        .into_values()
        .filter(|t| !t.actions.is_empty())
        .collect();
    targets.sort_by_key(|t| (t.room.clone(), t.name.to_lowercase()));
    Ok(View {
        panels,
        targets,
        commands: tiles::commands(doc),
        changed: Vec::new(),
    })
}

/// The switches of the draft, with what it changes.
pub fn drafted(
    doc: &LoxoneDoc,
    source: Option<(&Workspace, &Compiled)>,
    names: &HashMap<String, String>,
) -> Result<View> {
    let mut now = view(doc, source, names)?;
    if let Some((_, c)) = source.filter(|(_, c)| c.base.to_bytes() != doc.to_bytes()) {
        let was = view(&c.base, None, names)?.does();
        now.changed = (now.does().into_iter())
            .filter(|(at, does)| was.get(at) != Some(does))
            .map(|(at, _)| at)
            .collect();
        now.changed.sort();
    }
    Ok(now)
}

/// Give a key exactly these things to do, in the source.
pub fn edit(ws: &mut Workspace, c: &Compiled, key: &str, acts: &[Act]) -> Result<()> {
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let wires = finder::wires(&logic);
    if !find_keys(&c.doc, &logic).iter().any(|k| k.uuid == key) {
        bail!("This is not a key of a switch");
    }
    let from = sources(&wires, &logic, key);
    let typ = |uuid: &str| logic.blocks.get(uuid).map_or("", |b| b.typ.as_str());

    let mut want: BTreeSet<(String, String)> = BTreeSet::new();
    for a in acts {
        let t = typ(&a.target);
        if kind_of(t).is_none() {
            bail!("A key cannot control that");
        }
        let input = key_or_raw(t, &a.action).to_string();
        let have = wires
            .iter()
            .any(|w| from.contains(&w[0]) && w[2] == a.target && w[3] == input);
        let can = actions(&c.doc, &logic, &a.target, t)
            .iter()
            .any(|x| x.id == a.action);
        if !have && !can {
            bail!("{} cannot do that", logic.label(&a.target));
        }
        want.insert((a.target.clone(), input));
    }

    let mut meant = Meant::default();
    let mut gone = BTreeSet::new();
    let mut have = BTreeSet::new();
    for [s, _, to, input] in wires.iter().filter(|w| from.contains(&w[0])) {
        if action(&actions(&c.doc, &logic, to, typ(to)), typ(to), input).is_none()
            || kind_of(typ(to)).is_none()
        {
            continue;
        }
        let end = (to.clone(), input.clone());
        if want.contains(&end) {
            have.insert(end);
        } else {
            gone.insert((s.clone(), to.clone(), input.clone()));
        }
    }
    let new: Vec<_> = want.difference(&have).cloned().collect();
    if gone.is_empty() && new.is_empty() {
        return Ok(());
    }

    let mut parts = Parts::new(ws, c, &logic)?;
    let mut remove = Vec::new();
    for (s, to, input) in &gone {
        let sites: Vec<Site> = parts
            .sites()
            .into_iter()
            .filter(|x| x.from == *s && x.to == [(to.clone(), input.clone())])
            .collect();
        if sites.is_empty() {
            bail!(
                "loxli cannot take {} off this key: that is not in the source, or goes through logic.",
                logic.label(to)
            );
        }
        remove.extend(sites);
    }
    parts.disconnect(remove);
    let source = from.last().expect("at least the key");
    let output = match typ(source) {
        "TreeAsensor" | "LoxAIRAsensor" => "AQ",
        _ => "Q",
    };
    for (to, input) in new {
        parts.connect(source, output, &to, &input)?;
        meant.connect.insert((source.clone(), to, input));
    }
    meant.disconnect = gone;
    parts.store(ws);
    let after = ws.compile_after(c).context("This does not work")?;
    guard::only(&c.doc, &after.doc, &meant)
}

// ── What a draft changes ──────────────────────────────────────────────────────

/// What changes for the keys, by key.
pub fn changes(
    c: &Compiled,
    before: &Logic,
    after: &Logic,
    names: &HashMap<String, String>,
    said: &mut Said,
) -> Vec<Group> {
    let (old, new) = (finder::wires(before), finder::wires(after));
    let mut groups: Vec<Group> = Vec::new();
    let found = find_keys(&c.doc, after);
    let tiles: HashMap<(String, u32), (String, String)> = (found.iter())
        .filter_map(|k| {
            Some((
                (k.device.clone(), k.index?),
                (k.uuid.clone(), k.name.clone()),
            ))
        })
        .collect();
    for k in found {
        let mut lines = Vec::new();
        let mut about: Vec<String> = Vec::new();
        for (a, b, logic, doc, word, sign) in [
            (&old, &new, before, &c.base, "No longer", '-'),
            (&new, &old, after, &c.doc, "Now", '+'),
        ] {
            let from = sources(a, logic, &k.uuid);
            for w in a.difference(b).filter(|w| from.contains(&w[0])) {
                let Some(t) = logic
                    .blocks
                    .get(&w[2])
                    .filter(|t| kind_of(&t.typ).is_some())
                else {
                    continue;
                };
                let all = actions(doc, logic, &w[2], &t.typ);
                let Some(x) = action(&all, &t.typ, &w[3]) else {
                    continue;
                };
                let target = names.get(&w[2]).unwrap_or(&t.title);
                lines.push(format!("{word}: {target}, {}", x.does));
                if !about.contains(&w[2]) {
                    about.push(w[2].clone());
                }
                said.lines
                    .insert(format!("{sign} wire   {}", logic.connection_label(w)));
            }
        }
        if !lines.is_empty() {
            groups.push(Group {
                title: format!("{}, {}", k.panel_name, k.name),
                to: Some(format!("/switches#{}", k.uuid)),
                at: Some(k.uuid.clone()),
                subject: format!("Switch {}", k.panel_name),
                lines,
                about,
            });
        }
    }
    groups.extend(tiles::changes(c, names, &tiles, after, said));
    groups
}
