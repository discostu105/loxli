//! User groups from source: the group itself, its rights on the Miniserver
//! and the push switch. Who is in a group stays with the Miniserver's
//! user management, as the users do.
//!
//! A group is a `UserGroup` in the "Benutzergruppen" folder. Declaring one
//! (`kids = UserGroup("Kids", Rights: "apps")`) mints it like any object of
//! the object tree (see `periphery`). On a group Loxone Config made, the
//! source sets the same settings (`kids.Rights = "apps"`). A right stands twice in the file: as a
//! bit in `Rights=` (or `Denies=`) and as a `<PRM>` on the `Permission`
//! object of the right. The source sets the bits, and [`apply`] writes the
//! entries that go with them (docs/loxone-format.md).

use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::lock::Lockfile;
use crate::xml::{Element, Node};
use std::collections::{BTreeMap, BTreeSet};

use super::Value;
use super::taxonomy::{find, find_mut, is_c};

/// The block type of a user group.
pub const TYPE: &str = "UserGroup";

/// The two settings that hold a list of rights.
pub const GRANTED: &str = "Rights";
pub const DENIED: &str = "Denies";

/// A right a group can have on the Miniserver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Right {
    /// Its word in the source.
    pub word: &'static str,
    /// Its name in Loxone Config.
    pub label: &'static str,
    /// Its bit in `Rights=` and `Denies=`.
    pub bit: i64,
    /// `PT=` of its `Permission` object.
    kind: &'static str,
}

const fn right(word: &'static str, label: &'static str, bit: i64, kind: &'static str) -> Right {
    Right {
        word,
        label,
        bit,
        kind,
    }
}

/// Every right the table of a group in Loxone Config 17.3 offers, in its
/// order there but for the first two.
pub const RIGHTS: [Right; 11] = [
    right("apps", "Web Interface/Apps", 0x1, "3"),
    right("config", "LOXONE Config", 0x4, "1"),
    right("ftp", "FTP", 0x8, "2"),
    right("operating times", "Operating Times", 0x20, "4"),
    right("scenes", "Automatic Designer and Scenes", 0x40, "5"),
    right("edit interface", "Edit User Interface", 0x80, "6"),
    right("users", "User Management", 0x100, "7"),
    right("update", "Miniserver Update", 0x200, "8"),
    right("own password", "Change Own Passwords", 0x400, "9"),
    right("backup", "Miniserver Backup", 0x800, "10"),
    right("system messages", "System Messages", 0x1000, "11"),
];

/// "LOXONE Config", and the two rights it brings along.
const CONFIG: i64 = 0x4;
const WITH_CONFIG: i64 = 0x200 | 0x800;

/// "User Management", and the right it brings along unless the group denies
/// it.
const USERS: i64 = 0x100;
const WITH_USERS: i64 = 0x400;

/// The bits the source knows.
const KNOWN: i64 = 0x1fed;

/// The order a save writes a group's attributes in.
const ORDER: &[&str] = &[
    "WF",
    GRANTED,
    DENIED,
    "UgType",
    "User",
    "UserGroups",
    "SL",
    "TwSL",
    "LEd",
    "TMR",
];

/// What a setting of a group takes that is a list of rights.
pub fn takes(param: &str) -> Option<&'static str> {
    matches!(param, GRANTED | DENIED).then_some(
        "a list of apps, config, ftp, operating times, scenes, edit interface, users, update, \
         own password, backup and system messages, or \"none\"",
    )
}

/// The bits of a list of rights, with those another one brings along.
pub(crate) fn encode(param: &str, value: &Value) -> std::result::Result<String, String> {
    let expected = || {
        format!(
            "takes {}, not `{value}`",
            takes(GRANTED).unwrap_or_default()
        )
    };
    let Value::Str(list) = value else {
        return Err(expected());
    };
    if list.trim() == "none" {
        return Ok("0".into());
    }
    let mut bits = 0;
    for word in list.split(',').map(str::trim) {
        let Some(r) = RIGHTS.iter().find(|r| r.word == word) else {
            let hint = super::validate::suggest(word, RIGHTS.iter().map(|r| r.word));
            return Err(format!(
                "takes {}. `{word}` is none of them{hint}",
                takes(GRANTED).unwrap_or_default()
            ));
        };
        bits |= r.bit;
    }
    if bits & CONFIG != 0 {
        bits |= WITH_CONFIG;
    }
    if param == GRANTED && bits & USERS != 0 {
        bits |= WITH_USERS;
    }
    Ok(bits.to_string())
}

