//! The tree of an energy flow monitor or a wallbox manager from source.
//!
//! `<monitor>.meters = (…)` and `<manager>.wallboxes = (…)` say which blocks
//! are in the tree, in which order and below which. A tree that says the same
//! already is not written, so the UUIDs, the icons and what else Loxone Config
//! keeps on its nodes stay. A changed one is written by [`crate::trees`], and
//! the blocks that joined or left get what the dialog of Loxone Config gives
//! them: `Rec=`, a wallbox its manager (`WBEM=`), a meter new to a monitor its
//! statistics. No lock state: withdrawing the claim leaves the last written
//! tree in place.

use super::ast::{ArgItem, BindingKind, BlockDecl, Item, Module, TreeClaim};
use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::trees::{self, Around, DEFAULT_FUSE, Shared, Tree, TreeKind, What};
use crate::xml::Element;
use std::collections::{BTreeMap, BTreeSet};

/// Write every claimed tree onto its block in the compiled doc. `uuid_of` maps
/// extern and managed slugs to their object UUIDs.
pub(crate) fn apply(
    doc: &mut LoxoneDoc,
    base: &LoxoneDoc,
    module: &Module,
    uuid_of: &BTreeMap<String, String>,
    machine: [u8; 6],
) -> Result<()> {
    let has_tree = |b: &&BlockDecl| TreeKind::of(&b.block_type).is_some();
    if module.tree_claims().next().is_none() && !module.blocks().any(|b| has_tree(&b)) {
        return Ok(());
    }
    let english = in_english(doc);
    let known = base.index();
    let new: BTreeSet<&str> = module
        .blocks()
        .filter(has_tree)
        .filter_map(|b| uuid_of.get(&b.slug))
        .filter(|u| !known.by_uuid.contains_key(*u))
        .map(String::as_str)
        .collect();
    let objects = doc.objects();
    let place_of: BTreeMap<String, usize> = objects
        .iter()
        .enumerate()
        .map(|(i, o)| (o.uuid.clone(), i))
        .collect();
    let block = |uuid: &str| {
        let o = place_of.get(uuid).map(|i| &objects[*i]);
        o.map(|o| (o.block_type.clone(), o.title.clone().unwrap_or_default()))
            .unwrap_or_default()
    };
    let type_of = |uuid: &str| {
        let o = place_of.get(uuid).map(|i| &objects[*i]);
        o.map(|o| o.block_type.as_str())
    };
    let around = Around {
        block: &block,
        machine,
        english,
    };
    let mut claimed: BTreeMap<&str, &str> = BTreeMap::new();
    let mut changes: Vec<(&str, TreeKind, BTreeSet<String>, BTreeSet<String>)> = Vec::new();
    let mut gone: Vec<(&TreeClaim, Vec<String>)> = Vec::new();
    for c in module.tree_claims() {
        let fail = |m: String| Error::Compile(format!("`{}`: {m}", c.name()));
        let uuid = uuid_of[&c.slug].as_str();
        if let Some(other) = claimed.insert(uuid, &c.slug) {
            return Err(fail(format!(
                "`{other}.{}` claims the tree of the same block ({uuid}). Keep one.",
                c.kind.word()
            )));
        }
        let ty = type_of(uuid).unwrap_or_default();
        if TreeKind::of(ty) != Some(c.kind) {
            return Err(fail(format!(
                "{uuid} is a {ty}, not a {}",
                c.kind.block_type()
            )));
        }
        let want = resolved(&c.tree, c.kind, uuid_of).map_err(fail)?;
        for u in want.blocks() {
            match type_of(u) {
                Some(t) if c.kind.takes(t) => {}
                Some(t) => {
                    return Err(fail(format!(
                        "{u} is a {t}; a {ty} takes {}",
                        c.kind.members()
                    )));
                }
                None => return Err(fail(format!("{u} is not in the config"))),
            }
        }
        check(&want, &type_of).map_err(fail)?;
        let path = &objects[place_of[uuid]].path;
        let el = doc
            .element_at_mut(path)
            .expect("object path from objects()");
        if new.contains(uuid) {
            start(el, &around).map_err(fail)?;
        }
        if trees::read(el, &type_of).as_ref() == Ok(&want) {
            continue;
        }
        let before = trees::named(el);
        gone.push((c, trees::write(el, &want, &around).map_err(fail)?));
        let after = want.blocks().into_iter().map(str::to_string).collect();
        changes.push((uuid, c.kind, before, after));
    }

    for uuid in new.iter().filter(|u| !claimed.contains_key(*u)) {
        let el = doc
            .element_at_mut(&objects[place_of[*uuid]].path)
            .expect("object path from objects()");
        start(el, &around).map_err(Error::Compile)?;
    }

    // What left first: a wallbox may move from one manager to another.
    let place = |u: &str| place_of.get(u).copied().unwrap_or(usize::MAX);
    for (owner, _, before, after) in &changes {
        for u in before.difference(after) {
            if let Some(meter) = super::compile::find_c_mut(&mut doc.xml.root, u) {
                trees::leave(meter, owner);
            }
        }
    }
    let silent = without_statistics(module, uuid_of);
    for (owner, kind, before, after) in &changes {
        for u in after {
            let meter = super::compile::find_c_mut(&mut doc.xml.root, u).expect("checked");
            if *kind == TreeKind::Wallboxes
                && let Some(other) = meter.attr("WBEM").filter(|m| m != owner)
            {
                return Err(Error::Compile(format!(
                    "the wallbox {u} is in the manager {other}. A wallbox belongs to one \
                     manager: take it out of the other one first."
                )));
            }
            trees::join(meter, owner, &place, *kind == TreeKind::Wallboxes);
            if !before.contains(u) && !silent.contains(u.as_str()) {
                crate::statistics::record(meter);
            }
        }
    }
    for (c, ports) in gone {
        if let Some(reader) = read_by(&doc.xml.root, &ports.into_iter().collect()) {
            return Err(Error::Compile(format!(
                "`{}`: \"{reader}\" is wired to the meter for the rest, which goes with \
                 `Rest:`. Remove that wire first.",
                c.name()
            )));
        }
    }
    Ok(())
}

