//! The Miniserver's custom changes: what the app, the web UI or the API
//! changed at runtime and Loxone Config has not saved into the program file
//! yet (light moods, timer schedules, autopilot rules, ...). The Miniserver
//! keeps them as one LoxCC file per object in `/sys/custom/<UUID>.LoxCC`. A
//! download of the program file does not contain them, and loading an
//! uploaded `sps_new.zip` deletes them (def.log: `Loading sps_new.zip - Remove
//! old custom changes`). Loxone Config merges them in first ("Load from
//! Miniserver"). loxli names them and refuses, except for the ones that belong
//! to the app rather than the program, which [`fold_app_owned`] carries into
//! the upload: the push settings of registered phones, users and groups.
//! Moods, automatic rules, block settings and paired devices belong to the
//! program: [`fold_program`] puts them into the download, as if Loxone Config
//! had saved them.

use loxone_config::LoxoneDoc;
use loxone_config::archive;
use loxone_config::doc::element_serial;
use loxone_config::logic::carries_attr;
use loxone_config::xml::{Element, Node, XmlDocument};
use serde::Serialize;

/// One pending custom change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CustomChange {
    pub uuid: String,
    /// The object's type, if known (`DayTimer`, `LightController2`, ...)
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub block_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The page the object is on in the program file
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The program file has no object with this UUID: created at runtime
    /// (an autopilot rule made in the app, say)
    pub new: bool,
    /// The upload deletes the object too (`removed` in the source): its
    /// custom change goes with it and nothing is lost
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// Objects inside this one that the program file lacks: a device paired
    /// in the app may be in the file of its Air base
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub new_inside: Vec<NewObject>,
}

/// An object the program file lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct NewObject {
    pub uuid: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub block_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl NewObject {
    /// `"Kitchen timer" (DayTimer)`; the UUID when the title is unknown.
    pub fn label(&self) -> String {
        let name = match &self.title {
            Some(t) => format!("\"{t}\""),
            None => self.uuid.clone(),
        };
        match &self.block_type {
            Some(ty) => format!("{name} ({ty})"),
            None => name,
        }
    }
}

impl CustomChange {
    /// `"Kitchen timer" (DayTimer, page "Kitchen")`; the UUID when the title
    /// is unknown.
    pub fn label(&self) -> String {
        let mut s = match &self.title {
            Some(t) => format!("\"{t}\""),
            None => self.uuid.clone(),
        };
        let mut what = Vec::new();
        if let Some(ty) = &self.block_type {
            what.push(ty.clone());
        }
        if let Some(page) = &self.page {
            what.push(format!("page \"{page}\""));
        }
        if self.new {
            what.push("not in the program file".into());
        }
        if self.removed {
            what.push("the upload deletes it too".into());
        }
        if !what.is_empty() {
            s.push_str(&format!(" ({})", what.join(", ")));
        }
        if !self.new_inside.is_empty() {
            let new: Vec<String> = self.new_inside.iter().map(NewObject::label).collect();
            s.push_str(&format!(
                ", with {} that the program file lacks",
                new.join(", ")
            ));
        }
        s
    }
}

/// The objects in `el` that `known` lacks, without what is in them.
fn new_inside(el: &Element, known: &dyn Fn(&str) -> bool, out: &mut Vec<NewObject>) {
    for c in el.child_elements().filter(|c| c.name == "C") {
        match c.attr("U") {
            Some(uuid) if !known(uuid) => out.push(NewObject {
                uuid: uuid.to_string(),
                block_type: c.attr("Type").map(str::to_string),
                title: c.attr_decoded("Title").map(|t| t.into_owned()),
            }),
            _ => new_inside(c, known, out),
        }
    }
}

/// Name the files of `/sys/custom` (file name, LoxCC bytes), looking each
/// object up in the program file `live_xml` when there is one. A file that
/// does not decompress or parse still counts: its name carries the UUID.
pub(crate) fn describe(files: &[(String, Vec<u8>)], live_xml: Option<&[u8]>) -> Vec<CustomChange> {
    let live = live_xml.and_then(|xml| LoxoneDoc::parse(xml).ok());
    let objects = live.as_ref().map(|d| d.objects()).unwrap_or_default();
    files
        .iter()
        .map(|(name, data)| {
            let fragment = archive::decompress_loxcc(data)
                .ok()
                .and_then(|xml| XmlDocument::parse(&xml).ok())
                .map(|doc| doc.root)
                .filter(|root| root.name == "C");
            let uuid = fragment
                .as_ref()
                .and_then(|c| c.attr("U"))
                .map(str::to_string)
                .unwrap_or_else(|| uuid_from_name(name));
            match objects.iter().find(|o| o.uuid.eq_ignore_ascii_case(&uuid)) {
                Some(obj) => CustomChange {
                    uuid,
                    block_type: Some(obj.block_type.clone()),
                    title: obj.title.clone(),
                    page: live.as_ref().and_then(|d| page_of(d, &obj.path)),
                    new: false,
                    removed: false,
                    new_inside: fragment.as_ref().map_or_else(Vec::new, |f| {
                        let known =
                            |uuid: &str| objects.iter().any(|o| o.uuid.eq_ignore_ascii_case(uuid));
                        let mut out = Vec::new();
                        new_inside(f, &known, &mut out);
                        out
                    }),
                },
                None => CustomChange {
                    uuid,
                    block_type: fragment
                        .as_ref()
                        .and_then(|c| c.attr("Type"))
                        .map(str::to_string),
                    title: fragment
                        .as_ref()
                        .and_then(|c| c.attr_decoded("Title"))
                        .map(|t| t.into_owned()),
                    page: None,
                    // Without a program file to look in, nothing is known
                    // to be new.
                    new: live.is_some(),
                    removed: false,
                    new_inside: Vec::new(),
                },
            }
        })
        .collect()
}

/// The `WF=` bit the Miniserver adds to an object the app changed (live,
/// 2026-10-31: a registered phone and its caption, each the program's `WF`
/// plus `0x1000000`; an app-deleted rule carries `0x2000000` instead).
const WF_CHANGED: i64 = 0x0100_0000;
const WF_DELETED: i64 = 0x0200_0000;

/// The caption that holds the registered phones (`CaptionType="28"`,
/// "Push-Benachrichtigungen: Registrierte Geräte").
const CAPTION_PUSH_DEVICES: &str = "28";

/// Carry the app-owned custom changes into `doc` (the compiled program), so
/// loading the upload keeps them. Returns the UUIDs of the files it took over.
///
/// A registered phone's push settings (`PuDe`: `PCfg=`, `pTkn=`): the app
/// writes them, and losing them silently stops the phone's notifications.
///
/// - A `PuDe` change is folded when the program has the phone: all attributes
///   but `V=` are copied over, and `WF=` without the app's mark.
/// - The phones' caption is folded when it differs only by [`WF_CHANGED`] and
///   all its phones are folded.
/// - A new or changed `User` and a changed `UserGroup` are folded whole. The
///   caption of the users is folded when the program has all users in it
///   then. Its copies of them can be older than their own files.
/// - Anything else, a newly registered phone or a deleted user too, stays a
///   custom change.
pub(crate) fn fold_app_owned(doc: &mut LoxoneDoc, files: &[(String, Vec<u8>)]) -> Vec<String> {
    let fragments: Vec<Element> = files
        .iter()
        .filter_map(|(_, data)| {
            let xml = archive::decompress_loxcc(data).ok()?;
            let root = XmlDocument::parse(&xml).ok()?.root;
            (root.name == "C").then_some(root)
        })
        .collect();
    let mut folded = Vec::new();
    // a group needs its users, and the caption too
    let rank = |e: &&Element| match e.attr("Type") {
        Some("User") => 0,
        Some("UserGroup") => 1,
        _ => 2,
    };
    let mut fragments: Vec<&Element> = fragments.iter().collect();
    fragments.sort_by_key(rank);
    for frag in fragments {
        let Some(uuid) = frag.attr("U").map(str::to_string) else {
            continue;
        };
        let ok = match frag.attr("Type") {
            Some("PuDe") => fold_device(doc, frag),
            Some("LoxCaption") if frag.attr("CaptionType") == Some(CAPTION_PUSH_DEVICES) => {
                fold_device_caption(doc, frag)
            }
            Some("User") => fold_user(doc, frag),
            Some("UserGroup") => fold_group(doc, frag),
            Some("UserCaption") => fold_user_caption(doc, frag),
            _ => false,
        };
        if ok {
            folded.push(uuid);
        }
    }
    folded
}

