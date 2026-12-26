//! Access rights on NFC Code Touch blocks, the recipients of push
//! notifications, and who may see and use an object in the app.
//!
//! A user or group may open a Code Touch when its `<PH>` list has a
//! `<PRM REF="<block>" TIM="<schedule>"/>`: the right is on the block,
//! `TIM=` names the access schedule (a `SwitchingTimer`) that says when.
//! The same `<PRM>` may carry `ACT=`, the right to operate the block in the
//! app; that one is not an access right and stays as it is.
//!
//! An `access <name>` set claimed by a block (`<block>.access = <name>`)
//! owns every `TIM=` on that block, across all users and groups: compiling
//! it grants what the set lists, changes schedules, and revokes what it
//! does not list. Blocks without a claim are not touched. Users, groups
//! and schedules stay with Loxone Config and the app; the set names them by
//! title, and a title that is missing or not unique is an error. Like tiles
//! a claim keeps no lock state: withdrawing it leaves the rights as they
//! are.
//!
//! A `recipients <name>` set claimed by a push notification
//! (`Notification`) does the same for `ACT=`: a user or group with `ACT=`
//! on it gets the message. A new recipient gets `ACT="3"`, the value Loxone
//! Config 17.2 writes. An `ACT=` already there counts whatever its value
//! (older configs have `ACT="1"`) and stays, unless it denies.
//!
//! A `permissions <name>` set claimed by a block, room or category owns the
//! same `ACT=` there, with its value: `3` from everywhere, `1` in the
//! house's network, `2` from outside, `16` with `DENY="true"` denied
//! ([`UiLevel`]). A room's or category's rights are on its permission group
//! (`RGR=`). A `<PRM>` with neither `ACT=` nor `TIM=`, the dialog's *No
//! Access*, gives and takes nothing and stays.
//!
//! The edit is the one Loxone Config makes (docs/loxone-format.md, *Users,
//! groups and access rights*): a new right is a `<PRM REF TIM/>` appended
//! to the list, `NUM=` counts the list, and nothing else of the user or
//! group changes — not even `LastEdit=`. A claim that matches the config
//! writes nothing, so compiling it reproduces the bytes.

use super::ast::{ACCESS_BLOCK_TYPE, AccessDecl, AccessGrant, Module, PrincipalKind, RightKind};
use super::lint::{LintFinding, LintKind};
use crate::access::{AccessModel, UiLevel};
use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::xml::{Attr, Element, Node};
use std::collections::{BTreeMap, BTreeSet};

/// The rights one claim wants on `target`, by principal UUID.
struct Plan {
    /// The block, or the permission group of a room or category.
    target: String,
    right: RightKind,
    want: BTreeMap<String, Want>,
}

/// One right a claim wants.
enum Want {
    /// `TIM=`: the UUID of the access schedule.
    Schedule(String),
    /// `ACT=`, of any value.
    Recipient,
    Level(UiLevel),
}

impl Want {
    /// Whether the entry says so already.
    fn is_met(&self, p: &Element) -> bool {
        match self {
            Want::Schedule(s) => p.attr("TIM") == Some(s),
            // A recipient is a recipient, whatever its `ACT=` says, unless
            // that denies it.
            Want::Recipient => p.attr("ACT").is_some_and(|a| a != UiLevel::Denied.act()),
            Want::Level(l) => p.attr("ACT") == Some(l.act()),
        }
    }

    fn write(&self, p: &mut Element) {
        match self {
            Want::Schedule(s) => set_right(p, "TIM", s),
            Want::Recipient => set_level(p, UiLevel::Both),
            Want::Level(l) => set_level(p, *l),
        }
    }
}

/// The attributes of a `<PRM>` that say a right of this kind.
fn attrs(right: RightKind) -> &'static [&'static str] {
    match right {
        RightKind::Access => &["TIM"],
        RightKind::Recipients | RightKind::Permissions => &["ACT", "DENY"],
    }
}