/// The trees without the blocks the compile removed, whose own nodes move up
/// in their place, and the meters without the monitors and managers it removed.
pub(crate) fn drop_removed(doc: &mut LoxoneDoc, base: &LoxoneDoc, machine: [u8; 6]) -> Result<()> {
    let objects = doc.objects();
    let was = base.objects();
    let now: BTreeSet<&str> = objects.iter().map(|o| o.uuid.as_str()).collect();
    let removed: BTreeMap<&str, &str> = was
        .iter()
        .filter(|o| !now.contains(o.uuid.as_str()))
        .map(|o| (o.uuid.as_str(), o.block_type.as_str()))
        .collect();
    let in_trees = |t: &str| {
        TreeKind::Meters.takes(t) || TreeKind::Wallboxes.takes(t) || TreeKind::of(t).is_some()
    };
    if !removed.values().any(|t| in_trees(t)) {
        return Ok(());
    }
    let types: BTreeMap<&str, (&str, &str)> = was
        .iter()
        .chain(&objects)
        .map(|o| {
            let title = o.title.as_deref().unwrap_or_default();
            (o.uuid.as_str(), (o.block_type.as_str(), title))
        })
        .collect();
    let around = Around {
        block: &|u| {
            let (ty, title) = types.get(u).copied().unwrap_or_default();
            (ty.to_string(), title.to_string())
        },
        machine,
        english: in_english(doc),
    };
    for o in &objects {
        let el = doc
            .element_at_mut(&o.path)
            .expect("object path from objects()");
        for owner in trees::owners(el) {
            if removed.contains_key(owner.as_str()) {
                trees::leave(el, &owner);
            }
        }
    }
    let mut ports = BTreeSet::new();
    // Writing one moves the meters inside it, none of which has a tree.
    for o in objects
        .iter()
        .filter(|o| TreeKind::of(&o.block_type).is_some())
    {
        let el = doc
            .element_at_mut(&o.path)
            .expect("object path from objects()");
        let named = trees::named(el);
        if !named.iter().any(|u| removed.contains_key(u.as_str())) {
            continue;
        }
        let type_of = |u: &str| types.get(u).map(|(ty, _)| *ty);
        // A tree nobody can read stays as it is.
        if let Ok(mut tree) = trees::read(el, &type_of) {
            tree.drop_blocks(&|u| removed.contains_key(u));
            ports.extend(trees::write(el, &tree, &around).map_err(Error::Compile)?);
        }
    }
    let ports = ports.iter().map(String::as_str).collect();
    super::gone::cut(&mut doc.xml.root, &ports);
    Ok(())
}

/// What a tree repeats follows the compile: the titles of its blocks, and
/// what the meters for the rests have from their monitor.
pub(crate) fn follow(doc: &mut LoxoneDoc, base: &LoxoneDoc) {
    let was = base.index();
    let old_of = |uuid: &str| base.element_at(was.by_uuid.get(uuid)?);
    let objects = doc.objects();
    let titles: BTreeMap<&str, &str> = objects
        .iter()
        .filter_map(|o| {
            let new = o.title.as_deref()?;
            let old = old_of(&o.uuid)?.attr_decoded("Title");
            (old.as_deref() != Some(new)).then_some((o.uuid.as_str(), new))
        })
        .collect();
    let title = |u: &str| titles.get(u).map(|t| t.to_string());
    for o in &objects {
        if TreeKind::of(&o.block_type).is_none() {
            continue;
        }
        let el = doc
            .element_at_mut(&o.path)
            .expect("object path from objects()");
        if !titles.is_empty() {
            trees::retitle(el, &title);
        }
        let shared = Shared::of(el);
        if old_of(&o.uuid).is_some_and(|e| Shared::of(e) != shared) {
            shared.give_all(el);
        }
    }
}

