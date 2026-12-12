//! Which key on the wall was pressed. The Miniserver does not report a key:
//! it reports what switched, and its history says what did it. An input that
//! is shown in the app reports itself.

use std::collections::HashMap;

use anyhow::Result;
use loxone_config::LoxoneDoc;
use serde::Serialize;

use super::hub::Sign;
use super::{devices, switches};
use crate::logic::Logic;

#[derive(Debug, Default, Serialize)]
pub struct Pressed {
    /// Newest first, each key once
    pub keys: Vec<Key>,
    /// What switched without a key that loxli knows, newest first
    pub others: Vec<Other>,
}

#[derive(Debug, Serialize)]
pub struct Key {
    pub uuid: String,
    /// "Key 1 (Wall switch)"
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Other {
    pub control: String,
    pub title: String,
    /// What the Miniserver says did it, if it says
    pub by: String,
}

/// How many keys a press cannot find. A press shows in the history of what
/// it switched, and the Miniserver keeps a history for lights, blinds and
/// room controllers only (`with_history`). So a key is silent when it is
/// wired to nothing or only to other things, unless it is shown in the app.
/// What goes through logic may reach something with a history.
pub fn silent(
    doc: &LoxoneDoc,
    names: &HashMap<String, String>,
    with_history: &[String],
) -> Result<usize> {
    let panels = switches::view(doc, None, names)?.panels;
    let keys = panels.iter().flat_map(|p| &p.keys);
    let heard = |k: &switches::Key| {
        names.contains_key(&k.uuid)
            || !k.logic.is_empty()
            || k.acts.iter().any(|a| with_history.contains(&a.target))
    };
    Ok(keys.filter(|k| !heard(k)).count())
}

/// As many other things as a page lists.
const OTHERS: usize = 3;

pub fn resolve(
    doc: &LoxoneDoc,
    names: &HashMap<String, String>,
    signs: &[Sign],
) -> Result<Pressed> {
    let logic = Logic::parse(&doc.to_bytes())?;
    let keys: HashMap<String, String> = (switches::view(doc, None, names)?.panels.into_iter())
        .flat_map(|p| {
            (p.keys.into_iter()).map(move |k| (k.uuid, format!("{} ({})", k.name, p.name)))
        })
        .collect();
    let wires = devices::wires(&logic);
    let mut out = Pressed::default();
    for sign in signs.iter().rev() {
        let key = match &sign.entry {
            // a tile or a block that only passes the key on stands for its key
            Some(e) => (e.trigger_uuid.as_deref())
                .map(|t| devices::key_of(&logic, &wires, t))
                .filter(|k| keys.contains_key(*k)),
            None => Some(sign.control.as_str()).filter(|c| keys.contains_key(*c)),
        };
        match (key, &sign.entry) {
            (Some(k), _) => {
                if !out.keys.iter().any(|have| have.uuid == k) {
                    out.keys.push(Key {
                        uuid: k.to_string(),
                        name: keys[k].clone(),
                    });
                }
            }
            // the app is no key on the wall
            (None, Some(e)) if e.trigger_type != "user" && out.others.len() < OTHERS => {
                let Some(title) = names.get(&sign.control) else {
                    continue;
                };
                if !out.others.iter().any(|o| o.control == sign.control) {
                    out.others.push(Other {
                        control: sign.control.clone(),
                        title: title.clone(),
                        by: e.trigger.clone(),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(out)
}