pub(crate) fn apply(
    doc: &mut LoxoneDoc,
    module: &Module,
    uuid_of: &BTreeMap<String, String>,
) -> Result<()> {
    if module.access_claims().next().is_none() {
        return Ok(());
    }
    let model = AccessModel::read(doc);
    let types: BTreeMap<String, String> = doc
        .objects()
        .into_iter()
        .map(|o| (o.uuid, o.block_type))
        .collect();

    // Resolve everything first: a title that does not resolve writes nothing.
    let mut plans = Vec::new();
    let mut claimed: BTreeMap<(&str, RightKind), &str> = BTreeMap::new();
    for c in module.access_claims() {
        let kw = c.right.keyword();
        let block = uuid_of[&c.slug].as_str();
        if let Some(other) = claimed.insert((block, c.right), &c.slug) {
            return Err(Error::Compile(format!(
                "`{c}` and `{other}.{kw} = …` are the same block ({block}). Keep one.",
            )));
        }
        let ty = types.get(block).map_or("", String::as_str);
        let shown = c.right == RightKind::Permissions && in_the_app(doc, block);
        if !c.right.takes(ty) && !shown {
            return Err(Error::Compile(format!(
                "`{c}`: the block ({block}) is a `{ty}`, not {}",
                c.right.owners()
            )));
        }
        let target = match super::taxonomy::TYPES.contains(&ty) {
            true => super::taxonomy::right_group(doc, block).ok_or_else(|| {
                Error::Compile(format!(
                    "`{c}`: the config has no permission group for `{}` ({block}). Save the \
                     project once in Loxone Config.",
                    c.slug
                ))
            })?,
            false => block.to_string(),
        };
        let set = module
            .access_decls()
            .find(|a| a.right == c.right && a.name == c.set)
            .expect("Module::validate checks the claimed set");
        plans.push(resolve(set, target, &model)?);
    }

    let principals: Vec<(String, Vec<usize>)> = model
        .users
        .iter()
        .map(|u| (u.uuid.clone(), u.path.clone()))
        .chain(
            model
                .groups
                .iter()
                .map(|g| (g.uuid.clone(), g.path.clone())),
        )
        .collect();
    for (uuid, path) in principals {
        let el = doc
            .element_at_mut(&path)
            .expect("path from AccessModel::read");
        rewrite(el, &uuid, &plans)?;
    }
    Ok(())
}

/// Whether the app shows the object: *Use in User Interface* is on.
fn in_the_app(doc: &LoxoneDoc, uuid: &str) -> bool {
    doc.objects()
        .into_iter()
        .find(|o| o.uuid == uuid)
        .and_then(|o| doc.element_at(&o.path))
        .is_some_and(|el| {
            el.child_elements()
                .any(|c| c.name == "IoData" && c.attr("Visu") == Some("true"))
        })
}

fn resolve(a: &AccessDecl, target: String, model: &AccessModel) -> Result<Plan> {
    let ctx = format!("`{} {}`", a.right.keyword(), a.name);
    let mut want = BTreeMap::new();
    for g in a.grants() {
        let (what, candidates): (&str, Vec<(&str, Option<&str>)>) = match g.kind {
            PrincipalKind::User => (
                "user",
                model
                    .users
                    .iter()
                    .map(|u| (u.uuid.as_str(), u.title.as_deref()))
                    .collect(),
            ),
            PrincipalKind::Group => (
                "group",
                model
                    .groups
                    .iter()
                    .map(|g| (g.uuid.as_str(), g.title.as_deref()))
                    .collect(),
            ),
        };
        let principal = by_title(&ctx, what, &g.principal, &candidates)?;
        if a.right == RightKind::Permissions {
            check_built_in(&ctx, g, principal, model)?;
        }
        let value = match (&a.right, &g.schedule) {
            (RightKind::Access, Some(schedule)) => {
                let schedules: Vec<(&str, Option<&str>)> = model
                    .schedules
                    .iter()
                    .map(|s| (s.uuid.as_str(), s.title.as_deref()))
                    .collect();
                Want::Schedule(by_title(&ctx, "access schedule", schedule, &schedules)?.into())
            }
            (RightKind::Recipients, None) => Want::Recipient,
            (RightKind::Permissions, None) => Want::Level(g.level),
            _ => unreachable!("Module::validate checks schedules against the right"),
        };
        want.insert(principal.to_string(), value);
    }
    Ok(Plan {
        target,
        right: a.right,
        want,
    })
}