/// The list of rights for its bits, `None` for all of them (`-1`). What comes
/// along with another right and a bit no right of the table has stay out of it.
pub fn decode(param: &str, stored: &str) -> Option<String> {
    let bits: i64 = stored.parse().ok().filter(|b| *b >= 0)?;
    let mut implied = 0;
    if bits & CONFIG != 0 && bits & WITH_CONFIG == WITH_CONFIG {
        implied |= WITH_CONFIG;
    }
    if param == GRANTED && bits & USERS != 0 {
        implied |= WITH_USERS;
    }
    let words: Vec<&str> = RIGHTS
        .iter()
        .filter(|r| bits & !implied & r.bit != 0)
        .map(|r| r.word)
        .collect();
    Some(match words.is_empty() {
        true => "none".into(),
        false => words.join(", "),
    })
}

/// The rights of the bits by their names in Loxone Config, and a number for
/// what is none of them.
pub(crate) fn describe(stored: &str) -> String {
    let Some(bits) = stored.parse::<i64>().ok().filter(|b| *b >= 0) else {
        return if stored == "-1" { "all" } else { stored }.to_string();
    };
    let mut names: Vec<String> = RIGHTS
        .iter()
        .filter(|r| bits & r.bit != 0)
        .map(|r| r.label.to_string())
        .collect();
    if bits & !KNOWN != 0 {
        names.push(format!("{:#x}", bits & !KNOWN));
    }
    match names.is_empty() {
        true => "none".into(),
        false => names.join(", "),
    }
}

/// A group Loxone Config brings along: Full access and Nobody.
pub fn is_built_in(el: &Element) -> bool {
    !matches!(el.attr("UgType"), None | Some("0")) || el.attr(GRANTED) == Some("-1")
}

fn bits(el: &Element, attr: &str) -> i64 {
    el.attr(attr).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn list<'a>(el: &'a Element, attr: &str) -> impl Iterator<Item = &'a str> {
    let uuids = el.attr(attr).unwrap_or("").split(',');
    uuids.map(str::trim).filter(|u| !u.is_empty())
}

fn title(el: &Element) -> String {
    let title = el.attr_decoded("Title").unwrap_or_default();
    format!("\"{title}\"")
}

/// Every group of the document, by UUID.
fn groups(doc: &LoxoneDoc) -> BTreeMap<String, &Element> {
    doc.objects()
        .into_iter()
        .filter(|o| o.block_type == TYPE)
        .filter_map(|o| Some((o.uuid, doc.element_at(&o.path)?)))
        .collect()
}

/// `PT=` to the UUID of the `Permission` object.
fn permission_objects(doc: &LoxoneDoc) -> BTreeMap<String, String> {
    doc.objects()
        .into_iter()
        .filter(|o| o.block_type == "Permission")
        .filter_map(|o| {
            let kind = doc.element_at(&o.path)?.attr("PT")?.to_string();
            Some((kind, o.uuid))
        })
        .collect()
}

/// The bit of the right each `Permission` object stands for, by its UUID.
pub(crate) fn right_objects(doc: &LoxoneDoc) -> BTreeMap<String, i64> {
    let objects = permission_objects(doc);
    (RIGHTS.iter())
        .filter_map(|r| Some((objects.get(r.kind)?.clone(), r.bit)))
        .collect()
}

