//! Every block that has settings.

use std::collections::{HashMap, HashSet};

use loxone_config::{LoxoneDoc, form};
use serde::Serialize;

use super::setting_words as words;
use super::{pages, wiring};
use crate::logic::Logic;

/// What a block is to somebody who looks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    /// On a page of the program
    Logic,
    /// A device, or an input or output
    Hardware,
    /// A room or category
    Place,
}

#[derive(Debug, Serialize)]
pub struct Block {
    pub uuid: String,
    pub name: String,
    /// What kind of block it is, in words
    pub kind: String,
    #[serde(rename = "type")]
    pub typ: String,
    pub group: Group,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// What it is on
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Something can be connected to it
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub takes: bool,
    /// It can be connected to something
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gives: bool,
    /// The draft changes it
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
}

/// The names that the app has, without those that the draft changes: the app
/// does not know the new ones yet.
pub fn current(
    names: &HashMap<String, String>,
    was: &LoxoneDoc,
    now: &LoxoneDoc,
) -> HashMap<String, String> {
    let titles: HashMap<String, Option<String>> = (now.objects().into_iter())
        .map(|o| (o.uuid, o.title))
        .collect();
    let mut out = names.clone();
    for o in was.objects() {
        if titles.get(&o.uuid).is_some_and(|t| *t != o.title) {
            out.remove(&o.uuid);
        }
    }
    out
}

/// Types that are no block of their own, or that other pages are about.
pub const OTHER: &[&str] = &[
    "AutopilotRule",
    "Document",
    "Page",
    "InputRef",
    "OutputRef",
    "User",
    "UserGroup",
    "RightGroup",
    "Text",
];

/// `was` is the program without the draft.
pub fn all(
    doc: &LoxoneDoc,
    was: Option<&LoxoneDoc>,
    logic: &Logic,
    names: &HashMap<String, String>,
) -> Vec<Block> {
    let objects = doc.objects();
    let on_page: HashSet<&[usize]> = (objects.iter())
        .filter(|o| o.block_type == "Page")
        .map(|o| o.path.as_slice())
        .collect();
    let names = was.map_or_else(|| names.clone(), |was| current(names, was, doc));
    let now = pages::elements(doc);
    let before = was.map(pages::elements);
    (objects.iter())
        .filter(|o| !OTHER.contains(&o.block_type.as_str()))
        .filter_map(|o| {
            let el = doc.element_at(&o.path)?;
            let group = match o.block_type.as_str() {
                "Place" | "Category" => Group::Place,
                // it says its days, and has a name to change
                "CalendarEntry" => Group::Hardware,
                _ if form::fields(el).is_empty() => return None,
                _ if (1..o.path.len()).any(|n| on_page.contains(&o.path[..n])) => Group::Logic,
                _ => Group::Hardware,
            };
            let block = logic.blocks.get(&o.uuid);
            let (takes, gives) = wiring::sides(&o.block_type, el);
            Some(Block {
                uuid: o.uuid.clone(),
                name: (names.get(&o.uuid))
                    .or(o.title.as_ref())
                    .cloned()
                    .unwrap_or_default(),
                kind: words::kind_name(&o.block_type),
                typ: o.block_type.clone(),
                group,
                room: block.and_then(|b| b.room.clone()),
                device: block.and_then(|b| b.device.clone()),
                takes,
                gives,
                changed: pages::status(&now, before.as_ref(), &o.uuid).is_some(),
            })
        })
        .collect()
}
