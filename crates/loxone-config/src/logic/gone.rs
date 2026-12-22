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

use crate::connectors::{central_member_type, message_target_attr};
use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::xml::{Element, Node};
use std::collections::BTreeSet;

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
    for n in &mut el.children {
        if let Node::Element(c) = n {
            clean(c, gone);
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
            out.push(format!(
                "{} \"{}\" ({})",
                c.attr("Type").unwrap_or("object"),
                c.attr_decoded("Title").unwrap_or_default(),
                c.attr("U").unwrap_or("")
            ));
        }
        senders(c, uuid, out);
    }
}