/// After the managed objects are rebuilt: what a new group needs besides its
/// own settings, and the entries that go with the rights the source gives or
/// takes. A group the source leaves alone stays as it is, but for the rights
/// it has from a group around it.
pub(crate) fn apply(doc: &mut LoxoneDoc, base: &LoxoneDoc, lock: &Lockfile) -> Result<()> {
    let managed: Vec<(&String, &str)> = lock
        .objects
        .iter()
        .filter(|(_, o)| o.block_type == TYPE)
        .map(|(slug, o)| (slug, o.uuid.as_str()))
        .collect();
    let before: BTreeMap<String, Element> = groups(base)
        .into_iter()
        .map(|(u, el)| (u, el.clone()))
        .collect();
    let now: BTreeSet<String> = groups(doc).into_keys().collect();
    let gone: Vec<&Element> = (before.iter())
        .filter(|(u, _)| !now.contains(*u))
        .map(|(_, el)| el)
        .collect();
    // The groups Loxone Config made, whose settings the source sets or no
    // longer sets.
    let claimed: Vec<String> = (groups(doc).into_iter())
        .filter(|(u, _)| !managed.iter().any(|(_, m)| m == u))
        .filter(|(u, el)| {
            let was = before.get(u);
            [GRANTED, DENIED, "SL", "Desc"]
                .iter()
                .any(|a| was.is_some_and(|w| w.attr(a) != el.attr(a)))
        })
        .map(|(u, _)| u)
        .collect();
    check_gone(doc, &gone)?;
    let mut changed: BTreeSet<String> = (gone.iter())
        .flat_map(|el| list(el, "UserGroups").map(str::to_string))
        .collect();
    for (slug, uuid) in managed {
        let base_el = before.get(uuid);
        if base_el.is_none() {
            finish_new(doc, slug, uuid)?;
        }
        let el = find_mut(&mut doc.xml.root, &|e| is_c(e, uuid)).expect("a managed group");
        if let Some(v) = base_el.and_then(|b| b.attr("V")) {
            el.set_attr_raw("V", v);
        }
        order(el);
        if set_rights(doc, slug, uuid, base_el)? {
            changed.insert(uuid.to_string());
        }
    }
    for uuid in claimed {
        let slug = (lock.externals.iter())
            .find(|(_, e)| e.uuid == uuid)
            .map_or(TYPE, |(slug, _)| slug);
        let el = find_mut(&mut doc.xml.root, &|e| is_c(e, &uuid)).expect("a group");
        order(el);
        if set_rights(doc, slug, &uuid, before.get(&uuid))? {
            changed.insert(uuid);
        }
    }
    hand_down(doc, changed);
    Ok(())
}

/// A removed group must be empty, and in no other.
fn check_gone(doc: &LoxoneDoc, gone: &[&Element]) -> Result<()> {
    for el in gone {
        let name = title(el);
        let users = list(el, "User").count();
        if users > 0 {
            return Err(Error::Compile(format!(
                "the group {name} is removed, but {users} user(s) are in it. Take them out first, \
                 with `loxli user group rm` or in the app."
            )));
        }
        let uuid = el.attr("U").unwrap_or_default();
        if let Some(outer) = outer_group(doc, uuid) {
            return Err(Error::Compile(format!(
                "the group {name} is removed, but it is in the group {}. Take it out in Loxone \
                 Config first.",
                title(outer)
            )));
        }
    }
    Ok(())
}

/// The group that has `uuid` among its groups.
fn outer_group<'a>(doc: &'a LoxoneDoc, uuid: &str) -> Option<&'a Element> {
    groups(doc)
        .into_values()
        .find(|el| list(el, "UserGroups").any(|u| u == uuid))
}

/// The version and the schedule Loxone Config gives a new group. Its title
/// must be free: users and rights name a group by its title.
fn finish_new(doc: &mut LoxoneDoc, slug: &str, uuid: &str) -> Result<()> {
    let all = groups(doc);
    let own = all.get(uuid).and_then(|el| el.attr("Title"));
    if let Some((twin, _)) = (all.iter()).find(|(u, el)| *u != uuid && el.attr("Title") == own) {
        return Err(Error::Compile(format!(
            "`{slug}`: a {TYPE} titled {} already exists ({twin}). Give this one another title, or \
             adopt that one: `loxli logic adopt <cfg> --uuid {twin} --as {slug}`.",
            title(all[twin])
        )));
    }
    let schedule = (all.values())
        .find_map(|el| el.attr("TMR").filter(|t| !t.is_empty()))
        .map(str::to_string);
    let folder = crate::periphery::folder(TYPE).expect("a folder type");
    let version = find(&doc.xml.root, &|e| {
        e.name == "C" && e.attr("Type") == Some(folder)
    })
    .and_then(|f| f.attr("V"))
    .map(str::to_string);
    let el = find_mut(&mut doc.xml.root, &|e| is_c(e, uuid)).expect("a new group");
    if let Some(v) = version {
        el.set_attr_raw("V", &v);
    }
    if let Some(t) = schedule {
        el.set_attr_raw("TMR", &t);
    }
    Ok(())
}

/// The settings the source added go where Loxone Config writes them.
fn order(el: &mut Element) {
    super::taxonomy::order_attrs(el, ORDER, &[GRANTED, DENIED, "SL"]);
}

