//! What still names an object the source removed.
//!
//! Deleting a block in Loxone Config also takes away the rights on it
//! (`<PRM REF=…>` in a user's or group's list), its place in a central
//! block's `rec=` and its place in an alarm's `Objects=` (oracle session
//! 129). A removal from source does the same, so nothing in the config names
//! an object that is not there.
//!
//! A message target is different: Loxone Config keeps what is drawn on a page
//! for it as an object without a target. That sends nothing, so the compile
//! refuses instead.
//!
//! A wire that leads from the object to a block of Loxone Config goes as well.
//! An `InputRef` or `OutputRef` that draws the object on a page stays, as after a deletion in Loxone Config: `Ref=` becomes `RefL=` and the wires at
//! the ref are kept (oracle session 133). [`unassigned_refs`] names those that
//! still carry a wire, for a warning.

use crate::connectors::{central_member_type, message_target_attr};
use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::xml::{Element, Node};
use std::collections::{BTreeMap, BTreeSet};

/// Takes away what names an object the base has and `doc` has not.
pub(crate) fn apply(doc: &mut LoxoneDoc, base: &LoxoneDoc) -> Result<()> {
    let now: BTreeSet<String> = doc.objects().into_iter().map(|o| o.uuid).collect();
    let gone: Vec<_> = base
        .objects()
        .into_iter()
        .filter(|o| !now.contains(&o.uuid))
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    let uuids: BTreeSet<&str> = gone.iter().map(|o| o.uuid.as_str()).collect();
    clean(&mut doc.xml.root, &uuids);
    let ports: BTreeSet<&str> = gone
        .iter()
        .filter_map(|o| base.element_at(&o.path))
        .flat_map(|el| el.child_elements().filter(|c| c.name == "Co"))
        .filter_map(|co| co.attr("U"))
        .collect();
    cut(&mut doc.xml.root, &ports);
    for o in &gone {
        if message_target_attr(&o.block_type).is_none() {
            continue;
        }
        let mut users = Vec::new();
        senders(&doc.xml.root, &o.uuid, &mut users);
        if !users.is_empty() {
            return Err(Error::Compile(format!(
                "the {} {:?} ({}) is removed, but it is still used by {}. \
                 Remove that first, or give it another target.",
                o.block_type,
                o.title.as_deref().unwrap_or_default(),
                o.uuid,
                users.join(", ")
            )));
        }
    }
    Ok(())
}

fn clean(el: &mut Element, gone: &BTreeSet<&str>) {
    let ty = el.attr("Type").unwrap_or("");
    let list = match ty {
        "Alarm" | "SmokeAlarm" => Some("Objects"),
        t if central_member_type(t).is_some() => Some("rec"),
        _ => None,
    };
    if let Some(name) = list
        && let Some(v) = el.attr(name)
        && v.split(',').any(|u| gone.contains(u))
    {
        let kept: Vec<&str> = v.split(',').filter(|u| !gone.contains(u)).collect();
        let kept = kept.join(",");
        // A save writes no empty list.
        if kept.is_empty() {
            el.remove_attr(name);
        } else {
            el.set_attr(name, &kept);
        }
    }
    if matches!(el.attr("Type"), Some("User" | "UserGroup")) {
        drop_rights(el, gone);
    }
    if is_ref(el) {
        unassign(el, gone);
    }
    for n in &mut el.children {
        if let Node::Element(c) = n {
            clean(c, gone);
        }
    }
}

/// Takes away the wires from the ports of removed objects that were drawn in
/// Loxone Config: the teardown knows only those of the source.
pub(super) fn cut(el: &mut Element, ports: &BTreeSet<&str>) {
    let is_cut = |n: &Node| {
        matches!(n, Node::Element(e)
            if e.name == "In" && e.attr("Input").is_some_and(|u| ports.contains(u)))
    };
    if el.name == "Co" && el.children.iter().any(is_cut) {
        el.children.retain(|n| !is_cut(n));
        super::compile::sync_nc(el);
    }
    for n in &mut el.children {
        if let Node::Element(c) = n {
            cut(c, ports);
        }
    }
}

