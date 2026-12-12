//! The key finder: a lighting controller without lamps. Every key that
//! nothing else reports leads to it, so a press on one shows in its history.
//!
//! The Miniserver reports no key press. It keeps a history of what switched a
//! lighting controller, a blind or a room controller, and that names the key.
//! A key that is wired to nothing, or only to a push button, leaves no trace.

use super::changes::{Group, Said};
use super::parts::Parts;
use super::switches;
use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;
use anyhow::{Context, Result, bail};
use loxone_config::LoxoneDoc;
use loxone_config::logic::{ArgItem, Binding, BindingKind, Item, Module, PortRef, RemovedDecl};
use std::collections::{BTreeSet, HashMap};

/// The helper's name in the program and in the app. It is known by it.
pub const TITLE: &str = "Key finder";
const SLUG: &str = "key_finder";
const MOODS: &str = "key_finder_moods";
/// Its file in a project that is a folder.
const FILE: &str = "key_finder.loxl";
/// The input the keys go to: every pulse selects the next mood.
const INPUT: &str = "NextMood";

/// Two moods, so that every press changes the mood and makes an entry.
const SOURCE: &str = r#"# Find a key in loxli web: every key that nothing else reports leads here.
# A press then shows in this block's history, with the key's name.
key_finder = LightController2("Key finder")

moods key_finder_moods
	"Viel Licht": all on
	"Key": all on
end

key_finder.moods = key_finder_moods
"#;

/// The helper of a program.
pub fn helper(logic: &Logic) -> Option<String> {
    let mut all = logic.blocks.values();
    all.find(|b| b.typ == "LightController2" && b.title == TITLE)
        .map(|b| b.uuid.clone())
}

/// What leads to the helper.
pub fn fed(logic: &Logic) -> BTreeSet<String> {
    let Some(helper) = helper(logic) else {
        return BTreeSet::new();
    };
    let wires = logic.connections();
    (wires.into_iter().filter(|w| w[2] == helper))
        .map(|[from, ..]| from)
        .collect()
}

/// The wires of a program without those to the helper, which is no function
/// of a key.
pub fn wires(logic: &Logic) -> BTreeSet<[String; 4]> {
    let helper = helper(logic);
    let mut all = logic.connections();
    all.retain(|w| Some(&w[2]) != helper.as_ref());
    all
}

/// The keys a press cannot find without the helper. A press shows in the
/// history of what it switched, which the controls `with_history` have. A
/// key that is shown in the app reports itself, and what goes through logic
/// may reach something with a history.
pub fn silent(
    doc: &LoxoneDoc,
    names: &HashMap<String, String>,
    with_history: &[String],
) -> Result<Vec<String>> {
    let panels = switches::view(doc, None, names)?.panels;
    let heard = |k: &switches::Key| {
        names.contains_key(&k.uuid)
            || !k.logic.is_empty()
            || k.acts.iter().any(|a| with_history.contains(&a.target))
    };
    let keys = panels.into_iter().flat_map(|p| p.keys);
    Ok(keys.filter(|k| !heard(k)).map(|k| k.uuid).collect())
}

/// What a draft changes about the helper, in a few words: a line per key
/// says nothing.
pub fn changes(before: &Logic, after: &Logic, said: &mut Said) -> Option<Group> {
    let helper = helper(after)?;
    let (was, now) = (fed(before), fed(after));
    let new = !before.blocks.contains_key(&helper);
    if !new && was == now {
        return None;
    }
    said.objects.insert(helper);
    let keys = |n: usize| match n {
        1 => "1 key leads".to_string(),
        n => format!("{n} keys lead"),
    };
    let mut lines = Vec::new();
    if new {
        lines.push(
            "New: a lighting controller without lamps. The Loxone app shows it as a light.".into(),
        );
    }
    lines.push(format!(
        "{} to it: those that do nothing yet, or only switch a switch. A press on one can then be found.",
        keys(now.len())
    ));
    if !new {
        lines.push(format!(
            "Before: {}.",
            keys(was.len()).replace(" leads", "").replace(" lead", "")
        ));
    }
    Some(Group {
        title: TITLE.into(),
        to: Some("/switches".into()),
        at: None,
        lines,
        about: Vec::new(),
        subject: "Make keys findable".into(),
    })
}

/// Lead the `keys` to the helper, and no others. Makes the helper first.
pub fn edit(ws: &mut Workspace, c: &Compiled, keys: &[String]) -> Result<()> {
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let declared = |ws: &Workspace| -> Result<Option<String>> {
        let files = ws.fragments()?;
        let has =
            |m: &Module| (m.items.iter()).any(|i| matches!(i, Item::Block(b) if b.slug == SLUG));
        Ok(files.into_iter().find(|(_, m)| has(m)).map(|(n, _)| n))
    };
    let file = match declared(ws)? {
        Some(name) => name,
        None => {
            if keys.is_empty() {
                bail!("Every key can be found already");
            }
            // its own file in a folder, else below what the one file has
            let name = match ws.project.module.is_dir() {
                true => FILE.to_string(),
                false => (ws.files.keys())
                    .find(|n| n.ends_with(".loxl"))
                    .context("The project has no source")?
                    .clone(),
            };
            let text = ws.files.entry(name.clone()).or_default();
            if !text.is_empty() {
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push('\n');
            }
            text.push_str(SOURCE);
            name
        }
    };

    let mut parts = Parts::new(ws, c, &logic)?;
    let at = parts.file(&file).context("The key finder's file is gone")?;
    let mut wires = Vec::new();
    for key in keys {
        let typ = logic.blocks.get(key).map_or("", |b| b.typ.as_str());
        let output = match typ {
            "TreeAsensor" | "LoxAIRAsensor" => "AQ",
            _ => "Q",
        };
        wires.push(ArgItem::Binding(Binding {
            port: INPUT.into(),
            kind: BindingKind::Wire(PortRef {
                slug: parts.name(key, at)?,
                port: output.into(),
            }),
            comment: None,
        }));
    }
    let items = &mut parts.touch(at).items;
    let block = items.iter_mut().find_map(|i| match i {
        Item::Block(b) if b.slug == SLUG => Some(b),
        _ => None,
    });
    let block = block.context("The key finder is not in its file")?;
    (block.args).retain(|a| !matches!(a, ArgItem::Binding(b) if b.port == INPUT));
    block.args.extend(wires);
    parts.store(ws);
    Ok(())
}

/// Take the helper out of the program. The names it gave the keys stay:
/// other files may use them by now.
pub fn remove(ws: &mut Workspace, c: &Compiled) -> Result<()> {
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let mut parts = Parts::new(ws, c, &logic)?;
    let is = |i: &Item| match i {
        Item::Block(b) => b.slug == SLUG,
        Item::Moods(m) => m.name == MOODS,
        Item::MoodsClaim(m) => m.slug == SLUG,
        _ => false,
    };
    let at = (0..)
        .map_while(|f| parts.items(f))
        .position(|items| {
            items
                .iter()
                .any(|i| matches!(i, Item::Block(b) if b.slug == SLUG))
        })
        .context("There is no key finder")?;
    let items = &mut parts.touch(at).items;
    items.retain(|i| !is(i));
    // a block the Miniserver runs only goes with this
    if c.base
        .objects()
        .iter()
        .any(|o| o.block_type == "LightController2" && o.title.as_deref() == Some(TITLE))
    {
        items.push(Item::Removed(RemovedDecl {
            slug: SLUG.into(),
            comment: None,
        }));
    }
    parts.store(ws);
    Ok(())
}
