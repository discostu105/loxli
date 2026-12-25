//! What a block is connected to, in words, and changing that.

use std::collections::{BTreeSet, HashMap};

use anyhow::{Context, Result, bail};
use loxone_config::connectors::{self, PortDir};
use loxone_config::port_names::{default_output, name_of};
use loxone_config::{LoxoneDoc, doc, form};
use serde::{Deserialize, Serialize};

use super::changes::{Group, Said};
use super::guard::{self, Meant};
use super::parts::Parts;
use super::setting_words as words;
use super::workspace::{Compiled, Workspace};
use super::{blocks, create, moods, switches};
use crate::logic::Logic;

/// The inputs and outputs of a block.
#[derive(Debug, Serialize)]
pub struct View {
    /// Whether the source can change them
    pub editable: bool,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    /// The kinds that can go into it
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub adds: Vec<Add>,
    pub delete: create::Deletable,
}

/// A kind of block that goes into another one.
#[derive(Debug, Serialize)]
pub struct Add {
    #[serde(rename = "type")]
    pub typ: &'static str,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Port {
    pub key: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub help: String,
    /// Few people look for it
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// The value that a connection replaces
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Why nothing can be connected here
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<End>,
}

/// The other end of a connection.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct End {
    /// `None`: logic that the source writes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    pub key: String,
    /// The block, or the logic
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// What it is on
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Which of its inputs or outputs
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    /// Why it cannot be taken off here
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
}

/// A connection: from an output to an input.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Link {
    pub from: String,
    pub output: String,
    pub to: String,
    pub input: String,
}