/// The program's element with the UUID of `frag`, if it has the same type.
fn counterpart<'a>(doc: &'a mut LoxoneDoc, frag: &Element) -> Option<&'a mut Element> {
    let uuid = frag.attr("U")?;
    let obj = doc
        .objects()
        .into_iter()
        .find(|o| o.uuid.eq_ignore_ascii_case(uuid))?;
    let el = doc.element_at_mut(&obj.path)?;
    (el.attr("Type") == frag.attr("Type")).then_some(el)
}

/// The app's mark: the fragment's `WF=` has [`WF_CHANGED`] and every bit of
/// the program's. Returns the `WF=` to keep, the fragment's without the mark.
/// Since firmware 17.3 the app also sets `0x40` on a phone (live, 2026-11-28).
fn marked_changed(program: &Element, frag: &Element) -> Option<i64> {
    let wf = |e: &Element| e.attr("WF").map_or(Some(0), |v| v.parse::<i64>().ok());
    let (p, f) = (wf(program)?, wf(frag)?);
    (p & WF_CHANGED == 0 && f & WF_CHANGED != 0 && f & p == p).then_some(f & !WF_CHANGED)
}

/// Attributes the fold does not take from the fragment: `WF=` (see
/// [`marked_changed`]) and `V=`, the format version of the file. Firmware 17.3
/// writes its custom changes as `V="179"` into a program saved as `V="178"`.
fn kept_from_program(name: &str) -> bool {
    name == "WF" || name == "V"
}

fn fold_device(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    if frag.child_elements().next().is_some() {
        return false;
    }
    let Some(el) = counterpart(doc, frag) else {
        return false;
    };
    if el.child_elements().next().is_some() {
        return false;
    }
    let Some(wf) = marked_changed(el, frag) else {
        return false;
    };
    let version = el.attr("V").map(str::to_string);
    el.attrs = frag.attrs.clone();
    match version {
        Some(v) => el.set_attr_raw("V", &v),
        None => {
            el.remove_attr("V");
        }
    }
    if wf == 0 {
        el.remove_attr("WF");
    } else {
        el.set_attr_raw("WF", &wf.to_string());
    }
    true
}

fn fold_device_caption(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    {
        let Some(el) = counterpart(doc, frag) else {
            return false;
        };
        let rest = |e: &Element| -> Vec<(String, String)> {
            e.attrs
                .iter()
                .filter(|a| !kept_from_program(&a.name))
                .map(|a| (a.name.clone(), a.value.clone()))
                .collect()
        };
        if rest(el) != rest(frag) || marked_changed(el, frag).is_none() {
            return false;
        }
    }
    // Every phone in it must fold; the caption itself stays as programmed.
    let mut all = true;
    for dev in frag.child_elements() {
        all &= dev.attr("Type") == Some("PuDe") && fold_device(doc, dev);
    }
    all
}

/// `frag` as the program file has it: in the program's format version, without
/// the app's mark. `None` when the app deleted it.
fn as_program(frag: &Element, version: Option<&str>) -> Option<Element> {
    let wf: i64 = frag.attr("WF").unwrap_or("0").parse().ok()?;
    if wf & WF_DELETED != 0 {
        return None;
    }
    let mut el = frag.clone();
    match version {
        Some(v) => el.set_attr_raw("V", v),
        None => drop(el.remove_attr("V")),
    }
    if frag.attr("WF").is_some() {
        el.set_attr_raw("WF", &(wf & !WF_CHANGED).to_string());
    }
    Some(el)
}

/// Put a whole object of the app in place of the program's.
fn replace(el: &mut Element, frag: &Element, children: &[&str]) -> bool {
    let known = |e: &Element| {
        e.child_elements()
            .all(|c| children.contains(&c.name.as_str()))
    };
    // a file with less in it than the program is not the whole object
    let whole = (el.attrs.iter()).all(|a| frag.attr(&a.name).is_some() || a.name == "UnsP");
    if !whole || !known(el) || !known(frag) {
        return false;
    }
    let Some(new) = as_program(frag, el.attr("V")) else {
        return false;
    };
    if new.attr("WF") != el.attr("WF") {
        return false;
    }
    *el = new;
    true
}

fn fold_user(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    const PARTS: &[&str] = &["HP", "PH"];
    let password = frag.child_elements().find(|c| c.name == "HP");
    if password.and_then(|p| p.attr("H")).unwrap_or("").is_empty() {
        return false;
    }
    if let Some(el) = counterpart(doc, frag) {
        return replace(el, frag, PARTS);
    }
    let objects = doc.objects();
    let uuid = frag.attr("U");
    if objects.iter().any(|o| Some(o.uuid.as_str()) == uuid)
        || !frag
            .child_elements()
            .all(|c| PARTS.contains(&c.name.as_str()))
    {
        return false;
    }
    let mut captions = objects.iter().filter(|o| o.block_type == "UserCaption");
    let (Some(caption), None) = (captions.next(), captions.next()) else {
        return false;
    };
    let Some(caption) = doc.element_at_mut(&caption.path) else {
        return false;
    };
    let Some(new) = as_program(frag, caption.attr("V")) else {
        return false;
    };
    caption.push_child(new);
    true
}

fn has_user(doc: &LoxoneDoc, uuid: &str) -> bool {
    (doc.objects().iter()).any(|o| o.block_type == "User" && o.uuid.eq_ignore_ascii_case(uuid))
}

fn fold_group(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    let mut members = frag.attr("User").unwrap_or("").split(',');
    members.all(|u| u.is_empty() || has_user(doc, u))
        && counterpart(doc, frag).is_some_and(|el| replace(el, frag, &["PH"]))
}

fn fold_user_caption(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    let rest = |e: &Element| -> Vec<(String, String)> {
        e.attrs
            .iter()
            .filter(|a| !kept_from_program(&a.name))
            .map(|a| (a.name.clone(), a.value.clone()))
            .collect()
    };
    let same = counterpart(doc, frag).is_some_and(|el| {
        rest(el) == rest(frag)
            && as_program(frag, None).is_some_and(|f| f.attr("WF") == el.attr("WF"))
    });
    same && frag.child_elements().all(|u| {
        as_program(u, None).is_some() && u.attr("U").is_some_and(|uuid| has_user(doc, uuid))
    })
}

/// Put moods and automatic rules the app changed into `doc`, the program the
/// Miniserver runs. Returns the UUIDs of the files it took over.
///
/// - A `LightController2` gives its moods, when nothing else about it changed.
/// - A changed rule gives its name and what it does. A deleted one
///   ([`WF_DELETED`]) goes. A new one goes below the last rule of the program:
///   without any rule, nobody knows where.
/// - The rules' container is done when all rules in it are.
/// - A device paired in the app goes below its Tree branch or Air base, and a
///   replaced one gets the new serial: see [`fold_paired`], [`fold_replaced`].
/// - Any other block gives the settings the app changed in it: see
///   [`fold_settings`].
pub(crate) fn fold_program(doc: &mut LoxoneDoc, files: &[(String, Vec<u8>)]) -> Vec<String> {
    let mut fragments: Vec<Element> = files
        .iter()
        .filter_map(|(_, data)| {
            let xml = archive::decompress_loxcc(data).ok()?;
            let root = XmlDocument::parse(&xml).ok()?.root;
            (root.name == "C").then_some(root)
        })
        .collect();
    // A new device comes before what changed in it, and the container of the
    // rules after its rules.
    fragments.sort_by_key(|f| match f.attr("Type") {
        Some(t) if PAIRED.iter().any(|(_, parent)| *parent == t) => 0,
        Some("AutoPilot") => 2,
        _ => 1,
    });
    let mut folded = Vec::new();
    for frag in &fragments {
        let ok = match frag.attr("Type") {
            Some("LightController2") => fold_moods(doc, frag),
            Some("AutopilotRule") => fold_rule(doc, frag),
            Some("AutoPilot") => fold_rules(doc, frag),
            Some(t) if paired_below(t).is_some() && !same_serial(doc, frag) => {
                fold_replaced(doc, frag)
            }
            Some(t) if PAIRED.iter().any(|(_, parent)| *parent == t) && fold_paired(doc, frag) => {
                true
            }
            Some(t) if !APP_OWNED.contains(&t) => fold_settings(doc, frag),
            _ => false,
        };
        if ok && let Some(uuid) = frag.attr("U") {
            folded.push(uuid.to_string());
        }
    }
    folded
}