/// Brings the entries of a group in line with the rights the source set, and
/// says whether it changed any.
fn set_rights(doc: &mut LoxoneDoc, slug: &str, uuid: &str, base: Option<&Element>) -> Result<bool> {
    let el = find(&doc.xml.root, &|e| is_c(e, uuid)).expect("a managed group");
    if base.is_some_and(is_built_in) {
        return Err(Error::Compile(format!(
            "`{slug}`: the group {} comes with Loxone Config and stays there.",
            title(el)
        )));
    }
    let was = |attr| base.map_or(0, |b| bits(b, attr));
    let (mut granted, denied) = (bits(el, GRANTED), bits(el, DENIED));
    if granted & USERS != 0 {
        granted &= !(denied & WITH_USERS);
    }
    if granted & KNOWN == was(GRANTED) & KNOWN && denied & KNOWN == was(DENIED) & KNOWN {
        // a bit the source has no word for, lost with the setting
        write_bits(doc, uuid, GRANTED, granted | was(GRANTED) & !KNOWN);
        write_bits(doc, uuid, DENIED, denied | was(DENIED) & !KNOWN);
        return Ok(false);
    }
    let both: Vec<&str> = (RIGHTS.iter())
        .filter(|r| granted & denied & r.bit != 0)
        .map(|r| r.word)
        .collect();
    if !both.is_empty() {
        let why =
            match granted & CONFIG != 0 && both.iter().all(|w| ["update", "backup"].contains(w)) {
                true => " `config` brings both `update` and `backup` along.",
                false => "",
            };
        return Err(Error::Compile(format!(
            "`{slug}`: {} is in `{GRANTED}` and in `{DENIED}`. Keep it in one of them.{why}",
            both.join(", ")
        )));
    }
    if let Some(outer) = outer_group(doc, uuid) {
        return Err(Error::Compile(format!(
            "`{slug}`: the group {} is in the group {} and has its rights as well. Change its \
             rights in Loxone Config.",
            title(el),
            title(outer)
        )));
    }
    if denied & KNOWN != was(DENIED) & KNOWN && list(el, "UserGroups").next().is_some() {
        return Err(Error::Compile(format!(
            "`{slug}`: the group {} has groups in it. Change what it denies in Loxone Config.",
            title(el)
        )));
    }
    if granted & USERS != 0 {
        granted |= WITH_USERS & !denied;
    }
    let objects = permission_objects(doc);
    let mut plan = Vec::new();
    for r in RIGHTS {
        let want = match (granted & r.bit != 0, denied & r.bit != 0) {
            (true, _) => Some(("3", false)),
            (_, true) => Some(("16", true)),
            _ => None,
        };
        match objects.get(r.kind) {
            Some(object) => plan.push((object.clone(), want)),
            None if want.is_none() => {}
            None => {
                return Err(Error::Compile(format!(
                    "`{slug}`: the config does not know the right `{}`. Save the project once in \
                     Loxone Config.",
                    r.word
                )));
            }
        }
    }
    write_bits(doc, uuid, GRANTED, granted & KNOWN | was(GRANTED) & !KNOWN);
    write_bits(doc, uuid, DENIED, denied & KNOWN | was(DENIED) & !KNOWN);
    let el = find_mut(&mut doc.xml.root, &|e| is_c(e, uuid)).expect("a managed group");
    for (object, want) in plan {
        write_entry(el, &object, want);
    }
    super::access::close_list(el);
    Ok(true)
}

/// `Rights=` or `Denies=`, which a save leaves out at 0.
fn write_bits(doc: &mut LoxoneDoc, uuid: &str, attr: &str, bits: i64) {
    let Some(el) = find_mut(&mut doc.xml.root, &|e| is_c(e, uuid)) else {
        return;
    };
    if bits == 0 {
        el.remove_attr(attr);
        return;
    }
    el.set_attr(attr, &bits.to_string());
    order(el);
}

/// The entry of one right in the group's list: `ACT=`, and `DENY="true"` on a
/// denied one. An entry changes in place, a new one goes last.
fn write_entry(el: &mut Element, object: &str, want: Option<(&str, bool)>) {
    let is_it = |n: &Node| matches!(n, Node::Element(p) if p.name == "PRM" && p.attr("REF") == Some(object));
    let list = el.child_elements_mut().find(|e| e.name == "PH");
    let Some((act, deny)) = want else {
        if let Some(list) = list {
            list.children.retain(|n| !is_it(n));
        }
        return;
    };
    let list = match list {
        Some(list) => list,
        None => {
            el.push_child(Element::new("PH"));
            let last = el.child_elements_mut().last();
            last.expect("the list just added")
        }
    };
    if !list.children.iter().any(is_it) {
        let mut entry = Element::new("PRM");
        entry.set_attr("REF", object);
        list.push_child(entry);
    }
    let entry = list
        .child_elements_mut()
        .find(|p| p.attr("REF") == Some(object));
    let entry = entry.expect("the entry just added");
    entry.set_attr("ACT", act);
    entry.remove_attr("DENY");
    if deny {
        entry.set_attr("DENY", "true");
    }
}