/// The groups with full access and with none cannot be given a right:
/// Loxone Config does not offer them.
fn check_built_in(ctx: &str, g: &AccessGrant, uuid: &str, model: &AccessModel) -> Result<()> {
    let is = match model.group(uuid).and_then(|g| g.kind.as_deref()) {
        Some("4") => "sees everything anyway",
        Some("3") => "never sees anything",
        _ => return Ok(()),
    };
    Err(Error::Compile(format!(
        "{ctx}: `{g}`: this group {is}. Leave it out."
    )))
}

/// The one object titled `title` among `candidates` (UUID, title).
fn by_title<'a>(
    ctx: &str,
    what: &str,
    title: &str,
    candidates: &[(&'a str, Option<&str>)],
) -> Result<&'a str> {
    let hits: Vec<&str> = candidates
        .iter()
        .filter(|(_, t)| *t == Some(title))
        .map(|(u, _)| *u)
        .collect();
    match hits.as_slice() {
        [one] => Ok(one),
        [] => {
            let hint = super::validate::suggest(title, candidates.iter().filter_map(|(_, t)| *t));
            Err(Error::Compile(format!(
                "{ctx}: no {what} titled \"{title}\" in the config{hint}. Create users and access schedules in Loxone Config or the app, and a group here with `UserGroup(\"…\")`."
            )))
        }
        many => Err(Error::Compile(format!(
            "{ctx}: {} {what}s are titled \"{title}\" ({}). Give them distinct titles in Loxone Config or the app.",
            many.len(),
            many.join(", ")
        ))),
    }
}

/// Bring one user's or group's `<PH>` list in line with the plans.
fn rewrite(el: &mut Element, principal: &str, plans: &[Plan]) -> Result<()> {
    let is_ph = |n: &Node| matches!(n, Node::Element(e) if e.name == "PH");
    let mut changed = false;
    for plan in plans {
        let want = plan.want.get(principal);
        let ph = el.children.iter().position(is_ph);
        let prm = match ph.map(|i| &el.children[i]) {
            Some(Node::Element(ph)) => {
                let hits: Vec<usize> = ph
                    .children
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| {
                        matches!(n, Node::Element(p)
                            if p.name == "PRM" && p.attr("REF") == Some(plan.target.as_str()))
                    })
                    .map(|(i, _)| i)
                    .collect();
                if hits.len() > 1 {
                    return Err(Error::Compile(format!(
                        "{} \"{}\" ({principal}) lists {} rights on the block {}, but Loxone Config writes one. Fix it in Loxone Config before declaring its rights.",
                        el.attr("Type").unwrap_or("object"),
                        el.attr_decoded("Title").unwrap_or_default(),
                        hits.len(),
                        plan.target
                    )));
                }
                hits.first().copied()
            }
            _ => None,
        };
        match (prm, want) {
            (Some(i), want) => {
                let ph = element(&mut el.children[ph.unwrap()]);
                let p = element(&mut ph.children[i]);
                let owned = attrs(plan.right);
                match want {
                    Some(want) if want.is_met(p) => continue,
                    Some(want) => want.write(p),
                    None if owned.iter().all(|a| p.attr(a).is_none()) => continue,
                    None => {
                        for a in owned {
                            p.remove_attr(a);
                        }
                        // Nothing but the reference left: the right is gone.
                        if p.attrs.iter().all(|a| a.name == "REF") {
                            ph.children.remove(i);
                        }
                    }
                }
                changed = true;
            }
            (None, Some(want)) => {
                let ph = match ph {
                    Some(i) => i,
                    None => {
                        el.push_child(Element::new("PH"));
                        el.children.len() - 1
                    }
                };
                let ph = element(&mut el.children[ph]);
                let mut p = Element::new("PRM");
                p.set_attr("REF", &plan.target);
                want.write(&mut p);
                ph.push_child(p);
                changed = true;
            }
            (None, None) => {}
        }
    }
    if changed {
        close_list(el);
    }
    Ok(())
}