/// The program `xml` with [`fold_program`], and the files that went in.
pub(crate) fn with_program_changes(
    xml: &[u8],
    files: &CustomFiles,
) -> anyhow::Result<(Vec<u8>, CustomFiles)> {
    if files.is_empty() {
        return Ok((xml.to_vec(), Vec::new()));
    }
    let mut doc = LoxoneDoc::parse(xml)?;
    let done = fold_program(&mut doc, files);
    let taken: CustomFiles = files
        .iter()
        .filter(|(name, _)| {
            let uuid = uuid_from_name(name);
            done.iter().any(|d| d.eq_ignore_ascii_case(&uuid))
        })
        .cloned()
        .collect();
    let xml = if taken.is_empty() {
        xml.to_vec()
    } else {
        doc.to_bytes()
    };
    Ok((xml, taken))
}

/// Files of `/sys/custom`: name and LoxCC bytes.
pub(crate) type CustomFiles = Vec<(String, Vec<u8>)>;

/// Whether two elements say the same. Attributes in `but` and children for
/// which `skip` is true do not count.
fn same(a: &Element, b: &Element, but: &[&str], skip: &dyn Fn(&Element) -> bool) -> bool {
    let attrs = |e: &Element| {
        let mut all: Vec<(String, String)> = e
            .attrs
            .iter()
            .filter(|x| !but.contains(&x.name.as_str()))
            .map(|x| {
                let value = e.attr_decoded(&x.name).unwrap_or_default();
                (x.name.clone(), value.into_owned())
            })
            .collect();
        all.sort();
        all
    };
    let children = |e: &Element| -> Vec<Element> {
        e.child_elements().filter(|c| !skip(c)).cloned().collect()
    };
    let (x, y) = (children(a), children(b));
    a.name == b.name
        && attrs(a) == attrs(b)
        && x.len() == y.len()
        && x.iter().zip(&y).all(|(x, y)| same(x, y, &[], &|_| false))
}

/// Bits of `WF=` a light has in a custom change (live, 2026-12-08).
const WF_LIGHT: i64 = 0x60;

fn wf(e: &Element) -> Option<i64> {
    e.attr("WF").map_or(Some(0), |v| v.parse().ok())
}

fn fold_moods(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    const MOODS: &[&str] = &["LightscenesC", "LSConfig"];
    // the Miniserver writes these as time goes by
    const BUSY: &[&str] = &["HCL", "COHist"];
    let Some(el) = counterpart(doc, frag) else {
        return false;
    };
    let flags = wf(el)
        .zip(wf(frag))
        .is_some_and(|(p, f)| f & WF_DELETED == 0 && (p ^ f) & !(WF_CHANGED | WF_LIGHT) == 0);
    let skip = |c: &Element| [MOODS, BUSY].concat().contains(&c.name.as_str());
    if !flags || !same(el, frag, &["WF", "V", "LtE"], &skip) {
        return false;
    }
    let one = |e: &Element, name: &str| e.child_elements().filter(|c| c.name == name).count() == 1;
    if !MOODS.iter().all(|m| one(el, m) && one(frag, m)) {
        return false;
    }
    for old in el.child_elements_mut() {
        if MOODS.contains(&old.name.as_str())
            && let Some(new) = frag.child_elements().find(|c| c.name == old.name)
            && !same(old, new, &[], &|_| false)
        {
            *old = new.clone();
        }
    }
    true
}

fn is_rule_access(c: &Element) -> bool {
    c.name == "TPC"
}

fn fold_rule(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    let (Some(flags), Some(uuid)) = (wf(frag), frag.attr("U")) else {
        return false;
    };
    let objects = doc.objects();
    let known = objects.iter().find(|o| o.uuid.eq_ignore_ascii_case(uuid));
    if flags & WF_DELETED != 0 {
        let Some(o) = known else { return true };
        let (Some((&at, parent)), "AutopilotRule") = (o.path.split_last(), o.block_type.as_str())
        else {
            return false;
        };
        let Some(parent) = doc.element_at_mut(parent) else {
            return false;
        };
        parent.children.remove(at);
        return true;
    }
    const SAYS: &[&str] = &["Title", "APC", "STA"];
    if known.is_some() {
        let Some(el) = counterpart(doc, frag) else {
            return false;
        };
        let place = ["Px", "Py", "Px2", "Py2", "WF", "V"];
        if frag.attr("APC").is_none()
            || !same(el, frag, &[&place[..], SAYS].concat(), &is_rule_access)
        {
            return false;
        }
        for name in SAYS {
            if el.attr_decoded(name) == frag.attr_decoded(name) {
                continue;
            }
            match frag.attr(name) {
                None => drop(el.remove_attr(name)),
                Some(new) if el.attr(name).is_some() => el.set_attr_raw(name, new),
                // after what the rule does
                Some(_) => {
                    let new = frag.attrs.iter().find(|a| a.name == *name);
                    let at = el.attrs.iter().position(|a| a.name == "APC");
                    let at = at.map_or(el.attrs.len(), |i| i + 1);
                    el.attrs.insert(at, new.expect("has it").clone());
                }
            }
        }
        return true;
    }
    let Some(last) = objects.iter().rfind(|o| o.block_type == "AutopilotRule") else {
        return false;
    };
    let Some(above) = doc.element_at(&last.path).cloned() else {
        return false;
    };
    if frag.attr("Px").is_some()
        || frag.attr("ref") != above.attr("ref")
        || frag.attr("APC").is_none()
    {
        return false;
    }
    let Some(mut new) = as_program(frag, above.attr("V")) else {
        return false;
    };
    new.children
        .retain(|c| !matches!(c, Node::Element(e) if is_rule_access(e)));
    let number = |name: &str| above.attr(name).and_then(|v| v.parse::<i64>().ok());
    if let (Some(x), Some(y), Some(x2), Some(y2)) =
        (number("Px"), number("Py"), number("Px2"), number("Py2"))
    {
        let top = y2 + RULE_GAP;
        let at = new.attrs.iter().position(|a| a.name == "Title");
        let at = at.map_or(new.attrs.len(), |i| i + 1);
        let place = [("Px", x), ("Py", top), ("Px2", x2), ("Py2", top + y2 - y)];
        for (at, (name, value)) in (at..).zip(place) {
            let mut attr = Element::new("C");
            attr.set_attr_raw(name, &value.to_string());
            new.attrs.insert(at, attr.attrs.remove(0));
        }
    }
    let Some((&at, parent)) = last.path.split_last() else {
        return false;
    };
    let Some(parent) = doc.element_at_mut(parent) else {
        return false;
    };
    parent.children.insert(at + 1, Node::Element(new));
    true
}

/// Between two rules on a page.
const RULE_GAP: i64 = 168;

fn fold_rules(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    let is_rule = |c: &Element| c.name == "C" && c.attr("Type") == Some("AutopilotRule");
    let alike = counterpart(doc, frag).is_some_and(|el| same(el, frag, &["WF", "V"], &is_rule));
    let objects = doc.objects();
    alike
        && frag.child_elements().filter(|c| is_rule(c)).all(|r| {
            let there = objects.iter().any(|o| Some(o.uuid.as_str()) == r.attr("U"));
            let deleted = wf(r).is_some_and(|f| f & WF_DELETED != 0);
            there != deleted
        })
}

/// The devices a search pairs, each with the element it goes below.
const PAIRED: &[(&str, &str)] = &[("TreeDevice", "LoxCaption"), ("LoxAIRDevice", "LoxAIR")];

/// The type of the element a device of type `device` goes below, `None` for
/// any other type.
fn paired_below(device: &str) -> Option<&'static str> {
    (PAIRED.iter().find(|(d, _)| *d == device)).map(|(_, parent)| *parent)
}