/// Takes the rights on removed objects out of a user's or group's list.
fn drop_rights(el: &mut Element, gone: &BTreeSet<&str>) {
    let is_right = |n: &Node| {
        matches!(n, Node::Element(p)
            if p.name == "PRM" && p.attr("REF").is_some_and(|r| gone.contains(r)))
    };
    let Some(ph) = el.children.iter_mut().find_map(|n| match n {
        Node::Element(e) if e.name == "PH" => Some(e),
        _ => None,
    }) else {
        return;
    };
    if !ph.children.iter().any(is_right) {
        return;
    }
    ph.children.retain(|n| !is_right(n));
    super::access::close_list(el);
}

fn is_ref(el: &Element) -> bool {
    matches!(el.attr("Type"), Some("InputRef" | "OutputRef"))
}

/// Turns the `Ref=` of a ref to a removed object into `RefL=`, in its place. A
/// ref that already has a `RefL=` has the same UUID there.
fn unassign(el: &mut Element, gone: &BTreeSet<&str>) {
    if !el.attr("Ref").is_some_and(|r| gone.contains(r)) {
        return;
    }
    el.remove_attr("RefL");
    if let Some(a) = el.attrs.iter_mut().find(|a| a.name == "Ref") {
        a.name = "RefL".into();
    }
}

/// The refs of `doc` whose object this compile removed and that still have a
/// wire: what they feed has no source any more, or what feeds them no target.
pub fn unassigned_refs(base: &LoxoneDoc, doc: &LoxoneDoc) -> Vec<String> {
    let now: BTreeMap<String, Vec<usize>> = doc
        .objects()
        .into_iter()
        .map(|o| (o.uuid, o.path))
        .collect();
    let mut wired = BTreeSet::new();
    wires(&doc.xml.root, &mut wired);
    let mut out = Vec::new();
    for o in base.objects() {
        let assigned = |d: &LoxoneDoc, path: &[usize]| {
            d.element_at(path)
                .is_some_and(|el| is_ref(el) && el.attr("Ref").is_some())
        };
        if !assigned(base, &o.path) {
            continue;
        }
        let Some(el) = now.get(&o.uuid).and_then(|p| doc.element_at(p)) else {
            continue;
        };
        let has_wire = el.child_elements().filter(|c| c.name == "Co").any(|c| {
            c.child_elements().any(|i| i.name == "In")
                || c.attr("U").is_some_and(|u| wired.contains(u))
        });
        if el.attr("Ref").is_none() && has_wire {
            out.push(shown(el));
        }
    }
    out
}

/// The ports the wires under `el` come from.
fn wires<'a>(el: &'a Element, out: &mut BTreeSet<&'a str>) {
    for c in el.child_elements() {
        if c.name == "In"
            && let Some(u) = c.attr("Input")
        {
            out.insert(u);
        }
        wires(c, out);
    }
}

/// An object in a message: type, name and UUID.
fn shown(c: &Element) -> String {
    format!(
        "{} \"{}\" ({})",
        c.attr("Type").unwrap_or("object"),
        c.attr_decoded("Title").unwrap_or_default(),
        c.attr("U").unwrap_or("")
    )
}

/// Whether a `<LoggerMailer>` of the object `el` itself names `uuid`.
fn message_names(el: &Element, uuid: &str) -> bool {
    el.child_elements().filter(|c| c.name != "C").any(|c| {
        (c.name == "LoggerMailer" && c.attrs.iter().any(|a| a.value == uuid))
            || message_names(c, uuid)
    })
}

/// The objects under `el` that send to the message target `uuid`, for an error
/// message: in an attribute (`Ref=` on what is drawn on a page, `Mailer=` on a
/// sensor that mails its statistics) or in a `<LoggerMailer>`, which a block
/// has in its `<IoData>`.
fn senders(el: &Element, uuid: &str, out: &mut Vec<String>) {
    for c in el.child_elements() {
        let sends = c.name == "C"
            && (c.attrs.iter().any(|a| a.name != "U" && a.value == uuid) || message_names(c, uuid));
        if sends {
            out.push(shown(c));
        }
        senders(c, uuid, out);
    }
}