/// A group in another has the rights of that one as well: `Rights=` is what
/// its own entries grant and what the groups around it have.
fn hand_down(doc: &mut LoxoneDoc, changed: BTreeSet<String>) {
    let kinds: BTreeMap<String, i64> = permission_objects(doc)
        .into_iter()
        .filter_map(|(kind, uuid)| Some((uuid, RIGHTS.iter().find(|r| r.kind == kind)?.bit)))
        .collect();
    let all: BTreeMap<String, Element> = groups(doc)
        .into_iter()
        .map(|(u, el)| (u, el.clone()))
        .collect();
    let own = |el: &Element| -> i64 {
        el.child_elements()
            .filter(|e| e.name == "PH")
            .flat_map(|ph| ph.child_elements())
            .filter(|p| p.attr("DENY").is_none() && p.attr("ACT").is_some())
            .filter_map(|p| kinds.get(p.attr("REF")?))
            .fold(0, |sum, bit| sum | bit)
    };
    // Every group around one, however far out.
    let around = |uuid: &str| -> BTreeSet<&String> {
        let mut found = BTreeSet::new();
        let mut open = vec![uuid];
        while let Some(u) = open.pop() {
            for (outer, el) in &all {
                if list(el, "UserGroups").any(|g| g == u) && found.insert(outer) {
                    open.push(outer);
                }
            }
        }
        found
    };
    // The groups inside a changed one, and those a removed one left behind.
    let inside: Vec<&String> = (all.keys())
        .filter(|u| changed.contains(*u) || around(u).iter().any(|o| changed.contains(*o)))
        .collect();
    for uuid in inside {
        let el = &all[uuid];
        if is_built_in(el) {
            continue;
        }
        let outer = around(uuid);
        let from_outside = outer.iter().map(|o| own(&all[*o]));
        let sum = from_outside.fold(own(el), |sum, b| sum | b) & !bits(el, DENIED);
        let sum = sum | bits(el, GRANTED) & !KNOWN;
        if sum != bits(el, GRANTED) {
            write_bits(doc, uuid, GRANTED, sum);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Value {
        Value::Str(s.into())
    }

    #[test]
    fn a_list_of_rights_is_a_sum_of_bits() {
        assert_eq!(RIGHTS.iter().fold(0, |s, r| s | r.bit), KNOWN);
        assert_eq!(encode(GRANTED, &text("none")).unwrap(), "0");
        assert_eq!(
            encode(GRANTED, &text("apps, own password")).unwrap(),
            "1025"
        );
        assert_eq!(decode(GRANTED, "1025").unwrap(), "apps, own password");
        assert_eq!(decode(GRANTED, "0").unwrap(), "none");
        // every group a new project has, and all of them
        assert_eq!(decode(GRANTED, "129").unwrap(), "apps, edit interface");
        assert_eq!(decode(GRANTED, "-1"), None);
        // a right the table does not offer
        assert_eq!(decode(GRANTED, "16385").unwrap(), "apps");
        assert_eq!(describe("16385"), "Web Interface/Apps, 0x4000");
        assert_eq!(
            (describe("0"), describe("-1")),
            ("none".into(), "all".into())
        );
    }

    #[test]
    fn config_brings_backup_and_update_along() {
        let all = (4 | 512 | 2048).to_string();
        assert_eq!(encode(GRANTED, &text("config")).unwrap(), all);
        assert_eq!(encode(GRANTED, &text("backup, config")).unwrap(), all);
        assert_eq!(decode(GRANTED, &all).unwrap(), "config");
        // a file that has it without them says so
        assert_eq!(decode(GRANTED, "2052").unwrap(), "config, backup");
    }

    #[test]
    fn managing_users_brings_the_own_password_along() {
        assert_eq!(encode(GRANTED, &text("users")).unwrap(), "1280");
        assert_eq!(decode(GRANTED, "1280").unwrap(), "users");
        // a group that denies it has the one without the other
        assert_eq!(decode(GRANTED, "256").unwrap(), "users");
        // and denying the one does not deny the other
        assert_eq!(encode(DENIED, &text("users")).unwrap(), "256");
        assert_eq!(decode(DENIED, "1280").unwrap(), "users, own password");
    }

    #[test]
    fn an_unknown_right_names_the_closest() {
        let e = encode(GRANTED, &text("apps, bakup")).unwrap_err();
        assert!(
            e.contains("`bakup` is none of them") && e.contains("backup"),
            "{e}"
        );
        assert!(encode(GRANTED, &Value::Bool(true)).is_err());
        assert!(encode(GRANTED, &text("")).is_err());
    }
}