/// What the Miniserver leaves out of its custom changes: `TId=`, which Loxone
/// Config adds to every device when it saves.
const NOT_WRITTEN: &[&str] = &["TId"];

/// Whether the program has the device of `frag` with the same serial. True for
/// a device the program lacks: that is no replacement.
fn same_serial(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    let new = element_serial(frag).map(|s| s.into_owned());
    counterpart(doc, frag).is_none_or(|el| element_serial(el).map(|s| s.into_owned()) == new)
}

/// Whether any device of the program has this serial.
fn has_serial(doc: &LoxoneDoc, serial: &str) -> bool {
    doc.objects().iter().any(|o| {
        (doc.element_at(&o.path).and_then(element_serial))
            .is_some_and(|s| loxone_config::doc::same_serial(&s, serial))
    })
}

/// Only the app's mark is different about `WF=`, and nothing was deleted.
fn only_marked(program: &Element, frag: &Element) -> bool {
    (wf(program).zip(wf(frag)))
        .is_some_and(|(p, f)| f & WF_DELETED == 0 && (p ^ f) & !WF_CHANGED == 0)
}

/// Whether every child of `frag`, but those `skip` is true for, is in the
/// program's element too. The Miniserver leaves out children nobody changed.
fn children_known(el: &Element, frag: &Element, skip: &dyn Fn(&Element) -> bool) -> bool {
    frag.child_elements().filter(|c| !skip(c)).all(|c| {
        el.child_elements().any(|p| {
            only_marked(p, c) && same(p, c, &[&["WF", "V"], NOT_WRITTEN].concat(), &|_| false)
        })
    })
}

/// A new object of the app as Loxone Config saves it (live, 2026-12-23): in
/// the program's format version and without the app's mark, itself and all in
/// it. `None` when something in it is marked as deleted or is in the program.
fn new_object(
    frag: &Element,
    version: Option<&str>,
    known: &dyn Fn(&str) -> bool,
) -> Option<Element> {
    let flags = wf(frag)?;
    if flags & WF_DELETED != 0 || frag.attr("U").is_some_and(known) {
        return None;
    }
    let mut el = frag.clone();
    if let Some(v) = version.filter(|_| frag.attr("V").is_some()) {
        el.set_attr_raw("V", v);
    }
    if frag.attr("WF").is_some() {
        el.set_attr_raw("WF", &(flags & !WF_CHANGED).to_string());
    }
    for child in el.child_elements_mut() {
        *child = new_object(child, version, known)?;
    }
    Some(el)
}

/// Devices paired in the app or with `loxli hw pair`. The Miniserver writes
/// them into the custom change of the element they go below: the caption of a
/// Tree branch, with the new device and none of the others (live, 2026-12-23,
/// firmware 17.3). Loxone Config puts them after the devices that are there.
///
/// Everything else in the file must be the program's. For an Air device the
/// element is its Air base. That follows from the Tree and has no recording.
fn fold_paired(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    let parent = frag.attr("Type").unwrap_or_default().to_string();
    let is_device = |c: &Element| {
        c.name == "C" && c.attr("Type").and_then(paired_below) == Some(parent.as_str())
    };
    let objects: std::collections::HashSet<String> = (doc.objects().into_iter())
        .map(|o| o.uuid.to_ascii_lowercase())
        .collect();
    let known = |uuid: &str| objects.contains(&uuid.to_ascii_lowercase());
    let is_new = |c: &Element| is_device(c) && c.attr("U").is_some_and(|u| !known(u));
    let new: Vec<&Element> = frag.child_elements().filter(|c| is_new(c)).collect();
    let serials_free = new
        .iter()
        .all(|c| element_serial(c).is_some_and(|s| !has_serial(doc, &s)));
    if new.is_empty() || !serials_free {
        return false;
    }
    let Some(el) = counterpart(doc, frag) else {
        return false;
    };
    let but = [&["WF", "V"], NOT_WRITTEN].concat();
    if !only_marked(el, frag)
        || !same(el, frag, &but, &|_| true)
        || !children_known(el, frag, &is_new)
    {
        return false;
    }
    let version = el.attr("V").map(str::to_string);
    let new: Option<Vec<Element>> = new
        .iter()
        .map(|c| new_object(c, version.as_deref(), &known))
        .collect();
    let Some(new) = new else {
        return false;
    };
    for device in new {
        el.push_child(device);
    }
    true
}

/// A device put in the place of another, in the app or with `loxli hw
/// replace`. The Miniserver writes the device with the new serial and without
/// its inputs and outputs (live, 2026-12-23, firmware 17.3). Loxone Config
/// takes the serial and leaves the rest alone: UUIDs, name, room and wires.
///
/// The hardware version may change with the serial. Anything else that differs
/// is a change loxli cannot tell.
fn fold_replaced(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    const NEW: &[&str] = &["Serial", "IP", "HwVersion", "Hw"];
    if !element_serial(frag).is_some_and(|s| !has_serial(doc, &s)) {
        return false;
    }
    let Some(el) = counterpart(doc, frag) else {
        return false;
    };
    let but = [&["WF", "V"], NOT_WRITTEN, NEW].concat();
    if !only_marked(el, frag)
        || !same(el, frag, &but, &|_| true)
        || !children_known(el, frag, &|_| false)
    {
        return false;
    }
    for name in NEW {
        if let Some(new) = frag.attr(name)
            && el.attr(name).is_some_and(|old| old != new)
        {
            el.set_attr_raw(name, new);
        }
    }
    true
}

/// Types that [`fold_app_owned`] carries into the upload instead.
const APP_OWNED: &[&str] = &["PuDe", "LoxCaption", "User", "UserGroup", "UserCaption"];

/// Settings the app changed in a block of the program: attributes, nothing
/// else. An Intercom whose push settings were changed in the app (live,
/// 2026-12-12, firmware 17.3) has `bpv="true"` in its file and is otherwise
/// the program's block, written in the firmware's newer block version.
///
/// - The block must be in the program, with the same `WF=` but for the app's
///   mark, and not deleted.
/// - Attributes the file adds or changes go in, if a compile carries them
///   ([`carries_attr`]): one it does not carry would be lost again. One the
///   file lacks is a change loxli cannot tell. Either way the block stays a
///   custom change.
/// - `V=` and `Nio=` stay as the program has them: the newer version of the
///   block counts more connectors.
/// - The children must be the program's. A connector the program lacks, with
///   nothing wired to it, is the newer block version's (the Intercom's `Vol`).
///   It stays out, as long as `Nio=` grows by exactly those connectors; the
///   Miniserver adds it again when it loads the program.
fn fold_settings(doc: &mut LoxoneDoc, frag: &Element) -> bool {
    const OWN: &[&str] = &["V", "WF", "Nio"];
    let Some(el) = counterpart(doc, frag) else {
        return false;
    };
    let flags = wf(el)
        .zip(wf(frag))
        .is_some_and(|(p, f)| f & WF_DELETED == 0 && (p ^ f) & !WF_CHANGED == 0);
    if !flags || el.attrs.iter().any(|a| frag.attr(&a.name).is_none()) {
        return false;
    }
    let known: Vec<(String, Option<String>)> = el
        .child_elements()
        .map(|c| (c.name.clone(), c.attr("K").map(str::to_string)))
        .collect();
    let added = |c: &Element| {
        c.name == "Co"
            && c.child_elements().next().is_none()
            && !known.contains(&(c.name.clone(), c.attr("K").map(str::to_string)))
    };
    let changed: Vec<&str> = frag
        .attrs
        .iter()
        .map(|a| a.name.as_str())
        .filter(|n| !OWN.contains(n) && el.attr_decoded(n) != frag.attr_decoded(n))
        .collect();
    let block_type = el.attr("Type").unwrap_or_default();
    if changed.iter().any(|n| !carries_attr(block_type, n))
        || !same(el, frag, &[OWN, &changed[..]].concat(), &added)
    {
        return false;
    }
    let count = |e: &Element| e.attr("Nio").map(|v| v.parse::<usize>().ok());
    let more = frag.child_elements().filter(|c| added(c)).count();
    match (count(el), count(frag)) {
        (Some(Some(p)), Some(Some(f))) if p + more == f => {}
        (None, None) if more == 0 => {}
        _ => return false,
    }
    for name in changed {
        let new = frag.attrs.iter().find(|a| a.name == name).expect("has it");
        if el.attr(name).is_some() {
            el.set_attr_raw(name, &new.value);
            continue;
        }
        // after the attribute the file has before it
        let before = frag.attrs.iter().take_while(|a| a.name != name);
        let at = before
            .filter_map(|b| el.attrs.iter().position(|a| a.name == b.name))
            .last()
            .map_or(el.attrs.len(), |i| i + 1);
        el.attrs.insert(at, new.clone());
    }
    true
}