/// Gives a new block what one that Loxone Config inserts has: the empty tree
/// with its states, a monitor its statistics and the meter for the rest.
fn start(el: &mut Element, around: &Around) -> std::result::Result<(), String> {
    let tree = match TreeKind::of(el.attr("Type").unwrap_or("")) {
        Some(TreeKind::Meters) => {
            trees::record_flow(el);
            Tree {
                rest: Some(String::new()),
                ..Tree::default()
            }
        }
        _ => Tree::default(),
    };
    trees::write(el, &tree, around).map(|_| ())
}

/// The tree with the UUIDs of its blocks, the values of its icons and the
/// fuses it leaves out.
fn resolved(
    tree: &Tree,
    kind: TreeKind,
    uuid_of: &BTreeMap<String, String>,
) -> std::result::Result<Tree, String> {
    fn settle(tree: &mut Tree, kind: TreeKind, limits: bool) -> std::result::Result<(), String> {
        if kind == TreeKind::Wallboxes && limits {
            let fuse = tree.fuse.as_deref().unwrap_or(DEFAULT_FUSE);
            tree.fuse = Some(trees::kw(fuse).ok_or_else(|| format!("`Fuse: {fuse}` is no power"))?);
        }
        if let Some(icon) = &tree.icon {
            tree.icon = crate::icons::value(icon).filter(|v| !v.is_empty());
        }
        for n in &mut tree.nodes {
            settle(&mut n.below, kind, matches!(n.what, What::Group(_)))?;
        }
        Ok(())
    }
    let mut out = tree.clone();
    settle(&mut out, kind, true)?;
    out.visit_blocks(&mut |name| {
        *name = uuid_of[name.as_str()].clone();
        Ok::<_, String>(())
    })?;
    let mut seen = BTreeSet::new();
    match out.blocks().into_iter().find(|u| !seen.insert(*u)) {
        Some(u) => Err(format!("two of the names are the same block ({u})")),
        None => Ok(out),
    }
}

/// What depends on the type of a block: whether it can be the grid or a
/// producer.
pub(super) fn check<'a>(
    tree: &Tree,
    type_of: &impl Fn(&str) -> Option<&'a str>,
) -> std::result::Result<(), String> {
    for n in &tree.nodes {
        if let What::Block(name, flow) = &n.what
            && let Some(word) = flow.word()
            && let Some(ty) = type_of(name)
            && (ty == "Wallbox" || trees::is_storage(ty))
        {
            return Err(format!(
                "`{word} {name}`: a {ty} is never the grid or a producer. Write `{name}`"
            ));
        }
        check(&n.below, type_of)?;
    }
    Ok(())
}

/// The managed blocks and externs whose `Statistics:` the source states: the
/// claim does not switch them on.
fn without_statistics<'a>(
    module: &Module,
    uuid_of: &'a BTreeMap<String, String>,
) -> BTreeSet<&'a str> {
    let stated = |args: &[ArgItem]| {
        args.iter().any(|a| {
            matches!(a, ArgItem::Binding(b)
                if b.port == crate::statistics::SETTING && matches!(b.kind, BindingKind::Param(_)))
        })
    };
    let slugs = module.items.iter().filter_map(|i| match i {
        Item::Block(b) if stated(&b.args) => Some(&b.slug),
        Item::Set(s) if s.target.port == crate::statistics::SETTING => Some(&s.target.slug),
        _ => None,
    });
    slugs
        .filter_map(|s| uuid_of.get(s))
        .map(String::as_str)
        .collect()
}

/// The title of an object with a wire from one of the ports.
fn read_by(of: &Element, ports: &BTreeSet<String>) -> Option<String> {
    let reads = |co: &Element| {
        co.child_elements()
            .any(|i| i.name == "In" && i.attr("Input").is_some_and(|u| ports.contains(u)))
    };
    if of.name == "C" && of.child_elements().any(|c| c.name == "Co" && reads(c)) {
        let title = of.attr_decoded("Title").unwrap_or_default();
        return Some(title.into_owned());
    }
    of.child_elements().find_map(|c| read_by(c, ports))
}

/// Whether an English Loxone Config made the project: what it called the
/// power of the meters, else the moods.
fn in_english(doc: &LoxoneDoc) -> bool {
    fn walk(of: &Element, out: &mut [usize; 2]) {
        match of.attr("PwrN") {
            Some("Power") => out[0] += 1,
            Some("Leistung") => out[1] += 1,
            _ => {}
        }
        of.child_elements().for_each(|c| walk(c, out));
    }
    let mut found = [0, 0];
    walk(&doc.xml.root, &mut found);
    match found {
        [0, 0] => super::moods::in_english(doc),
        [english, german] => english > german,
    }
}