impl Link {
    fn wire(&self) -> [String; 4] {
        [
            self.from.clone(),
            self.output.clone(),
            self.to.clone(),
            self.input.clone(),
        ]
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct Edit {
    #[serde(default)]
    pub connect: Vec<Link>,
    #[serde(default)]
    pub disconnect: Vec<Link>,
}

/// Which way a terminal goes, if somebody may connect it.
fn direction(typ: &str, key: &str) -> Option<PortDir> {
    // it leads to the app, whatever the table calls it
    if key.ends_with("API") || matches!(typ, "AutoPilot" | "AutopilotRule") {
        return None;
    }
    let dir = match connectors::builtin(typ) {
        Some(all) => all.iter().find(|p| p.key == key)?.dir,
        // hardware, which has few
        None => match key {
            "I" | "AI" | "Text" => PortDir::Input,
            "Q" | "AQ" | "Qe" | "TQ" => PortDir::Output,
            _ => return None,
        },
    };
    (dir != PortDir::Api).then_some(dir)
}

/// The terminals of an object: key and direction, in their order.
fn terminals(program: &LoxoneDoc, uuid: &str) -> Vec<(String, PortDir)> {
    let Some((typ, el)) = super::settings::element(program, uuid) else {
        return Vec::new();
    };
    let hidden = connectors::hidden_ports(&typ, |a| el.attr(a)).map_or(&[][..], |h| h.0);
    let mut table = connectors::builtin(&typ).unwrap_or_default().to_vec();
    if table.iter().any(|p| p.since > 0) {
        // an older program does not know the new ones
        let version = program.block_version().and_then(|v| v.parse().ok());
        table.retain(|p| p.since <= version.unwrap_or(0));
    }
    let mut out: Vec<(String, PortDir)> = Vec::new();
    let there = doc::ports(el).into_iter().map(|p| p.key);
    for key in (table.iter().map(|p| p.key.to_string())).chain(there) {
        if !hidden.contains(&key.as_str())
            && !out.iter().any(|(k, _)| *k == key)
            && let Some(dir) = direction(&typ, &key)
        {
            out.push((key, dir));
        }
    }
    out
}

/// Whether anything can be connected to the inputs of an object, and to its
/// outputs.
pub fn sides(typ: &str, el: &loxone_config::xml::Element) -> (bool, bool) {
    let table = connectors::builtin(typ).unwrap_or_default();
    let mut out = (false, false);
    let there = doc::ports(el).into_iter().map(|p| p.key);
    for key in (table.iter().map(|p| p.key.to_string())).chain(there) {
        match direction(typ, &key) {
            Some(PortDir::Output) => out.1 = true,
            Some(_) => out.0 = true,
            None => {}
        }
    }
    out
}

const LIGHT: &str = "LightController2";

/// The words for the terminals of one object.
struct Words {
    typ: String,
    actions: Vec<switches::Action>,
    lamps: HashMap<String, String>,
    settings: BTreeSet<String>,
}

impl Words {
    fn of(program: &LoxoneDoc, logic: &Logic, uuid: &str) -> Words {
        let Some((typ, el)) = super::settings::element(program, uuid) else {
            return Words {
                typ: String::new(),
                actions: Vec::new(),
                lamps: HashMap::new(),
                settings: BTreeSet::new(),
            };
        };
        let lamps = match typ.as_str() {
            LIGHT => (moods::circuits(program, logic, uuid, &serde_json::Value::Null).into_iter())
                .flatten()
                .map(|c| (format!("AQ{}", c.n), c.name))
                .collect(),
            _ => HashMap::new(),
        };
        Words {
            actions: switches::actions(program, logic, uuid, &typ),
            settings: form::fields(el).into_iter().map(|f| f.name).collect(),
            lamps,
            typ,
        }
    }

    /// Name, meaning, and whether few people look for it.
    fn port(&self, key: &str, dir: PortDir) -> (String, String, bool) {
        let typ = self.typ.as_str();
        let name = name_of(typ, key);
        if dir != PortDir::Output
            && let Some(a) = switches::action(&self.actions, typ, key)
        {
            let also: Vec<String> = (a.also.iter())
                .map(|(how, what)| format!("{how}: {what}"))
                .collect();
            let lamp = name.strip_prefix("In").map(|n| format!("AQ{n}"));
            let unused = typ == LIGHT && lamp.is_some_and(|l| !self.lamps.contains_key(&l));
            return (words::capital(&a.does), also.join(". "), unused);
        }
        if dir == PortDir::Output
            && let Some(lamp) = self.lamps.get(name)
        {
            return (lamp.clone(), "The lamp".into(), false);
        }
        if typ == LIGHT
            && let Some(n) = name.strip_prefix("AQ").and_then(|n| n.parse::<u8>().ok())
        {
            let free = (1..=n).find(|n| !self.lamps.contains_key(&format!("AQ{n}")));
            return (
                format!("Lamp {n}"),
                "Nothing is connected".into(),
                free != Some(n),
            );
        }
        let (title, help, known) = words::port(typ, key);
        let setting = self.settings.contains(name) && dir != PortDir::Output;
        (title, help, !known || setting || dir == PortDir::Param)
    }
}

/// What a block is connected to. `names` are the app's names.
pub fn view(
    program: &LoxoneDoc,
    source: Option<(&Workspace, &Compiled)>,
    uuid: &str,
    names: &HashMap<String, String>,
) -> Result<View> {
    let logic = Logic::parse(&program.to_bytes())?;
    if !logic.blocks.contains_key(uuid) {
        bail!("The Miniserver does not have this");
    }
    let current = source.map(|(_, c)| blocks::current(names, &c.base, program));
    let names = current.as_ref().unwrap_or(names);
    let parts = (source.map(|(ws, c)| Parts::new(ws, c, &logic))).transpose()?;
    let wires = logic.connections();
    let sites = parts.as_ref().map(Parts::sites).unwrap_or_default();
    let made = made_by_logic(source);
    let mut known: HashMap<String, Words> = HashMap::new();
    let mut end = |other: &str, key: &str, dir: PortDir| {
        let w =
            (known.entry(other.to_string())).or_insert_with(|| Words::of(program, &logic, other));
        let b = logic.blocks.get(other);
        let named = name_of(&w.typ, key);
        // "Output" says nothing when it is the only one
        let plain = dir == PortDir::Output && default_output(&w.typ).unwrap_or("Q") == named
            || dir != PortDir::Output && matches!(named, "I" | "AI" | "In");
        End {
            uuid: Some(other.to_string()),
            key: key.to_string(),
            name: (names.get(other).cloned())
                .or_else(|| b.map(|b| b.title.clone()))
                .unwrap_or_default(),
            kind: b.map(|b| words::kind_name(&b.typ)),
            room: b.and_then(|b| b.room.clone()),
            device: b.and_then(|b| b.device.clone()),
            port: (!plain).then(|| w.port(key, dir).0),
            fixed: None,
        }
    };
    let fixed = |w: &[String; 4]| -> Option<String> {
        let parts = parts.as_ref()?;
        let mut of = (sites.iter())
            .filter(|s| s.from == w[0] && s.out == w[1])
            .filter(|s| s.to.iter().any(|(u, k)| *u == w[2] && *k == w[3]))
            .peekable();
        if of.peek().is_none() {
            return Some(match parts.in_its_template(&w[2], &w[3]) {
                true => "Its template says this. Change it in the source.".into(),
                false => "Drawn in Loxone Config. Change it there.".into(),
            });
        }
        of.any(|s| s.to.len() > 1).then(|| {
            "Its template connects more than this with it. Change it in the source.".into()
        })
    };
    let own = Words::of(program, &logic, uuid);
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    for (key, dir) in terminals(program, uuid) {
        let mut ends: Vec<End> = Vec::new();
        for w in &wires {
            let [from, out, to, input] = w;
            if dir == PortDir::Output && from == uuid && *out == key {
                if made.contains(to) {
                    for (to, input) in beyond(&wires, &made, to) {
                        ends.push(End {
                            fixed: Some("The source calculates with it. Change it there.".into()),
                            ..end(&to, &input, PortDir::Input)
                        });
                    }
                } else {
                    ends.push(End {
                        fixed: fixed(w),
                        ..end(to, input, PortDir::Input)
                    });
                }
            }
            if dir != PortDir::Output && to == uuid && *input == key {
                if made.contains(from) {
                    let text = parts.as_ref().and_then(|p| p.expression(uuid, &key));
                    ends.push(End {
                        uuid: None,
                        key: String::new(),
                        name: text.unwrap_or_else(|| "Logic in the source".into()),
                        kind: None,
                        room: None,
                        device: None,
                        port: None,
                        fixed: Some("The source calculates this. Change it there.".into()),
                    });
                } else {
                    ends.push(End {
                        fixed: fixed(w),
                        ..end(from, out, PortDir::Output)
                    });
                }
            }
        }
        ends.dedup();
        let (name, help, more) = own.port(&key, dir);
        let value = (parts.as_ref())
            .filter(|_| dir != PortDir::Output)
            .and_then(|p| p.value_of(uuid, &key))
            .map(|v| v.to_string());
        let closed = (parts.as_ref())
            .filter(|p| dir != PortDir::Output && p.set_by_template(uuid, &key))
            .map(|_| "Its template sets this.".to_string());
        let port = Port {
            closed,
            key,
            name,
            help,
            more,
            value,
            ends,
        };
        if dir == PortDir::Output {
            outputs.push(port);
        } else {
            inputs.push(port);
        }
    }
    let editable = parts.as_ref().is_some_and(|p| p.reachable(uuid));
    let adds = (parts.as_ref())
        .filter(|p| p.reachable(uuid))
        .map(|_| create::adds(&logic.blocks[uuid].typ))
        .unwrap_or_default();
    let delete = match (&parts, source) {
        (Some(_), Some((ws, c))) => create::deletable(ws, c, &logic, uuid, names),
        _ => create::Deletable::no("There is no project to change."),
    };
    Ok(View {
        editable,
        inputs,
        outputs,
        adds,
        delete,
    })
}

/// The blocks that the source's expressions become.
fn made_by_logic(source: Option<(&Workspace, &Compiled)>) -> BTreeSet<String> {
    (source.iter())
        .flat_map(|(_, c)| c.lock.objects.values())
        .filter(|o| o.expr_owned)
        .map(|o| o.uuid.clone())
        .collect()
}

/// The inputs behind a block that an expression became.
fn beyond(
    wires: &BTreeSet<[String; 4]>,
    made: &BTreeSet<String>,
    start: &str,
) -> BTreeSet<(String, String)> {
    let (mut out, mut seen) = (BTreeSet::new(), BTreeSet::new());
    let mut next = vec![start.to_string()];
    while let Some(at) = next.pop() {
        if !seen.insert(at.clone()) {
            continue;
        }
        for [from, _, to, input] in wires {
            if *from != at {
                continue;
            }
            if made.contains(to) {
                next.push(to.clone());
            } else {
                out.insert((to.clone(), input.clone()));
            }
        }
    }
    out
}

/// Connect and take off, in the source.
pub fn edit(ws: &mut Workspace, c: &Compiled, edit: &Edit) -> Result<()> {
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let before = logic.connections();
    let mut parts = Parts::new(ws, c, &logic)?;
    let made = made_by_logic(Some((ws, c)));
    let mut meant = Meant::default();
    let mut wanted = before.clone();

    let sites = parts.sites();
    let mut off = Vec::new();
    for l in &edit.disconnect {
        if !wanted.remove(&l.wire()) {
            bail!("They are not connected any more");
        }
        let target = [(l.to.clone(), l.input.clone())];
        let of = |s: &&super::parts::Site| s.from == l.from && s.out == l.output && s.to == target;
        let found: Vec<_> = sites.iter().filter(of).cloned().collect();
        if found.is_empty() {
            bail!("loxli cannot take this off here. Change it in the source.");
        }
        off.extend(found);
    }
    parts.disconnect(off);

    for l in &edit.connect {
        let port = |uuid: &str, key: &str| {
            (terminals(&c.doc, uuid).into_iter())
                .find(|(k, _)| k == key)
                .map(|(_, d)| d)
        };
        if port(&l.from, &l.output) != Some(PortDir::Output) {
            bail!("There is no such output");
        }
        if port(&l.to, &l.input).is_none_or(|d| d == PortDir::Output) {
            bail!("There is no such input");
        }
        for uuid in [&l.from, &l.to] {
            if made.contains(uuid) || !parts.reachable(uuid) {
                bail!("loxli cannot connect this here. Change it in the source.");
            }
        }
        if !wanted.insert(l.wire()) {
            bail!("They are connected already");
        }
        if parts.clear(&l.to, &l.input)? {
            meant.settings.push((l.to.clone(), l.input.clone()));
        }
        let output = name_of(parts.type_of(&l.from), &l.output).to_string();
        parts.connect(&l.from, &output, &l.to, &l.input)?;
    }
    parts.store(ws);

    let short = |all: &BTreeSet<[String; 4]>| -> BTreeSet<guard::Wire> {
        (all.iter().cloned())
            .map(|[from, _, to, key]| (from, to, key))
            .collect()
    };
    let (was, is) = (short(&before), short(&wanted));
    meant.connect = is.difference(&was).cloned().collect();
    meant.disconnect = was.difference(&is).cloned().collect();
    let after = ws.compile_after(c).context("This does not work")?;
    guard::only(&c.doc, &after.doc, &meant)?;
    let now = Logic::parse(&after.doc.to_bytes())?.connections();
    if now != wanted {
        bail!("loxli cannot connect this here. Change it in the source.");
    }
    Ok(())
}

// ── In words ──────────────────────────────────────────────────────────────────

/// Up to this many new or deleted blocks have a card of their own.
const CARDS: usize = 4;

/// What a draft makes, deletes and connects. `said` has what other groups say
/// already.
pub fn changes(
    c: &Compiled,
    before: &Logic,
    after: &Logic,
    names: &HashMap<String, String>,
    said: &mut Said,
) -> Vec<Group> {
    let names = blocks::current(names, &c.base, &c.doc);
    let made: BTreeSet<&String> = (c.lock.objects.values())
        .filter(|o| o.expr_owned)
        .map(|o| &o.uuid)
        .collect();
    let name = |uuid: &str| {
        let block = after.blocks.get(uuid).or_else(|| before.blocks.get(uuid));
        (names.get(uuid).cloned())
            .or_else(|| block.map(|b| b.title.clone()))
            .unwrap_or_default()
    };
    let shown = |uuid: &String| -> bool {
        let b = after.blocks.get(uuid).or_else(|| before.blocks.get(uuid));
        !made.contains(uuid)
            && !said.objects.contains(uuid)
            && b.is_some_and(|b| {
                !guard::reference(&b.typ) && !blocks::OTHER.contains(&b.typ.as_str())
            })
    };
    let mut out: Vec<Group> = Vec::new();
    let mut whole = BTreeSet::new();
    for (from, to, word, subject) in [
        (before, after, "New", "New"),
        (after, before, "Deleted", "Delete"),
    ] {
        let mut all: Vec<&String> = (to.blocks.keys())
            .filter(|u| !from.blocks.contains_key(*u) && shown(u))
            .collect();
        all.sort_by_key(|u| (name(u).to_lowercase(), (*u).clone()));
        let kind = |uuid: &str| {
            let b = &to.blocks[uuid];
            let kind = words::kind_name(&b.typ);
            match &b.room {
                Some(room) => format!("{kind} in {room}"),
                None => kind,
            }
        };
        let page = |uuid: &str| (word == "New").then(|| format!("/config/{uuid}"));
        if all.len() > CARDS {
            out.push(Group {
                title: format!("{word}: {} things", all.len()),
                to: None,
                at: None,
                lines: (all.iter())
                    .map(|u| format!("{}: {}", name(u), kind(u)))
                    .collect(),
                about: all.iter().map(|u| u.to_string()).collect(),
                subject: format!("{subject} {} things", all.len()),
            });
        } else {
            out.extend(all.iter().map(|u| Group {
                title: name(u),
                to: page(u),
                at: Some(u.to_string()),
                lines: vec![format!("{word}: {}", kind(u))],
                about: Vec::new(),
                subject: format!("{subject} {}", name(u)),
            }));
        }
        whole.extend(all.into_iter().cloned());
    }

    // connections, with the block that something is connected to
    let (was, is) = (before.connections(), after.connections());
    let mut known: HashMap<(bool, String), Words> = HashMap::new();
    let mut port = |new: bool, uuid: &str, key: &str, dir: PortDir| {
        let (doc, logic) = if new {
            (&c.doc, after)
        } else {
            (&c.base, before)
        };
        (known.entry((new, uuid.to_string())))
            .or_insert_with(|| Words::of(doc, logic, uuid))
            .port(key, dir)
            .0
    };
    let mut lines: Vec<(String, String)> = Vec::new();
    for (new, all, logic, sign) in [
        (false, was.difference(&is), before, '-'),
        (true, is.difference(&was), after, '+'),
    ] {
        for w in all {
            let [from, output, to, input] = w;
            let line = format!("{sign} wire   {}", logic.connection_label(w));
            if !shown(from) || !shown(to) || said.lines.contains(&line) {
                continue;
            }
            said.lines.insert(line);
            // a deleted block is gone, and so is what led to it
            if !new && whole.contains(to) {
                continue;
            }
            let typ = logic.blocks[from].typ.as_str();
            let only = default_output(typ).unwrap_or("Q") == name_of(typ, output);
            let source = match only {
                true => name(from),
                false => format!(
                    "{}, {}",
                    name(from),
                    port(new, from, output, PortDir::Output)
                ),
            };
            let word = if new {
                "Connected"
            } else {
                "No longer connected"
            };
            let input = port(new, to, input, PortDir::Input);
            lines.push((to.clone(), format!("{word}: {source} → {input}")));
        }
    }
    for (to, line) in lines {
        match out.iter_mut().find(|g| g.at.as_deref() == Some(&to)) {
            Some(g) => g.lines.push(line),
            None => out.push(Group {
                title: name(&to),
                to: Some(format!("/config/{to}")),
                lines: vec![line],
                about: Vec::new(),
                subject: format!("Connections of {}", name(&to)),
                at: Some(to),
            }),
        }
    }
    // what the diff calls them
    for u in &whole {
        for (logic, sign) in [(after, '+'), (before, '-')] {
            let Some(b) = logic.blocks.get(u) else {
                continue;
            };
            let on = (b.device.as_ref()).map_or(String::new(), |d| format!(" · {d}"));
            let mut line = |typ: &str| {
                let line = format!("{sign} block  {} ({typ}){on}", b.title);
                said.lines.insert(line);
            };
            line(&b.typ);
            // it has a group for the rights on it
            if matches!(b.typ.as_str(), "Place" | "Category") {
                line("RightGroup");
            }
        }
    }
    out
}