/// `/sys/custom/<UUID>.LoxCC` → `<UUID>`.
fn uuid_from_name(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    match base.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("loxcc") => stem.to_string(),
        _ => base.to_string(),
    }
}

/// The title of the nearest page around the element at `path`.
fn page_of(doc: &LoxoneDoc, path: &[usize]) -> Option<String> {
    (1..path.len()).rev().find_map(|n| {
        let el = doc.element_at(&path[..n])?;
        (el.name == "C" && el.attr("Type") == Some("Page"))
            .then(|| el.attr_decoded("Title").map(|t| t.into_owned()))
            .flatten()
    })
}

/// Before `loxli config upload` / `restore`: list what loading `upload_xml`
/// would delete, on stderr. Best effort — a failed check is reported, not
/// fatal, because these commands already need `--force`.
pub(crate) fn warn_before_upload(cfg: &crate::config::Config, upload_xml: Option<&[u8]>) {
    match loxone_client::ftp::download_custom_changes(&cfg.connection()) {
        Ok(files) if files.is_empty() => {}
        Ok(files) => {
            let changes = describe(&files, upload_xml);
            eprintln!(
                "⚠  The Miniserver holds {} custom change(s) that are not in any program file \
                 (made in the app, the web UI or through the API). Loading the upload deletes them:",
                changes.len()
            );
            for c in &changes {
                eprintln!("     {}", c.label());
            }
            eprintln!(
                "   To keep them, open the project in Loxone Config, load it from the \
                 Miniserver and save it first."
            );
        }
        Err(e) => eprintln!(
            "⚠  Could not check {} for custom changes an upload would delete: {e:#}",
            loxone_client::ftp::CUSTOM_CHANGES_DIR
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIVE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<ControlList>
	<C Type="Document" V="178" U="0f000000-0000-0000-ffff000000000000">
		<C Type="Page" U="0f000000-0000-0001-ffff000000000000" Title="Küche">
			<C Type="DayTimer" U="0f000000-0000-0002-ffff000000000000" Title="Timer &amp; Licht"/>
		</C>
	</C>
</ControlList>
"#;

    fn file(uuid: &str, xml: &str) -> (String, Vec<u8>) {
        (
            format!("{uuid}.LoxCC"),
            archive::compress_loxcc(xml.as_bytes()).unwrap(),
        )
    }

    /// A program with a phone registered for push, inside its caption.
    const WITH_PHONE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<ControlList>
	<C Type="Document" V="178" U="0f000000-0000-0000-ffff000000000000">
		<C Type="LoxCaption" V="178" U="0f000000-0000-0010-ffff000000000000" Title="Push-Benachrichtigungen: Registrierte Geräte" Cl="0,0,0" WF="16384" CaptionType="28" SubType="28">
			<C Type="PuDe" V="178" U="0f000000-0000-0011-ffff000000000000" Title="Registriertes Gerät" Cl="0,0,0" WF="4210688" pTkn="t1" PCfg="-388" Usr="0f000000-0000-0020-ffff000000000000" DevT="samsung SM-S911B" DevOs="android"/>
			<C Type="PuDe" V="178" U="0f000000-0000-0012-ffff000000000000" Title="Registriertes Gerät" Cl="0,0,0" WF="4210688" pTkn="t2" PCfg="-129" Usr="0f000000-0000-0021-ffff000000000000" DevT="Google Pixel 7 Pro" DevOs="android"/>
		</C>
	</C>
</ControlList>
"#;

    /// The phone's custom change as the Miniserver wrote it (live,
    /// 2026-10-31): new `PCfg=`, `WF=` with the app's mark.
    const PHONE_CHANGED: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<C Type="PuDe" V="178" U="0f000000-0000-0011-ffff000000000000" Title="Registriertes Gerät" Cl="0,0,0" WF="20987904" pTkn="t1" PCfg="-385" Usr="0f000000-0000-0020-ffff000000000000" DevT="samsung SM-S911B" DevOs="android"/>
"#;

    /// The caption's custom change: only the changed phone inside.
    const CAPTION_CHANGED: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<C Type="LoxCaption" V="178" U="0f000000-0000-0010-ffff000000000000" Title="Push-Benachrichtigungen: Registrierte Geräte" Cl="0,0,0" WF="16793600" CaptionType="28" SubType="28">
	<C Type="PuDe" V="178" U="0f000000-0000-0011-ffff000000000000" Title="Registriertes Gerät" Cl="0,0,0" WF="20987904" pTkn="t1" PCfg="-385" Usr="0f000000-0000-0020-ffff000000000000" DevT="samsung SM-S911B" DevOs="android"/>
</C>
"#;

    fn fold(xml: &str, files: &[(String, Vec<u8>)]) -> (Vec<String>, String) {
        let mut doc = LoxoneDoc::parse(xml.as_bytes()).unwrap();
        let folded = fold_app_owned(&mut doc, files);
        (folded, String::from_utf8(doc.to_bytes()).unwrap())
    }

    const PROGRAM: &str = r#"<ControlList>
<C Type="Document" V="178" U="0f000000-0000-0000-ffff000000000000">
<C Type="AutoPilot" V="178" U="0f000000-0000-0010-ffff000000000000" WF="20480">
<Co K="Input" U="p"/>
</C>
<C Type="Page" U="0f000000-0000-0001-ffff000000000000">
<C Type="AutopilotRule" V="178" U="0f000000-0000-0011-ffff000000000000" Title="Alt" Px="10" Py="100" Px2="20" Py2="150" WF="16384" APC="{1}" ref="r">
<Co K="On" U="q"/>
</C>
<C Type="LightController2" V="178" U="0f000000-0000-0012-ffff000000000000" Title="Licht" WF="16384">
<Co K="AQ1" U="s"/>
<LightscenesC Num="1">
<LightsceneC Name="Hell" Q1="5"/>
</LightscenesC>
<LSConfig OpM="1"/>
<HCL FROM="1" TO="2"/>
</C>
</C>
</C>
</ControlList>"#;
    const CONTAINER: &str = "0f000000-0000-0010-ffff000000000000";
    const OLD_RULE: &str = "0f000000-0000-0011-ffff000000000000";
    const NEW_RULE: &str = "0f000000-0000-0013-ffff000000000000";
    const LAMP: &str = "0f000000-0000-0012-ffff000000000000";

    /// The program with custom changes, and how many went in.
    fn program(files: &[(String, Vec<u8>)]) -> (String, usize) {
        let mut doc = LoxoneDoc::parse(PROGRAM.as_bytes()).unwrap();
        let n = fold_program(&mut doc, files).len();
        let xml = String::from_utf8(doc.to_bytes()).unwrap();
        (xml.replace('\t', "").trim().to_string(), n)
    }

    fn lamp(wf: i64, co: &str, q: u8) -> (String, Vec<u8>) {
        let xml = format!(
            "<C Type=\"LightController2\" V=\"179\" U=\"{LAMP}\" Title=\"Licht\" WF=\"{wf}\">\r\n\t<Co K=\"AQ1\" U=\"{co}\"/><LightscenesC Num=\"1\"><LightsceneC Name=\"Hell\" Q1=\"{q}\"/></LightscenesC><LSConfig OpM=\"1\"/><HCL FROM=\"7\" TO=\"8\"/></C>"
        );
        file(LAMP, &xml)
    }

    #[test]
    fn moods_of_the_app_go_into_the_program() {
        let (xml, n) = program(&[lamp(16480, "s", 9)]);
        assert_eq!(n, 1);
        assert_eq!(xml, PROGRAM.replace("Q1=\"5\"", "Q1=\"9\""));
        // the same moods
        assert_eq!(program(&[lamp(16480, "s", 5)]), (PROGRAM.into(), 1));
        // deleted, other flags, another connector
        for bad in [
            lamp(16384 | WF_DELETED, "s", 9),
            lamp(16384 | 0x200, "s", 9),
            lamp(16480, "x", 9),
        ] {
            assert_eq!(program(&[bad]), (PROGRAM.into(), 0));
        }
    }

    const DOOR: &str = "0f000000-0000-0030-ffff000000000000";

    /// An Intercom block as the program has it.
    const WITH_DOOR: &str = r#"<ControlList>
<C Type="Document" V="178" U="0f000000-0000-0000-ffff000000000000">
<C Type="Page" U="0f000000-0000-0001-ffff000000000000">
<C Type="Intercom" V="175" U="0f000000-0000-0030-ffff000000000000" Title="Tür" Nio="2" WF="16384" OutName1="Öffner" ans="Gleich da.">
<Co K="Ib" Nc="1" U="d1">
<In Input="w1"/>
</Co>
<Co K="Tp" Def="3" U="d2"/>
<Co K="Q1" U="d3"/>
<IoData Visu="true" Rating="5"/>
</C>
</C>
</C>
</ControlList>"#;

    /// The Intercom's custom change, shaped like the live one (2026-12-12):
    /// `bpv="true"` set in the app, in block version 179 with its new `Vol`.
    fn door_xml(attrs: &str, extra: &str) -> String {
        format!(
            "<C Type=\"Intercom\" V=\"179\" U=\"{DOOR}\" Title=\"Tür\" Nio=\"3\" WF=\"16384\" OutName1=\"Öffner\" {attrs}>\r\n\t<Co K=\"Ib\" Nc=\"1\" U=\"d1\">\r\n\t\t<In Input=\"w1\"/>\r\n\t</Co>\r\n\t<Co K=\"Tp\" Def=\"3\" U=\"d2\"/>\r\n\t<Co K=\"Vol\" Def=\"50\" U=\"d9\"/>\r\n\t<Co K=\"Q1\" U=\"d3\"/>{extra}\r\n\t<IoData Visu=\"true\" Rating=\"5\"/>\r\n</C>"
        )
    }

    const BPV: &str = r#"bpv="true" ans="Gleich da.""#;

    fn with_door(xml: &str) -> (String, usize) {
        let mut doc = LoxoneDoc::parse(WITH_DOOR.as_bytes()).unwrap();
        let n = fold_program(&mut doc, &[file(DOOR, xml)]).len();
        let xml = String::from_utf8(doc.to_bytes()).unwrap();
        (xml.replace('\t', "").trim().to_string(), n)
    }

    #[test]
    fn settings_of_the_app_go_into_the_program() {
        let (xml, n) = with_door(&door_xml(BPV, ""));
        assert_eq!(n, 1);
        assert_eq!(
            xml,
            WITH_DOOR.replace(r#"OutName1="Öffner" "#, r#"OutName1="Öffner" bpv="true" "#)
        );
        // a changed value; nothing changed but the block version
        let (xml, n) = with_door(&door_xml(r#"ans="Bin im Garten.""#, ""));
        assert_eq!(
            (n, xml),
            (1, WITH_DOOR.replace("Gleich da.", "Bin im Garten."))
        );
        let same = with_door(&door_xml(r#"ans="Gleich da.""#, ""));
        assert_eq!(same, (WITH_DOOR.into(), 1));
    }

    /// A Tree branch with one paired device, wired.
    const TREE: &str = r#"<ControlList>
<C Type="Document" V="178" U="0f000000-0000-0000-ffff000000000000">
<C Type="LoxCaption" V="178" U="0f000000-0000-0020-ffff000000000000" Title="Tree Ast" Cl="0,0,0" WF="16384" CaptionType="3" SubType="3">
<C Type="TreeDevice" TId="RgbwDimmerTree" V="178" U="0f000000-0000-0021-ffff000000000000" Title="Dimmer" WF="16384" Serial="B0000001" HwVersion="1" TreeType="32780">
<IoData Pr="room"/>
<C Type="TreeAactor" IName="AQ1" V="178" U="0f000000-0000-0022-ffff000000000000" Title="Dimmer" WF="134234112">
<Co K="I" U="i">
<In Input="wire"/>
</Co>
</C>
</C>
</C>
</C>
</ControlList>"#;
    const BRANCH: &str = "0f000000-0000-0020-ffff000000000000";
    const DIMMER: &str = "0f000000-0000-0021-ffff000000000000";

    /// The branch's custom change after a pairing, as the Miniserver wrote it
    /// (live, 2026-12-23, firmware 17.3): the new device alone.
    const PAIRED_IN: &str = r#"<C Type="LoxCaption" V="179" U="0f000000-0000-0020-ffff000000000000" Title="Tree Ast" Cl="0,0,0" WF="16793600" CaptionType="3" SubType="3">
<C Type="TreeDevice" V="179" U="0f000000-0000-0031-ffff000000000000" Title="Neu" WF="16793600" Serial="B0000002" Installation="Keller" HwVersion="1" TreeType="32780">
<IoData Pr="room"/>
<C Type="Online" V="179" U="0f000000-0000-0032-ffff000000000000" Title="Onlinestatus Neu" Nio="1" WF="16797696" Idx="-1">
<Co K="Q" U="q1"/>
<Display Unit="&lt;v.1&gt;" StateOnly="true"/>
</C>
<C Type="TreeAactor" IName="AQ1" V="179" U="0f000000-0000-0033-ffff000000000000" Title="Neu" WF="151011328">
<Co K="I" U="i1"/>
</C>
</C>
</C>"#;

    /// The dimmer's custom change after a replacement (live, 2026-12-23): the
    /// new serial, no inputs and outputs, and no `TId=`.
    const REPLACED: &str = r#"<C Type="TreeDevice" V="179" U="0f000000-0000-0021-ffff000000000000" Title="Dimmer" WF="16793600" Serial="B0000009" HwVersion="2" TreeType="32780">
<IoData Pr="room"/>
</C>"#;

    /// [`TREE`] with custom changes, and how many went in.
    fn tree(files: &[(String, Vec<u8>)]) -> (String, usize) {
        let mut doc = LoxoneDoc::parse(TREE.as_bytes()).unwrap();
        let n = fold_program(&mut doc, files).len();
        let xml = String::from_utf8(doc.to_bytes()).unwrap();
        (xml.replace(['\t', '\r'], "").trim().to_string(), n)
    }

    #[test]
    fn a_paired_device_goes_below_its_branch() {
        // As Loxone Config 17.3 saved the same change: after the others, in
        // the program's version, without the app's mark on any part of it.
        let device = PAIRED_IN
            .split_once('\n')
            .and_then(|(_, rest)| rest.strip_suffix("</C>"))
            .unwrap()
            .replace("V=\"179\"", "V=\"178\"")
            .replace("WF=\"16793600\"", "WF=\"16384\"")
            .replace("WF=\"16797696\"", "WF=\"20480\"")
            .replace("WF=\"151011328\"", "WF=\"134234112\"");
        let end = TREE.rfind("</C>\n</C>\n</ControlList>").unwrap();
        let want = format!("{}{device}{}", &TREE[..end], &TREE[end..]);
        assert_eq!(tree(&[file(BRANCH, PAIRED_IN)]), (want, 1));
    }

    #[test]
    fn a_replaced_device_gets_the_serial_and_keeps_its_wires() {
        let want = TREE
            .replace("B0000001", "B0000009")
            .replace("HwVersion=\"1\"", "HwVersion=\"2\"");
        assert_eq!(tree(&[file(DIMMER, REPLACED)]), (want, 1));
    }

    #[test]
    fn a_device_paired_and_then_replaced_has_the_new_serial() {
        let second = REPLACED
            .replace(DIMMER, "0f000000-0000-0031-ffff000000000000")
            .replace("Title=\"Dimmer\"", "Title=\"Neu\" Installation=\"Keller\"");
        // the file of the device comes first in the directory
        let (xml, n) = tree(&[
            file("0f000000-0000-0031-ffff000000000000", &second),
            file(BRANCH, PAIRED_IN),
        ]);
        assert_eq!(n, 2, "{xml}");
        assert!(
            xml.contains("B0000009") && !xml.contains("B0000002"),
            "{xml}"
        );
    }

    #[test]
    fn devices_that_do_not_fit_are_not_folded() {
        let untouched = (TREE.to_string(), 0);
        let paired = |from: &str, to: &str| {
            assert!(PAIRED_IN.contains(from), "{from}");
            tree(&[file(BRANCH, &PAIRED_IN.replacen(from, to, 1))])
        };
        // The branch changed too, or is not in the program.
        assert_eq!(paired("Tree Ast", "Garten"), untouched);
        assert_eq!(
            paired(BRANCH, "0f000000-0000-0099-ffff000000000000"),
            untouched
        );
        // The program has a device with this serial.
        assert_eq!(paired("B0000002", "B0000001"), untouched);
        // Something in it was deleted, or it is no device.
        assert_eq!(paired("WF=\"16797696\"", "WF=\"33574912\""), untouched);
        assert_eq!(paired("Type=\"TreeDevice\"", "Type=\"PuDe\""), untouched);
        // A device of the program that changed at the same time.
        let both = REPLACED.replace("Title=\"Dimmer\"", "Title=\"Lampe\"");
        let end = PAIRED_IN.rfind("</C>").unwrap();
        let both = format!("{}{both}</C>", &PAIRED_IN[..end]);
        assert_eq!(tree(&[file(BRANCH, &both)]), untouched);

        // A replacement that changed more than the hardware.
        for (from, to) in [
            ("Title=\"Dimmer\"", "Title=\"Lampe\""),
            ("TreeType=\"32780\"", "TreeType=\"32781\""),
            ("Pr=\"room\"", "Pr=\"other\""),
            ("WF=\"16793600\"", "WF=\"33570816\""),
        ] {
            assert!(REPLACED.contains(from), "{from}");
            let frag = REPLACED.replacen(from, to, 1);
            assert_eq!(tree(&[file(DIMMER, &frag)]), untouched, "{to}");
        }
    }

    #[test]
    fn settings_that_do_not_fit_are_not_folded() {
        let changed = door_xml(BPV, "");
        let bad = [
            // an attribute gone, one a compile does not keep
            door_xml(r#"bpv="true""#, ""),
            door_xml(r#"zz="1" ans="Gleich da.""#, ""),
            // a wired new connector, another child
            door_xml(BPV, "<Co K=\"Lon\" U=\"d8\"><In Input=\"w2\"/></Co>"),
            door_xml(BPV, "<Co K=\"Ib\" U=\"d8\"/>"),
            door_xml(BPV, "<IoData Visu=\"false\"/>"),
            changed.replace(r#"Visu="true""#, r#"Visu="false""#),
            // deleted, other flags
            changed.replace(r#"WF="16384""#, r#"WF="50348032""#),
            changed.replace(r#"WF="16384""#, r#"WF="16896""#),
            // Nio= that does not count the new connector
            changed.replace(r#"Nio="3""#, r#"Nio="4""#),
            // a block of another type
            changed.replace("Intercom", "Gate"),
            // users stay with fold_app_owned
            format!(r#"<C Type="User" U="{DOOR}" Title="Tür"/>"#),
        ];
        for xml in bad {
            assert_eq!(with_door(&xml), (WITH_DOOR.into(), 0), "{xml}");
        }
    }

    #[test]
    fn rules_of_the_app_go_into_the_program() {
        let new = format!(
            "<C Type=\"AutopilotRule\" V=\"179\" U=\"{NEW_RULE}\" Title=\"Neu\" WF=\"16793600\" APC=\"{{2}}\" ref=\"r\"><TPC UL=\"\" GL=\"\"/></C>"
        );
        let container = |rule: &str| {
            file(
                CONTAINER,
                &format!(
                    "<C Type=\"AutoPilot\" V=\"179\" U=\"{CONTAINER}\" WF=\"16797696\"><Co K=\"Input\" U=\"p\"/>{rule}</C>"
                ),
            )
        };
        let (xml, n) = program(&[container(&new), file(NEW_RULE, &new)]);
        assert_eq!(n, 2);
        assert!(
            xml.contains(&format!(
                "V=\"178\" U=\"{NEW_RULE}\" Title=\"Neu\" Px=\"10\" Py=\"318\" Px2=\"20\" Py2=\"368\" WF=\"16384\" APC=\"{{2}}\""
            )),
            "{xml}"
        );
        // the container alone does not count
        assert_eq!(program(&[container(&new)]), (PROGRAM.into(), 0));

        let old = |wf: i64, title: &str, ext: &str| {
            file(
                OLD_RULE,
                &format!(
                    "<C Type=\"AutopilotRule\" V=\"179\" U=\"{OLD_RULE}\" Title=\"{title}\" WF=\"{wf}\" APC=\"{{3}}\" STA=\"1\" ref=\"r\"><Co K=\"On\" U=\"{ext}\"/></C>"
                ),
            )
        };
        let (xml, n) = program(&[old(16793600, "Anders", "q")]);
        assert_eq!(n, 1);
        let want = PROGRAM
            .replace("\"Alt\"", "\"Anders\"")
            .replace("{1}\"", "{3}\" STA=\"1\"");
        assert_eq!(xml, want);
        let (xml, n) = program(&[old(33570816, "Alt", "q")]);
        assert!(n == 1 && !xml.contains(OLD_RULE), "{xml}");
        assert_eq!(
            program(&[old(16793600, "Anders", "x")]),
            (PROGRAM.into(), 0)
        );
    }

    #[test]
    fn a_phones_push_settings_are_folded_into_the_program() {
        let files = [
            file("0f000000-0000-0011-ffff000000000000", PHONE_CHANGED),
            file("0f000000-0000-0010-ffff000000000000", CAPTION_CHANGED),
        ];
        let (folded, out) = fold(WITH_PHONE, &files);
        assert_eq!(
            folded,
            [
                "0f000000-0000-0011-ffff000000000000",
                "0f000000-0000-0010-ffff000000000000"
            ]
        );
        // Exactly the PCfg changed; WF stays the program's, the caption and
        // the other phone stay as they were.
        assert_eq!(
            out,
            WITH_PHONE.replacen(r#"PCfg="-388""#, r#"PCfg="-385""#, 1)
        );
    }

    const WITH_USERS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<ControlList>
	<C Type="Document" V="178" U="0f000000-0000-0000-ffff000000000000">
		<C Type="UserCaption" V="178" U="0f000000-0000-0020-ffff000000000000" Title="Users" WF="16384" UsCf0="">
			<C Type="User" V="178" U="0f000000-0000-0021-ffff000000000000" Title="alice" WF="16384" UsR="-1" LastEdit="1">
				<HP H="aa" Sc="1" S="bb" Alg="1"/>
			</C>
		</C>
		<C Type="UserGroupCaption" V="178" U="0f000000-0000-0030-ffff000000000000" Title="Groups" WF="16384">
			<C Type="UserGroup" V="178" U="0f000000-0000-0031-ffff000000000000" Title="Family" WF="16384" Rights="129" User="0f000000-0000-0021-ffff000000000000" LEd="1">
				<PH NUM="1">
					<PRM REF="x" ACT="3"/>
				</PH>
			</C>
		</C>
	</C>
</ControlList>
"#;

    /// As firmware 17.3 wrote a user made in the app (live, 2026-12-06).
    const NEW_USER: &str = r#"<C Type="User" V="179" U="0f000000-0000-0022-ffff000000000000" Title="bob" WF="16793600" UsR="16416" LastEdit="9">
	<HP H="cc" Sc="3" S="dd" Alg="1"/>
	<PH NUM="1">
		<PRM REF="x" ACT="3"/>
	</PH>
</C>
"#;
    /// With the user as it was before it got a password.
    const USERS_CHANGED: &str = r#"<C Type="UserCaption" V="179" U="0f000000-0000-0020-ffff000000000000" Title="Users" WF="16793600" UsCf0="">
	<C Type="User" V="179" U="0f000000-0000-0022-ffff000000000000" Title="bob" WF="16793600" UsR="32" UnsP="true" LastEdit="8">
		<HP H="" Sc="-1" S="" Alg="1"/>
	</C>
</C>
"#;
    /// Without the app's mark.
    const GROUP_CHANGED: &str = r#"<C Type="UserGroup" V="179" U="0f000000-0000-0031-ffff000000000000" Title="Family" WF="16384" Rights="129" User="0f000000-0000-0021-ffff000000000000,0f000000-0000-0022-ffff000000000000" LEd="9">
	<PH NUM="1">
		<PRM REF="x" ACT="3"/>
	</PH>
</C>
"#;

    #[test]
    fn a_new_user_and_their_groups_are_folded() {
        // in whatever order they come
        let files = [
            file("c", USERS_CHANGED),
            file("g", GROUP_CHANGED),
            file("u", NEW_USER),
        ];
        let (folded, out) = fold(WITH_USERS, &files);
        assert_eq!(folded.len(), 3);
        let want = WITH_USERS
            .replace(
                "\t\t\t</C>\n\t\t</C>\n\t\t<C Type=\"UserGroupCaption\"",
                r#"			</C>
			<C Type="User" V="178" U="0f000000-0000-0022-ffff000000000000" Title="bob" WF="16384" UsR="16416" LastEdit="9">
				<HP H="cc" Sc="3" S="dd" Alg="1"/>
				<PH NUM="1">
					<PRM REF="x" ACT="3"/>
				</PH>
			</C>
		</C>
		<C Type="UserGroupCaption""#,
            )
            .replace(
                r#"0021-ffff000000000000" LEd="1""#,
                r#"0021-ffff000000000000,0f000000-0000-0022-ffff000000000000" LEd="9""#,
            );
        assert_eq!(out, want);
    }

    #[test]
    fn a_changed_user_is_folded() {
        let user = r#"<C Type="User" V="179" U="0f000000-0000-0021-ffff000000000000" Title="alice" WF="16793600" UsR="-1" LastEdit="5">
	<HP H="ee" Sc="1" S="ff" Alg="1"/>
</C>
"#;
        let (folded, out) = fold(WITH_USERS, &[file("u", user)]);
        assert_eq!(folded.len(), 1);
        let want = WITH_USERS
            .replace(r#"H="aa" Sc="1" S="bb""#, r#"H="ee" Sc="1" S="ff""#)
            .replace(r#"LastEdit="1""#, r#"LastEdit="5""#);
        assert_eq!(out, want);
    }

    #[test]
    fn users_that_do_not_fit_are_not_folded() {
        let gone = NEW_USER
            .replace("0022", "0021")
            .replace("16793600", "33570816");
        let partial = NEW_USER
            .replace("0022", "0021")
            .replace(r#" UsR="16416""#, "");
        let no_password = NEW_USER.replace(r#"H="cc""#, r#"H="""#);
        let new_group = GROUP_CHANGED.replace("0031", "0032");
        for xml in [
            gone.as_str(),
            &partial,
            &no_password,
            &new_group,
            // without its user
            GROUP_CHANGED,
            USERS_CHANGED,
        ] {
            let (folded, out) = fold(WITH_USERS, &[file("x", xml)]);
            assert!(folded.is_empty(), "{xml}");
            assert_eq!(out, WITH_USERS);
        }
    }

    #[test]
    fn firmware_17_3_custom_changes_are_folded_too() {
        // Live, 2026-11-28: firmware 17.3 writes the phone as `V="179"` with a
        // new `LCfg=` and `0x40` set besides the app's mark, into a program
        // saved as `V="178"`.
        let phone = PHONE_CHANGED
            .replace(r#"V="178""#, r#"V="179""#)
            .replace(r#"WF="20987904""#, r#"WF="20987968""#)
            .replace(r#"PCfg="-385""#, r#"PCfg="-385" LCfg="1""#);
        let caption = CAPTION_CHANGED
            .replace(r#"V="178""#, r#"V="179""#)
            .replace(r#"WF="20987904""#, r#"WF="20987968""#)
            .replace(r#"PCfg="-385""#, r#"PCfg="-385" LCfg="1""#);
        let files = [
            file("0f000000-0000-0011-ffff000000000000", &phone),
            file("0f000000-0000-0010-ffff000000000000", &caption),
        ];
        let (folded, out) = fold(WITH_PHONE, &files);
        assert_eq!(folded.len(), 2);
        // The program keeps its V; the phone takes LCfg and the 0x40 bit.
        assert_eq!(
            out,
            WITH_PHONE.replacen(
                r#"WF="4210688" pTkn="t1" PCfg="-388""#,
                r#"WF="4210752" pTkn="t1" PCfg="-385" LCfg="1""#,
                1
            )
        );
    }

    #[test]
    fn a_fragment_that_drops_a_program_bit_is_not_folded() {
        let phone = PHONE_CHANGED.replace(r#"WF="20987904""#, r#"WF="16793600""#);
        let (folded, out) = fold(WITH_PHONE, &[file("x", &phone)]);
        assert!(folded.is_empty());
        assert_eq!(out, WITH_PHONE);
    }

    #[test]
    fn only_app_owned_changes_known_to_the_program_are_folded() {
        // A newly registered phone: the program has no place for it yet.
        let new_phone = PHONE_CHANGED.replace("0000-0011", "0000-0013");
        // A phone change without the app's mark.
        let unmarked = PHONE_CHANGED.replace(r#"WF="20987904""#, r#"WF="4210688""#);
        // Something the program owns.
        let timer = r#"<C Type="DayTimer" U="0f000000-0000-0002-ffff000000000000" WF="16793600"/>"#;
        for xml in [new_phone.as_str(), unmarked.as_str(), timer] {
            let files = [file("x", xml)];
            let (folded, out) = fold(WITH_PHONE, &files);
            assert!(folded.is_empty(), "{xml}");
            assert_eq!(out, WITH_PHONE);
        }
        // A caption holding a phone the program lacks is not taken over.
        let caption = CAPTION_CHANGED.replace("0000-0011", "0000-0013");
        let (folded, _) = fold(WITH_PHONE, &[file("c", &caption)]);
        assert!(folded.is_empty());
    }

    #[test]
    fn a_change_to_a_known_object_is_named_from_the_program_file() {
        let files = [file(
            "0f000000-0000-0002-ffff000000000000",
            r#"<?xml version="1.0" encoding="utf-8"?>
<C Type="DayTimer" V="178" U="0f000000-0000-0002-ffff000000000000" Title="Timer &amp; Licht"/>
"#,
        )];
        let changes = describe(&files, Some(LIVE.as_bytes()));
        assert_eq!(
            changes,
            [CustomChange {
                uuid: "0f000000-0000-0002-ffff000000000000".into(),
                block_type: Some("DayTimer".into()),
                title: Some("Timer & Licht".into()),
                page: Some("Küche".into()),
                new: false,
                removed: false,
                new_inside: Vec::new(),
            }]
        );
        assert_eq!(
            changes[0].label(),
            "\"Timer & Licht\" (DayTimer, page \"Küche\")"
        );
    }

    #[test]
    fn an_object_the_program_file_lacks_is_new_and_named_from_the_fragment() {
        let files = [file(
            "0f000000-0000-0009-ffff000000000000",
            r#"<C Type="AutopilotRule" U="0f000000-0000-0009-ffff000000000000" Title="Abends"/>"#,
        )];
        let changes = describe(&files, Some(LIVE.as_bytes()));
        assert!(changes[0].new);
        assert_eq!(
            changes[0].label(),
            "\"Abends\" (AutopilotRule, not in the program file)"
        );
    }

    #[test]
    fn a_file_that_does_not_decompress_still_counts_by_its_name() {
        let files = [(
            "/sys/custom/0f000000-0000-0002-ffff000000000000.LoxCC".to_string(),
            b"garbage".to_vec(),
        )];
        let changes = describe(&files, Some(LIVE.as_bytes()));
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].uuid, "0f000000-0000-0002-ffff000000000000");
        assert_eq!(changes[0].title.as_deref(), Some("Timer & Licht"));

        let unknown = describe(&files, None);
        assert_eq!(unknown[0].label(), "0f000000-0000-0002-ffff000000000000");
    }
}
