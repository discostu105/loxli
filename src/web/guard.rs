//! What an edit may change. An edit of the source is compiled and compared
//! with the program before it: more than was meant is refused.

use std::collections::BTreeSet;

use anyhow::{Result, bail};
use loxone_config::access::{AccessChange, Change, Subject};
use loxone_config::{LoxoneDoc, diff};

use crate::logic::Logic;

/// A connection: from an object, to an object, at that input.
pub type Wire = (String, String, String);

/// What an edit is meant to change.
#[derive(Debug, Default)]
pub struct Meant {
    pub connect: BTreeSet<Wire>,
    pub disconnect: BTreeSet<Wire>,
    /// Settings that may change: the object, and how its key starts
    pub settings: Vec<(String, String)>,
    /// Types of objects that may come or go
    pub objects: &'static [&'static str],
    /// Objects that anything may be connected to or cut off from
    pub wired: BTreeSet<String>,
    /// Objects that may get another name
    pub renamed: BTreeSet<String>,
    /// Objects that may get another room or category
    pub placed: BTreeSet<String>,
    /// Objects that other people may see and use
    pub access: BTreeSet<String>,
    /// Objects that may come or go, with everything on them
    pub free: BTreeSet<String>,
    /// Groups of users whose own rights may change
    pub groups: BTreeSet<String>,
}

fn wires(doc: &LoxoneDoc) -> Result<BTreeSet<Wire>> {
    Ok(Logic::parse(&doc.to_bytes())?
        .connections()
        .into_iter()
        .map(|[from, _, to, key]| (from, to, key))
        .collect())
}

/// It stands for something else on a page, with the same name.
pub fn reference(typ: &str) -> bool {
    typ.starts_with("InputRef") || typ.starts_with("OutputRef")
}

/// An error unless `after` differs from `before` in what was meant.
pub fn only(before: &LoxoneDoc, after: &LoxoneDoc, meant: &Meant) -> Result<()> {
    let title = |uuid: &str| {
        [after, before]
            .iter()
            .flat_map(|d| d.objects())
            .find(|o| o.uuid == uuid)
            .map(|o| o.title.unwrap_or(o.block_type))
            .unwrap_or_else(|| uuid.to_string())
    };
    let refuse = |what: &str| -> Result<()> {
        bail!(
            "This would also change something else: {what}. loxli leaves it as it is. Change it in the source."
        )
    };
    let d = diff::diff(before, after);
    for o in d.added.iter().chain(&d.removed) {
        let plumbing = matches!(o.block_type.as_str(), "InputRef" | "OutputRef");
        let meant = meant.objects.contains(&o.block_type.as_str()) || meant.free.contains(&o.uuid);
        if !plumbing && !meant {
            return refuse(o.title.as_deref().unwrap_or(&o.block_type));
        }
    }
    for r in d.renamed.iter().filter(|r| !reference(&r.block_type)) {
        if !meant.renamed.contains(&r.uuid) {
            return refuse(&format!("the name {}", r.from.as_deref().unwrap_or("")));
        }
    }
    for p in &d.param_changes {
        let ok = meant
            .settings
            .iter()
            .any(|(uuid, key)| *uuid == p.object_uuid && p.port_key.starts_with(key.as_str()));
        if !ok && !reference(&p.block_type) {
            return refuse(&format!("{} of {}", p.port_key, title(&p.object_uuid)));
        }
    }
    if let Some(p) = (d.placements.iter())
        .find(|p| !reference(&p.block_type) && !meant.placed.contains(&p.object_uuid))
    {
        return refuse(&format!("the room of {}", title(&p.object_uuid)));
    }
    let allowed = |a: &AccessChange| match &a.change {
        Change::UiRights {
            added,
            removed,
            changed,
        } => ([added, removed, changed].into_iter().flatten())
            .all(|r| meant.access.contains(&r.on.uuid) || meant.free.contains(&r.on.uuid)),
        _ if a.subject != Subject::Group => false,
        Change::Added | Change::Removed => meant.free.contains(&a.uuid),
        Change::Renamed { .. } => meant.renamed.contains(&a.uuid),
        Change::Property { .. } => meant.groups.contains(&a.uuid) || meant.free.contains(&a.uuid),
        _ => false,
    };
    if d.access.iter().any(|a| !allowed(a)) {
        return refuse("who may do what");
    }
    let (a, b) = (wires(before)?, wires(after)?);
    for (found, wanted) in [
        (b.difference(&a), &meant.connect),
        (a.difference(&b), &meant.disconnect),
    ] {
        let found: BTreeSet<&Wire> = found
            .filter(|w| !meant.wired.contains(&w.1))
            .filter(|w| !meant.free.contains(&w.0) && !meant.free.contains(&w.1))
            .collect();
        if let Some((from, to, _)) = found.iter().find(|w| !wanted.contains(**w)) {
            return refuse(&format!("what {} does to {}", title(from), title(to)));
        }
        if let Some((from, to, _)) = wanted.iter().find(|w| !found.contains(w)) {
            bail!(
                "loxli cannot connect {} and {} like that.",
                title(from),
                title(to)
            );
        }
    }
    Ok(())
}