/// A user's or group's `<PH>` list after an edit: `NUM=` counts it, and an
/// empty one goes, because Loxone Config writes none
/// (docs/loxone-format.md).
pub(super) fn close_list(el: &mut Element) {
    let Some(ph) = el
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if e.name == "PH"))
    else {
        return;
    };
    let count = element(&mut el.children[ph])
        .child_elements()
        .filter(|e| e.name == "PRM")
        .count();
    if count == 0 {
        el.children.remove(ph);
        if el.child_elements().next().is_none() {
            el.children.clear();
            el.self_closing = true;
        }
    } else {
        element(&mut el.children[ph]).set_attr("NUM", &count.to_string());
    }
}

fn element(n: &mut Node) -> &mut Element {
    match n {
        Node::Element(e) => e,
        Node::Text(_) => unreachable!("positions come from element matches"),
    }
}

/// `ACT=`, and the `DENY=` that goes with a denial.
fn set_level(p: &mut Element, level: UiLevel) {
    p.remove_attr("DENY");
    set_right(p, "ACT", level.act());
    if level == UiLevel::Denied {
        p.set_attr("DENY", "true");
    }
}

/// `attr` in the order Loxone Config writes (`REF TIM ACT DENY`): `TIM=`
/// right after `REF=`, the others last.
fn set_right(p: &mut Element, attr: &str, value: &str) {
    if p.attr(attr).is_some() || attr == "ACT" {
        p.set_attr(attr, value);
        return;
    }
    let at = p
        .attrs
        .iter()
        .position(|a| a.name == "REF")
        .map_or(0, |i| i + 1);
    p.attrs.insert(
        at,
        Attr {
            name: attr.into(),
            value: crate::xml::escape(value).into_owned(),
        },
    );
}

/// Users with an NFC tag or an access code but no access right on any NFC
/// Code Touch — not their own, not through a group: the tag opens nothing.
/// Full access (`UgType=4`) does not count: it gives every right except
/// access (live-verified, docs/loxone-format.md).
pub fn lint_access(doc: &LoxoneDoc) -> Vec<LintFinding> {
    let model = AccessModel::read(doc);
    let code_touches: BTreeSet<String> = doc
        .objects()
        .into_iter()
        .filter(|o| o.block_type == ACCESS_BLOCK_TYPE)
        .map(|o| o.uuid)
        .collect();
    if code_touches.is_empty() {
        return Vec::new();
    }
    let with_access: BTreeSet<&str> = model
        .access_rights()
        .iter()
        .filter(|r| code_touches.contains(r.target))
        .map(|r| r.principal)
        .collect();
    model
        .users
        .iter()
        .filter(|u| u.has_tags_or_codes())
        .filter(|u| {
            !with_access.contains(u.uuid.as_str())
                && !model
                    .groups_of_transitive(&u.uuid)
                    .iter()
                    .any(|g| with_access.contains(g.uuid.as_str()))
        })
        .map(|u| {
            let mut has = Vec::new();
            if !u.nfc_tags.is_empty() {
                has.push("an NFC tag");
            }
            if !u.codes.is_empty() {
                has.push("an access code");
            }
            LintFinding {
                kind: LintKind::NoAccessRight,
                slug: u.title.clone().unwrap_or_else(|| u.uuid.clone()),
                detail: format!(
                    "user with {} has no access right on any NFC Code Touch, so the tag or code opens nothing. Grant one in an `access` set the Code Touch claims, or in the app.",
                    has.join(" and ")
                ),
            }
        })
        .collect()
}
