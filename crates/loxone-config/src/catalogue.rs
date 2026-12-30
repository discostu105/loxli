//! `LoxAPP3.json`, the app catalogue: the structure the app reads. Loxone
//! Config writes it into the program ZIP next to `sps0.LoxCC` when it saves
//! to the Miniserver; the Miniserver serves it as `/data/LoxApp3.json` as it
//! is and does not rebuild it (#155).
//!
//! [`update`] carries what a compile changes about the app's controls into
//! the catalogue of the config it compiled against: the name, room,
//! category and favourite flag of the controls it lists, the controls the
//! compile deletes or hides, and new entries for the block types whose
//! entries are known (switches, inputs and info displays, jalousies, central
//! blocks, meters: [`KNOWN`]). The rules and their evidence are in
//! docs/loxone-format.md (*LoxAPP3.json*).
//! What it cannot carry over it names, so that a save from Loxone Config
//! can.
//!
//! The file is edited as text: the rest of it stays byte for byte as Loxone
//! Config wrote it (its number formatting, its key order).

use crate::doc::LoxoneDoc;
use crate::xml::Element;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use texts::Lang;

mod blocks;
mod texts;

/// The file name in the program ZIP.
pub const MEMBER: &str = "LoxAPP3.json";

const BOM: &str = "\u{feff}";

/// A control whose entry the compile changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub uuid: String,
    /// The control's name in the app (for one the catalogue does not list
    /// yet: the name it gets)
    pub name: String,
    /// What changes, e.g. `renamed "A" → "B"`
    pub what: String,
}

/// The catalogue after [`update`].
#[derive(Debug, Clone)]
pub struct Update {
    /// The new file (unchanged when nothing applied).
    pub text: String,
    /// What the new file carries over.
    pub applied: Vec<Change>,
    /// What it does not: these entries stay as they were until Loxone
    /// Config saves the project.
    pub left: Vec<Change>,
}

/// Carry the app-visible changes from `live` to `compiled` into
/// `catalogue`, the catalogue of `live`. When anything applies,
/// `lastModified` becomes `last_modified` (`YYYY-MM-DD HH:MM:SS`, the
/// Miniserver's local time, as Loxone Config writes it): the app reloads
/// the structure when it changes.
pub fn update(
    catalogue: &str,
    live: &LoxoneDoc,
    compiled: &LoxoneDoc,
    last_modified: &str,
) -> Result<Update, String> {
    let mut out = update_once(catalogue, live, compiled, last_modified)?;
    let referred = |c: &Change| c.what.ends_with(REFERRED);
    if out.applied.is_empty() || !out.left.iter().any(referred) {
        return Ok(out);
    }
    // A list rewritten in this update (a central block's members) may
    // have been the last to name a deleted control.
    let again = update_once(&out.text, compiled, compiled, last_modified)?;
    let gone: BTreeSet<&str> = again.applied.iter().map(|c| c.uuid.as_str()).collect();
    out.left
        .retain(|c| !(referred(c) && gone.contains(c.uuid.as_str())));
    out.applied.extend(again.applied);
    out.text = again.text;
    Ok(out)
}

/// Why the app does not list a shown control of a known type: it has no room
/// or no category.
fn missing_place(el: &Element) -> Option<&'static str> {
    let ty = el.attr("Type")?;
    if !KNOWN.contains(&ty) || ty == "VirtualIn" {
        return None;
    }
    let v = view(el);
    match (v.room.is_some(), v.cat.is_some()) {
        (true, true) => None,
        (true, false) => Some("not in the app: it needs a category"),
        (false, true) => Some("not in the app: it needs a room"),
        (false, false) => Some("not in the app: it needs a room and a category"),
    }
}

/// The controls `now` adds or changes that the app will not list, because they
/// have no room or no category. Known without a catalogue, so before a push.
pub fn unplaced(was: &LoxoneDoc, now: &LoxoneDoc) -> Vec<Change> {
    let (was, now) = (Objects::of(was), Objects::of(now));
    (now.shown_in_order.iter())
        .filter_map(|(uuid, el)| {
            let what = missing_place(el)?;
            if let Some(old) = was.shown(uuid) {
                // Loxone Config lists meters and wallboxes without them.
                let ty = el.attr("Type").unwrap_or("");
                if old == *el || ty.starts_with("Meter") || ty.starts_with("Wallbox") {
                    return None;
                }
            }
            Some(Change {
                uuid: uuid.clone(),
                name: view(el).name,
                what: what.to_string(),
            })
        })
        .collect()
}

/// What another entry of the catalogue keeps from being deleted.
const REFERRED: &str = "other entries refer to it";

fn update_once(
    catalogue: &str,
    live: &LoxoneDoc,
    compiled: &LoxoneDoc,
    last_modified: &str,
) -> Result<Update, String> {
    let body = catalogue.strip_prefix(BOM).unwrap_or(catalogue);
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("{MEMBER} is not valid JSON: {e}"))?;
    let (top, _) = object(body, skip_ws(body, 0))?;
    let controls_member = top
        .iter()
        .find(|m| m.key == "controls")
        .ok_or_else(|| format!("{MEMBER} has no controls"))?;
    let (entries, controls_close) = object(body, controls_member.value.start)?;
    // Lowercase UUID → name.
    let keys_of = |section: &str| -> BTreeMap<String, String> {
        root.get(section)
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .map(|(k, v)| {
                        let name = v["name"].as_str().unwrap_or("").to_string();
                        (plain(k).to_ascii_lowercase(), name)
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let (mut rooms, mut cats) = (keys_of("rooms"), keys_of("cats"));
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut applied = Vec::new();
    let mut left = Vec::new();
    // Rooms and categories first: a control moved into a new room is
    // carried over once the room is listed.
    for (section, ty, names) in [
        ("rooms", "Place", &mut rooms),
        ("cats", "Category", &mut cats),
    ] {
        let mut out = Out {
            edits: &mut edits,
            applied: &mut applied,
            left: &mut left,
        };
        for (uuid, name) in taxonomy(body, &top, section, ty, live, compiled, &mut out)? {
            names.insert(uuid, name);
        }
    }

    let lang = Lang::of(root["msInfo"]["languageCode"].as_str());
    let (mut was, mut now) = (Objects::of(live), Objects::of(compiled));
    (was.lang, now.lang) = (lang, lang);
    let mut listed = BTreeSet::new();
    let mut removed = BTreeSet::new();

    let action = |entry: &Member| {
        let uuid = root["controls"][&entry.key].get("uuidAction")?;
        Some(uuid.as_str()?.to_ascii_lowercase())
    };
    // Deleted or hidden by the compile. In neither config: an earlier push
    // deleted the object and left the entry, because another one named it.
    let goes = |uuid: &str| {
        now.shown(uuid).is_none()
            && (was.shown(uuid).is_some()
                || !was.by_uuid.contains_key(uuid) && !now.by_uuid.contains_key(uuid))
    };
    // An entry that names the control and stays (a central block's list,
    // say) would dangle.
    let mut unnamed: BTreeMap<usize, String> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| action(e).filter(|u| goes(u)).map(|u| (i, u)))
        .collect();
    loop {
        let mut stays = String::new();
        let mut at = 0;
        for i in unnamed.keys() {
            stays.push_str(&body[at..entries[*i].span.start]);
            at = entries[*i].span.end;
        }
        stays.push_str(&body[at..]);
        stays.make_ascii_lowercase();
        let before = unnamed.len();
        unnamed.retain(|_, uuid| !stays.contains(uuid.as_str()));
        if unnamed.len() == before {
            break;
        }
    }

    // The entries of the controls the catalogue lists.
    for (idx, entry) in entries.iter().enumerate() {
        let value = &root["controls"][&entry.key];
        let Some(uuid) = action(entry) else {
            continue;
        };
        listed.insert(uuid.clone());
        let app_name = value["name"].as_str().unwrap_or("").to_string();
        let change = |what: String| Change {
            uuid: uuid.clone(),
            name: app_name.clone(),
            what,
        };
        let shown = now.shown(&uuid);
        if shown.is_none() {
            let what = if now.by_uuid.contains_key(&uuid) {
                "hidden from the app"
            } else {
                "deleted"
            };
            if !goes(&uuid) {
                // Not the compile's doing.
                continue;
            }
            if unnamed.contains_key(&idx) {
                removed.insert(idx);
                applied.push(change(what.to_string()));
            } else {
                left.push(change(format!("{what}: {REFERRED}")));
            }
            continue;
        }
        let (Some(new), Some(old)) = (shown.map(view), was.shown(&uuid).map(view)) else {
            // Shown now, not before: listed already, nothing to add.
            continue;
        };
        let (fields, _) = object(body, entry.value.start)?;
        let field = |k: &str| fields.iter().find(|m| m.key == k);
        // A room or category by its name in the catalogue.
        let text = |v: &Option<String>, names: &BTreeMap<String, String>| match v {
            None => "none".to_string(),
            Some(v) => format!(
                "\"{}\"",
                names.get(v).filter(|n| !n.is_empty()).unwrap_or(v)
            ),
        };
        if new.name != old.name
            && let Some(m) = field("name")
        {
            edits.push((m.value.clone(), json_str(&new.name)));
            applied.push(change(format!(
                "renamed \"{}\" → \"{}\"",
                old.name, new.name
            )));
        }
        for (key, attr, set, from, to) in [
            ("room", "room", &rooms, &old.room, &new.room),
            ("cat", "category", &cats, &old.cat, &new.cat),
        ] {
            if from == to {
                continue;
            }
            let what = format!("{attr} {} → {}", text(from, set), text(to, set));
            match (to, field(key)) {
                (Some(to), Some(m)) if set.contains_key(to) => {
                    edits.push((m.value.clone(), json_str(to)));
                    applied.push(change(what));
                }
                (Some(_), Some(_)) => {
                    left.push(change(format!("{what}, which the catalogue does not list")))
                }
                _ => left.push(change(what)),
            }
        }
        // A display unit is the value format of the entry and of its
        // statistic outputs (`%` doubled in the entry only).
        let unit = |el: &Element| {
            el.child_elements()
                .find(|c| c.name == "Display")
                .and_then(|d| d.attr_decoded("Unit"))
                .map(|u| u.into_owned())
        };
        let (unit_was, unit_now) = (was.shown(&uuid).and_then(unit), shown.and_then(unit));
        if unit_was != unit_now {
            let what = format!(
                "unit \"{}\" → \"{}\"",
                unit_was.as_deref().unwrap_or(""),
                unit_now.as_deref().unwrap_or("")
            );
            let formats = unit_was
                .as_deref()
                .and_then(value_format)
                .zip(unit_now.as_deref().and_then(value_format));
            let spans = formats.as_ref().map_or_else(Vec::new, |(from, to)| {
                format_values(body, entry.value.clone())
                    .into_iter()
                    .filter_map(|r| {
                        let v: String = serde_json::from_str(&body[r.clone()]).ok()?;
                        let to = if v == from.0 {
                            &to.0
                        } else if v == from.1 {
                            &to.1
                        } else {
                            return None;
                        };
                        Some((r, json_str(to)))
                    })
                    .collect()
            });
            if spans.is_empty() {
                left.push(change(what));
            } else {
                edits.extend(spans);
                applied.push(change(what));
            }
        }
        // A central block's members: `details.controls`, the `rec=`
        // list in order.
        if let (Some(el_now), Some(el_was)) = (shown, was.shown(&uuid))
            && crate::connectors::central_member_type(el_now.attr("Type").unwrap_or("")).is_some()
        {
            let members = |el: &Element| el.attr("rec").unwrap_or("").to_string();
            let (from, to) = (members(el_was), members(el_now));
            if from != to {
                let count = |r: &str| r.split(',').filter(|u| !u.is_empty()).count();
                let what = format!("members {} → {}", count(&from), count(&to));
                let span = field("details")
                    .and_then(|d| object(body, d.value.start).ok())
                    .and_then(|(d, _)| d.into_iter().find(|m| m.key == "controls"))
                    .map(|m| m.value);
                match span {
                    Some(r) => {
                        edits.push((r, central_controls(&to)));
                        applied.push(change(what));
                    }
                    None => left.push(change(what)),
                }
            }
        }
        // A light controller's circuits: `details` (the masters) and
        // `subControls`.
        if let (Some(el_now), Some(el_was)) = (shown, was.shown(&uuid))
            && el_now.attr("Type") == Some("LightController2")
        {
            match circuits(body, entry, &fields, value, (el_was, &was), (el_now, &now)) {
                Rewrite::Same => {}
                Rewrite::Carry(spans, what) => {
                    edits.extend(spans);
                    applied.push(change(what));
                }
                Rewrite::Leave(what) => left.push(change(what)),
            }
        }
        // The tree of an energy flow monitor or a wallbox manager, and the
        // manager of a wallbox.
        let mut whole = false;
        if let (Some(el_now), Some(el_was)) = (shown, was.shown(&uuid))
            && TREES.contains(&el_now.attr("Type").unwrap_or(""))
        {
            match tree(body, entry, &fields, (el_was, &was), (el_now, &now)) {
                Rewrite::Same => {}
                Rewrite::Carry(spans, what) => {
                    edits.extend(spans);
                    applied.push(change(what));
                    whole = true;
                }
                Rewrite::Leave(what) => left.push(change(what)),
            }
        }
        // Its icon.
        if let (Some(el_now), Some(el_was)) = (shown, was.shown(&uuid)) {
            let icon = |el| crate::app_entry::read(el, crate::app_entry::ICON);
            let (to, from) = (icon(el_now), icon(el_was));
            if to != from {
                let name = |v: &Option<String>| match v {
                    Some(v) => crate::icons::name(v).unwrap_or(v).to_string(),
                    None => crate::icons::NONE.to_string(),
                };
                let what = format!("icon {} → {}", name(&from), name(&to));
                let json = match &to {
                    None => Some("null".to_string()),
                    Some(v) => crate::icons::file(v).map(|f| json_str(&f)),
                };
                match (field("defaultIcon"), json) {
                    (Some(m), Some(json)) => {
                        edits.push((m.value.clone(), json));
                        applied.push(change(what));
                    }
                    _ => left.push(change(what)),
                }
            }
        }
        // What it records: `statistic`, a meter's `statisticV2`.
        if let (Some(el_now), Some(el_was)) = (shown, was.shown(&uuid))
            && !whole
            && crate::statistics::compared(el_now) != crate::statistics::compared(el_was)
        {
            let kind = |el: &Element| crate::statistics::shown(el).unwrap_or("off".to_string());
            let what = format!("statistics {} → {}", kind(el_was), kind(el_now));
            let states = field("states");
            match recording(el_now, value["type"].as_str().unwrap_or(""), lang) {
                Some((key, json)) if states.is_some() || field(key).is_some() => {
                    if let Some(at) = fields.iter().position(|m| m.key == key) {
                        // A new unit is in the new text already.
                        let span = &fields[at].span;
                        edits.retain(|(r, _)| r.start < span.start || r.end > span.end);
                        match json {
                            Some(json) => edits.push((fields[at].value.clone(), json)),
                            None => edits.extend(
                                removal_spans(&fields, &BTreeSet::from([at]))
                                    .map(|r| (r, String::new())),
                            ),
                        }
                    } else if let (Some(json), Some(states)) = (json, states) {
                        let end = states.value.end;
                        edits.push((end..end, format!(r#","{key}":{json}"#)));
                    }
                    applied.push(change(what));
                }
                _ => left.push(change(what)),
            }
        }
        if new.rating != old.rating {
            let what = format!("rating {} → {}", old.rating, new.rating);
            match field("defaultRating") {
                Some(m) => {
                    edits.push((m.value.clone(), new.rating.to_string()));
                    applied.push(change(what));
                }
                None => left.push(change(what)),
            }
        }
        if new.favorite != old.favorite
            && let Some(m) = field("isFavorite")
        {
            edits.push((m.value.clone(), new.favorite.to_string()));
            applied.push(change(format!(
                "{} the favourites",
                if new.favorite {
                    "added to"
                } else {
                    "removed from"
                }
            )));
        }
        if new.secured != old.secured {
            let what = match new.secured {
                true => "asks for the visualization password",
                false => "no longer asks for the visualization password",
            };
            match field("isSecured") {
                Some(m) => {
                    edits.push((m.value.clone(), new.secured.to_string()));
                    applied.push(change(what.to_string()));
                }
                None => left.push(change(what.to_string())),
            }
        }
        if new.hint != old.hint {
            let what = match new.hint {
                true => "hint text added",
                false => "hint text removed",
            };
            let at = fields.iter().position(|m| m.key == "hasControlNotes");
            match (new.hint, at, field("isSecured")) {
                (true, None, Some(m)) => {
                    let end = m.value.end;
                    edits.push((end..end, r#","hasControlNotes":true"#.to_string()));
                    applied.push(change(what.to_string()));
                }
                (false, Some(at), _) => {
                    edits.extend(
                        removal_spans(&fields, &BTreeSet::from([at])).map(|r| (r, String::new())),
                    );
                    applied.push(change(what.to_string()));
                }
                (true, Some(_), _) | (false, None, _) => {}
                (true, None, None) => left.push(change(what.to_string())),
            }
        }
    }

    // New entries, for the block types whose entries Lox Logic reproduces.
    let trusted = trusted_types(body, &root, &entries, &was);
    let mut added = String::new();
    for (uuid, el) in &now.shown_in_order {
        if listed.contains(uuid) {
            continue;
        }
        let eligible = |objs: &Objects, el: &Element| {
            let v = view(el);
            let placed = el.attr("Type") != Some("VirtualIn") || objs.referenced.contains(uuid);
            placed
                && v.room.as_ref().is_some_and(|r| rooms.contains_key(r))
                && v.cat.as_ref().is_some_and(|c| cats.contains_key(c))
        };
        // Loxone Config does not list a virtual input no page uses. An
        // object without a room and a category is left out here. Loxone
        // Config lists at least the meters and wallboxes without them.
        if was.shown(uuid).is_some_and(|w| eligible(&was, w)) {
            continue;
        }
        let ty = el.attr("Type").unwrap_or("");
        let name = view(el).name;
        let change = |what: &str| Change {
            uuid: uuid.clone(),
            name: name.clone(),
            what: what.to_string(),
        };
        if !eligible(&now, el) {
            // Said on every update, until the app has it.
            if let Some(why) = missing_place(el) {
                left.push(change(why));
            }
            continue;
        }
        match entry(el, &now) {
            Some(json) if trusted.contains(ty) => {
                added.push(',');
                added.push_str(&json_str(&format!("U:{}", el.attr("U").unwrap_or(uuid))));
                added.push(':');
                added.push_str(&json);
                applied.push(change("added to the app"));
            }
            Some(_) => left.push(change(&format!(
                "not added: Lox Logic does not reproduce the catalogue's {ty} entries"
            ))),
            None if el.child_elements().any(|c| c.attr("IconV").is_some()) => {
                left.push(change("not added: its icon"))
            }
            None if KNOWN.contains(&ty) => left.push(change(&format!(
                "not added: Lox Logic does not write this kind of {ty} entry"
            ))),
            None => left.push(change(&format!(
                "not added: Lox Logic does not write {ty} entries"
            ))),
        }
    }
    edits.extend(removal_spans(&entries, &removed).map(|r| (r, String::new())));
    modes(body, &top, live, compiled, &mut edits, &mut applied)?;
    if !added.is_empty() {
        let mut text = added;
        if removed.len() == entries.len() {
            text.remove(0);
        }
        edits.push((controls_close..controls_close, text));
    }

    if edits.is_empty() {
        return Ok(Update {
            text: catalogue.to_string(),
            applied,
            left,
        });
    }
    if let Some(m) = top.iter().find(|m| m.key == "lastModified") {
        edits.push((m.value.clone(), json_str(last_modified)));
    }
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    let mut out = String::with_capacity(catalogue.len() + 512);
    if catalogue.starts_with(BOM) {
        out.push_str(BOM);
    }
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(&body[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&body[at..]);
    serde_json::from_str::<Value>(out.strip_prefix(BOM).unwrap_or(&out))
        .map_err(|e| format!("the updated {MEMBER} is not valid JSON: {e}"))?;
    Ok(Update {
        text: out,
        applied,
        left,
    })
}

/// What a compile changes about the parts of a listed entry that only make
/// sense together: the circuits of a light controller, the tree of an energy
/// flow monitor.
enum Rewrite {
    Same,
    /// The text edits, and what they carry over
    Carry(Vec<(Range<usize>, String)>, String),
    /// What stays as it is until Loxone Config saves the project
    Leave(String),
}

/// The circuits of a listed light controller against its entry: the
/// `details` (the masters) and `subControls` Loxone Config would write for
/// `now`, when the entry has others. They are written only when the entry
/// holds nothing but what Lox Logic derives from `was`, the live program:
/// then it reads this controller the way Loxone Config does. An entry may
/// lack a circuit the live program has (a name an earlier push wrote).
fn circuits(
    body: &str,
    entry: &Member,
    fields: &[Member],
    listed: &Value,
    was: (&Element, &Objects),
    now: (&Element, &Objects),
) -> Rewrite {
    let names = |el: &Element| -> Vec<String> {
        (0..18)
            .filter_map(|i| el.attr_decoded(&format!("NameAI{i}")))
            .map(|n| n.into_owned())
            .collect()
    };
    let parts = |(el, objs): (&Element, &Objects)| -> Option<(String, String, Value, Value)> {
        let co = |k: &str| {
            el.child_elements()
                .find(|c| c.name == "Co" && c.attr("K") == Some(k))
                .and_then(|c| c.attr("U"))
                .map(str::to_string)
        };
        let (details, _, subs) = light_controller(el, &co, objs)?;
        let subs = format!("{{{subs}}}");
        let parsed = (
            serde_json::from_str(&details).ok()?,
            serde_json::from_str(&subs).ok()?,
        );
        Some((details, subs, parsed.0, parsed.1))
    };
    let what = format!("circuits: {}", names(now.0).join(", "));
    let Some((details, subs, new_details, new_subs)) = parts(now) else {
        // A circuit Lox Logic writes no entry for.
        return if names(was.0) == names(now.0) {
            Rewrite::Same
        } else {
            Rewrite::Leave(what)
        };
    };
    // The sub-control, or the one an older loxli wrote in its place.
    let alike = |have: &Value, ours: &Value| {
        let mut older = ours.clone();
        if older["details"]["TWMin"] == UNDRIVEN.0 && older["details"]["TWMax"] == UNDRIVEN.1 {
            older["details"]["TWMin"] = OLDER_UNDRIVEN.0.into();
            older["details"]["TWMax"] = OLDER_UNDRIVEN.1.into();
        }
        have == ours || *have == older
    };
    let empty = Value::Object(serde_json::Map::new());
    let have_details = listed.get("details").unwrap_or(&empty);
    let have_subs = listed.get("subControls").unwrap_or(&empty);
    let within = |have: &Value, derived: &Value| {
        have.as_object().is_some_and(|h| {
            h.iter()
                .all(|(k, v)| derived.get(k).is_some_and(|d| alike(v, d)))
        })
    };
    let count = |v: &Value| v.as_object().map_or(0, serde_json::Map::len);
    let same_subs = within(have_subs, &new_subs) && count(have_subs) == count(&new_subs);
    if *have_details == new_details && same_subs {
        return Rewrite::Same;
    }
    let derived = parts(was);
    let read_alike = derived
        .as_ref()
        .is_some_and(|(_, _, d, s)| within(have_details, d) && within(have_subs, s));
    let field = |k: &str| fields.iter().find(|m| m.key == k);
    let (true, Some(details_at)) = (read_alike, field("details")) else {
        // An entry Lox Logic does not explain stays; say so when the
        // compile changes the circuits.
        let changed = derived.is_none_or(|(_, _, d, s)| d != new_details || s != new_subs);
        return if changed {
            Rewrite::Leave(what)
        } else {
            Rewrite::Same
        };
    };
    let mut spans = Vec::new();
    if *have_details != new_details {
        spans.push((details_at.value.clone(), details));
    }
    match field("subControls") {
        Some(_) if same_subs => {}
        Some(m) => spans.push((m.value.clone(), subs)),
        None => {
            // Loxone Config writes them last.
            let close = entry.value.end - 1;
            debug_assert_eq!(&body[close..entry.value.end], "}");
            spans.push((close..close, format!(r#","subControls":{subs}"#)));
        }
    }
    Rewrite::Carry(spans, what)
}

/// The types whose entry follows from a tree.
const TREES: [&str; 3] = ["EFM", "WBEM", "Wallbox"];

/// Whether an entry's states are `derived` except for UUIDs that are neither
/// a connector nor a state of the block.
fn dead_states(el: &Element, listed: &str, derived: &str) -> bool {
    let of = |json: &str| serde_json::from_str::<BTreeMap<String, String>>(json).ok();
    let (Some(listed), Some(derived)) = (of(listed), of(derived)) else {
        return false;
    };
    let connectors = el.child_elements().filter_map(|c| c.attr("U"));
    let own: BTreeSet<&str> = connectors
        .chain(el.attr("SpStates").unwrap_or("").split(','))
        .collect();
    listed.keys().eq(derived.keys())
        && listed
            .iter()
            .all(|(k, v)| derived[k] == *v || k != "jLocked" && !own.contains(v.as_str()))
}

/// The entry of a block of [`TREES`] against the one Loxone Config would
/// write for `now`. Like [`circuits`], the parts are written only when the
/// entry is the one Lox Logic derives from `was`, the live program. One that
/// differs only in states the block does not have (the entry is from another
/// save than the program) is put right.
fn tree(
    body: &str,
    listed: &Member,
    fields: &[Member],
    was: (&Element, &Objects),
    now: (&Element, &Objects),
) -> Rewrite {
    const PARTS: [&str; 4] = ["details", "states", "statisticV2", "subControls"];
    type Parts = [Option<String>; PARTS.len()];
    let pick = |json: &str, fields: &[Member]| -> Parts {
        PARTS.map(|k| {
            let m = fields.iter().find(|m| m.key == k)?;
            Some(json[m.value.clone()].to_string())
        })
    };
    let alike = |a: &Parts, b: &Parts| {
        let mut both = a.iter().zip(b);
        both.all(|(a, b)| {
            a.as_deref().map(without_rest_uuids) == b.as_deref().map(without_rest_uuids)
        })
    };
    let derived = |(el, objs): (&Element, &Objects)| {
        let json = entry_any_icon(el, objs)?;
        let (fields, _) = object(&json, 0).ok()?;
        Some(pick(&json, &fields))
    };
    let count = |el: &Element| crate::trees::named(el).len();
    let outline = |el: &Element| crate::trees::outline(el);
    let what = match crate::trees::TreeKind::of(now.0.attr("Type").unwrap_or("")) {
        Some(kind) if count(was.0) != count(now.0) => {
            format!("{} {} → {}", kind.word(), count(was.0), count(now.0))
        }
        Some(kind) if outline(was.0) != outline(now.0) => format!("{} changed", kind.word()),
        Some(_) => "settings or names".to_string(),
        None if was.0.attr("WBEM") != now.0.attr("WBEM") => "wallbox manager".to_string(),
        None => "settings".to_string(),
    };
    let have = pick(body, fields);
    let (old, new) = (derived(was), derived(now));
    let Some(want) = &new else {
        // An entry Lox Logic does not write.
        return if outline(was.0) != outline(now.0) {
            Rewrite::Leave(what)
        } else {
            Rewrite::Same
        };
    };
    if alike(&have, want) {
        return Rewrite::Same;
    }
    let mut known = have.clone();
    let mut what = what;
    if let (Some(states), Some(derived)) = (&have[1], old.as_ref().and_then(|o| o[1].as_ref()))
        && dead_states(was.0, states, derived)
    {
        known[1] = Some(derived.clone());
        if alike(&known, want) {
            what = "states the program no longer had".to_string();
        }
    }
    if old.as_ref().is_none_or(|o| !alike(&known, o)) {
        // An entry Lox Logic does not explain stays; say so when the compile
        // changes it.
        return if old == new {
            Rewrite::Same
        } else {
            Rewrite::Leave(what)
        };
    }
    let mut spans = Vec::new();
    // Behind the part before it, which every entry has.
    let mut end = listed.value.end - 1;
    for ((key, have), want) in PARTS.iter().zip(&have).zip(want) {
        let at = fields.iter().position(|m| m.key == *key);
        match (at, want) {
            (Some(i), Some(json))
                if have.as_deref().map(without_rest_uuids) != Some(without_rest_uuids(json)) =>
            {
                spans.push((fields[i].value.clone(), json.clone()));
            }
            (Some(i), None) => spans
                .extend(removal_spans(fields, &BTreeSet::from([i])).map(|r| (r, String::new()))),
            (None, Some(json)) => spans.push((end..end, format!(r#","{key}":{json}"#))),
            _ => {}
        }
        if let Some(i) = at {
            end = fields[i].value.end;
        }
    }
    Rewrite::Carry(spans, what)
}

/// The operating modes the compile adds, renames or deletes, in
/// `operatingModes`: number → title, the program's modes in their order
/// (live: a mode minted from source is missing from the app until this
/// lists it).
fn modes(
    body: &str,
    top: &[Member],
    live: &LoxoneDoc,
    compiled: &LoxoneDoc,
    edits: &mut Vec<(Range<usize>, String)>,
    applied: &mut Vec<Change>,
) -> Result<(), String> {
    let Some(section) = top.iter().find(|m| m.key == "operatingModes") else {
        return Ok(());
    };
    let (members, close) = object(body, section.value.start)?;
    let by_number = |doc: &LoxoneDoc| -> BTreeMap<String, (String, String)> {
        crate::doc::config_modes(doc)
            .into_iter()
            .map(|(uuid, title, n)| (n.to_string(), (uuid, title)))
            .collect()
    };
    let (was, now) = (by_number(live), by_number(compiled));
    let change = |uuid: &str, name: &str, what: &str| Change {
        uuid: uuid.to_string(),
        name: name.to_string(),
        what: what.to_string(),
    };
    let mut removed = BTreeSet::new();
    for (idx, m) in members.iter().enumerate() {
        match (was.get(&m.key), now.get(&m.key)) {
            (Some((uuid, old)), None) => {
                removed.insert(idx);
                applied.push(change(uuid, old, "operating mode deleted"));
            }
            (Some((_, old)), Some((uuid, new))) if old != new => {
                edits.push((m.value.clone(), json_str(new)));
                applied.push(change(
                    uuid,
                    new,
                    &format!("operating mode renamed \"{old}\" → \"{new}\""),
                ));
            }
            _ => {}
        }
    }
    edits.extend(removal_spans(&members, &removed).map(|r| (r, String::new())));
    // Loxone Config lists every mode: one the catalogue lacks is added,
    // also when an older push left it out.
    let listed: BTreeSet<&str> = members.iter().map(|m| m.key.as_str()).collect();
    let mut added = String::new();
    for (uuid, title, n) in crate::doc::config_modes(compiled) {
        let key = n.to_string();
        if listed.contains(key.as_str()) {
            continue;
        }
        if !added.is_empty() || removed.len() < members.len() {
            added.push(',');
        }
        added.push_str(&json_str(&key));
        added.push(':');
        added.push_str(&json_str(&title));
        applied.push(change(&uuid, &title, "operating mode added to the app"));
    }
    if !added.is_empty() {
        edits.push((close..close, added));
    }
    Ok(())
}

/// Where [`taxonomy`] writes: the text edits and what they carry over
/// or leave.
struct Out<'a> {
    edits: &'a mut Vec<(Range<usize>, String)>,
    applied: &'a mut Vec<Change>,
    left: &'a mut Vec<Change>,
}

/// Where a compile changes rooms (`section` "rooms", `ty` "Place") or
/// categories ("cats", "Category"): a new one gets its entry, a renamed
/// one its name, a deleted one loses its entry. Its icon, color, rating,
/// favourite flag, room type and category group follow the source. Returns the entries added (lowercase
/// UUID, name).
fn taxonomy(
    body: &str,
    top: &[Member],
    section: &str,
    ty: &str,
    live: &LoxoneDoc,
    compiled: &LoxoneDoc,
    out: &mut Out<'_>,
) -> Result<Vec<(String, String)>, String> {
    let Out {
        edits,
        applied,
        left,
    } = out;
    let Some(m) = top.iter().find(|m| m.key == section) else {
        return Ok(Vec::new());
    };
    let (members, close) = object(body, m.value.start)?;
    let of = |doc: &'_ LoxoneDoc| -> Vec<(String, Element)> {
        doc.objects()
            .into_iter()
            .filter(|o| o.block_type == ty)
            .filter_map(|o| {
                Some((
                    o.uuid.to_ascii_lowercase(),
                    doc.element_at(&o.path)?.clone(),
                ))
            })
            .collect()
    };
    let (was, now) = (of(live), of(compiled));
    let find = |all: &'_ [(String, Element)], uuid: &str| {
        all.iter().find(|(u, _)| u == uuid).map(|(_, e)| e.clone())
    };
    let what = if ty == "Place" { "room" } else { "category" };
    let title = |el: &Element| el.attr_decoded("Title").unwrap_or_default().into_owned();
    let change = |uuid: &str, name: &str, w: String| Change {
        uuid: uuid.to_string(),
        name: name.to_string(),
        what: w,
    };
    let mut removed = BTreeSet::new();
    for (idx, m) in members.iter().enumerate() {
        let uuid = m.key.to_ascii_lowercase();
        let (Some(old), new) = (find(&was, &uuid), find(&now, &uuid)) else {
            continue;
        };
        let Some(new) = new else {
            removed.insert(idx);
            applied.push(change(&uuid, &title(&old), format!("{what} deleted")));
            continue;
        };
        let (fields, _) = object(body, m.value.start)?;
        let field = |k: &str| fields.iter().find(|f| f.key == k).map(|f| f.value.clone());
        let mut set = |key: &str, from: String, to: String, json: String| {
            if from == to {
                return;
            }
            match field(key) {
                Some(r) => {
                    edits.push((r, json));
                    applied.push(change(
                        &uuid,
                        &title(&new),
                        format!("{what} {key} {from} → {to}"),
                    ));
                }
                None => left.push(change(
                    &uuid,
                    &title(&new),
                    format!("{what} {key} {from} → {to}"),
                )),
            }
        };
        set("name", title(&old), title(&new), json_str(&title(&new)));
        let rating = |el: &Element| el.attr("Rating").unwrap_or("0").to_string();
        set("defaultRating", rating(&old), rating(&new), rating(&new));
        let fav = |el: &Element| (el.attr("UseFav") == Some("true")).to_string();
        set("isFavorite", fav(&old), fav(&new), fav(&new));
        if ty == "Place" {
            let kind = |el: &Element| el.attr("PType").unwrap_or("0").to_string();
            set("type", kind(&old), kind(&new), kind(&new));
        }
        use crate::logic::taxonomy::{self, NO_ICON};
        // A value the catalogue's form is not known for stays with Loxone
        // Config.
        let mut leave = |what: String| left.push(change(&uuid, &title(&new), what));
        let attr = |el: &Element, n: &str| el.attr(n).unwrap_or("").to_ascii_lowercase();
        let differs = |n: &str| attr(&old, n) != attr(&new, n);
        if differs("Icon") {
            let name = |el: &Element| match el.attr("Icon") {
                Some(NO_ICON) | None => crate::icons::NONE.to_string(),
                Some(v) => crate::icons::name(v).unwrap_or(v).to_string(),
            };
            let what = format!("{what} icon {} → {}", name(&old), name(&new));
            match (field("image"), taxonomy::image(&new)) {
                (Some(r), Some(image)) => {
                    edits.push((r, json_str(&image)));
                    applied.push(change(&uuid, &title(&new), what));
                }
                _ => leave(what),
            }
        }
        if ty == "Category" && differs("CatGroup") {
            let word = |el: &Element| {
                let n = el.attr("CatGroup").unwrap_or("0");
                let known = taxonomy::GROUPS.iter().find(|(_, g)| *g == n);
                known.map_or(n, |(w, _)| w).to_string()
            };
            let what = format!("{what} group {} → {}", word(&old), word(&new));
            match (field("type"), taxonomy::kind(&new)) {
                (Some(r), Some(kind)) => {
                    edits.push((r, json_str(kind)));
                    applied.push(change(&uuid, &title(&new), what));
                }
                _ => leave(what),
            }
        }
        if differs("BkColor") {
            let (from, to) = (taxonomy::colors(&old), taxonomy::colors(&new));
            let shown = |c: &Option<(String, _)>| c.as_ref().map_or("?", |c| &c.0).to_string();
            let what = format!("{what} color {} → {}", shown(&from), shown(&to));
            // The shade stands right behind the color.
            let at = fields.iter().position(|f| f.key == "color");
            let shade = fields.iter().position(|f| f.key == "colorShade");
            match (at, to) {
                (Some(at), Some((color, tone))) if shade.is_none_or(|s| s == at + 1) => {
                    let end = fields[shade.unwrap_or(at)].value.end;
                    let tone = tone.map_or(String::new(), |t| format!(r#","colorShade":"{t}""#));
                    let json = json_str(&color) + &tone;
                    edits.push((fields[at].value.start..end, json));
                    applied.push(change(&uuid, &title(&new), what));
                }
                _ => leave(what),
            }
        }
    }
    edits.extend(removal_spans(&members, &removed).map(|r| (r, String::new())));
    let listed: BTreeSet<String> = members.iter().map(|m| m.key.to_ascii_lowercase()).collect();
    let mut added = String::new();
    let mut names = Vec::new();
    for (uuid, el) in &now {
        if listed.contains(uuid) || find(&was, uuid).is_some() {
            continue;
        }
        let name = title(el);
        let Some(json) = taxonomy_entry(el) else {
            left.push(change(
                uuid,
                &name,
                format!("{what} not added: its icon or group"),
            ));
            continue;
        };
        if !added.is_empty() || removed.len() < members.len() {
            added.push(',');
        }
        added.push_str(&json_str(el.attr("U").unwrap_or(uuid)));
        added.push(':');
        added.push_str(&json);
        applied.push(change(uuid, &name, format!("{what} added to the app")));
        names.push((uuid.clone(), name));
    }
    if !added.is_empty() {
        edits.push((close..close, added));
    }
    Ok(names)
}

/// The catalogue entry of a room or category Lox Logic creates, as Loxone
/// Config 17.3 writes it (the house's catalogue, oracle session 95): only
/// where its icon and group are known there; another is left to a save.
fn taxonomy_entry(el: &Element) -> Option<String> {
    use crate::logic::taxonomy;
    let room = el.attr("Type") == Some("Place");
    let image = taxonomy::image(el)?;
    let (color, shade) = taxonomy::colors(el)?;
    let kind = if room {
        el.attr("PType").unwrap_or("2").to_string()
    } else {
        json_str(taxonomy::kind(el)?)
    };
    let shade = shade.map_or(String::new(), |s| format!(r#","colorShade":"{s}""#));
    Some(format!(
        "{{\"uuid\":{},\"name\":{},\"image\":{},\"defaultRating\":{},\"isFavorite\":{},\"type\":{kind},\"color\":\"{color}\"{shade}}}",
        json_str(el.attr("U")?),
        json_str(&el.attr_decoded("Title").unwrap_or_default()),
        json_str(&image),
        el.attr("Rating").unwrap_or("0"),
        el.attr("UseFav") == Some("true"),
    ))
}

/// A control key without its `U:` prefix (Loxone Config 16 writes the
/// keys of `controls`, `modes`, `autopilot` and `messageCenter` with it).
fn plain(key: &str) -> &str {
    key.strip_prefix("U:").unwrap_or(key)
}

/// A member with a string value, nothing without one.
fn member(key: &str, value: Option<&str>) -> String {
    match value.filter(|v| !v.is_empty()) {
        Some(v) => format!(r#","{key}":{}"#, json_str(v)),
        None => String::new(),
    }
}

/// An entry, or a member of one, without the UUIDs of the nodes for the
/// rests of an energy flow monitor: they are new with every save, and nothing
/// refers to them.
fn without_rest_uuids(json: &str) -> Cow<'_, str> {
    const END: &str = r#","isRest":true"#;
    const START: &str = r#"{"uuid":""#;
    let mut out = Cow::Borrowed(json);
    for (end, _) in json.match_indices(END) {
        if let Some(at) = json[..end].rfind(START).map(|i| i + START.len())
            && let Some(uuid) = json[at..].find('"')
        {
            out.to_mut().replace_range(at..at + uuid, &"0".repeat(uuid));
        }
    }
    out
}

/// The block types whose entries [`entry`] writes exactly as the catalogue
/// has them: every listed control of the type (in `live`) reproduces its
/// `type`, `details` and `states` byte for byte. A type the catalogue does
/// not list yet is trusted on the evidence alone.
fn trusted_types(
    body: &str,
    root: &Value,
    entries: &[Member],
    live: &Objects,
) -> BTreeSet<&'static str> {
    let range = |(min, max): (u32, u32)| format!(r#""TWMin":{min},"TWMax":{max}"#);
    let older = |json: &str| json.replace(&range(UNDRIVEN), &range(OLDER_UNDRIVEN));
    let mut bad = BTreeSet::new();
    for e in entries {
        let Some(uuid) = root["controls"][&e.key]["uuidAction"].as_str() else {
            continue;
        };
        let Some(el) = live.shown(&uuid.to_ascii_lowercase()) else {
            continue;
        };
        let ty = el.attr("Type").unwrap_or("");
        if !KNOWN.contains(&ty) {
            continue;
        }
        // A variant `entry` does not write (an icon of its own, say) says
        // nothing about the others.
        let Some(json) = entry(el, live) else {
            continue;
        };
        let same = match (object(&json, 0), object(body, e.value.start)) {
            (Ok((ours, _)), Ok((theirs, _))) => SELF_CHECKED.iter().all(|k| {
                let a = ours
                    .iter()
                    .find(|m| m.key == *k)
                    .map(|m| &json[m.value.clone()]);
                let b = theirs
                    .iter()
                    .find(|m| m.key == *k)
                    .map(|m| &body[m.value.clone()]);
                a == b
                    || a.map(older).as_deref() == b
                    || a.map(without_rest_uuids) == b.map(without_rest_uuids)
            }),
            _ => false,
        };
        if !same {
            bad.insert(ty.to_string());
        }
    }
    KNOWN
        .iter()
        .copied()
        .filter(|t| !bad.contains(*t))
        .collect()
}

/// The block types `entry` knows.
pub const KNOWN: [&str; 68] = [
    "PButtonT",
    "PushButton",
    "VirtualIn",
    "Memory",
    "DigitalIn",
    "LoxAIRsensor",
    "TreeAsensor",
    "LoxAIRAsensor",
    "Lox1wireAsensor",
    "ModbusASensor",
    "ModbusAActor",
    "PulseAt",
    "DayTimer",
    "LoxAIRactor",
    "AutoJalousie",
    "CentralLight",
    "CentralShade",
    "MeterDig",
    "MeterAbsUni",
    "MeterAbsBi",
    "MeterAbsSt",
    "LightController2",
    "MeterPUni",
    "MeterPBi",
    "MeterPSt",
    "AcControl",
    "Alarm",
    "AlarmClock",
    "CentralAlarm",
    "CentralGate",
    "CentralPresence",
    "CentralRoofwindow",
    "Door",
    "Doorcontroller",
    "EFM",
    "EnergyManager2",
    "HeatIRoomController2",
    "Heatmixer",
    "HourCounter",
    "HvacAC",
    "Intercom",
    "Irrigation",
    "Leaf",
    "Ventilation",
    "LoadShed",
    "MailBox",
    "MultiFuncSW",
    "NfcCodeTouch",
    "StairwayLS",
    "PVProductionForecast",
    "Ping",
    "PresenceDetector",
    "PushButton2",
    "PushButton2Sel",
    "PushButtonSel",
    "PushDimmer",
    "Radio",
    "Radio2",
    "StepSel",
    "RoofWindow",
    "SmokeAlarm",
    "SpotOpt",
    "State",
    "StateV",
    "StatusMonitor",
    "WBEM",
    "Wallbox",
    "WindowsMonitor",
];

/// The members of an entry the self-check compares (the rest come from
/// [`view`]).
const SELF_CHECKED: [&str; 7] = [
    "type",
    "details",
    "states",
    "statistic",
    "statisticV2",
    "defaultIcon",
    "subControls",
];

/// Objects shown as a digital info display (`InfoOnlyDigital`): their
/// state is their own UUID.
const INFO_DIGITAL: [&str; 4] = ["Memory", "DigitalIn", "LoxAIRsensor", "LoxAIRactor"];

/// Objects shown as an analog info display (`InfoOnlyAnalog`).
const INFO_ANALOG: [&str; 5] = [
    "TreeAsensor",
    "LoxAIRAsensor",
    "Lox1wireAsensor",
    "ModbusASensor",
    "ModbusAActor",
];

/// The details of an info display of an on/off state.
fn on_off(history: &str, lang: Lang) -> Option<String> {
    Some(format!(
        r##"{{"jLockable":false{history},"text":{{"off":"{}","on":"{}"}},"color":{{"off":"#FF0054","on":"#8DFF70"}}}}"##,
        lang.text("Aus")?,
        lang.text("Ein")?
    ))
}

/// The catalogue entry Loxone Config writes for `el`, compact, in its key
/// order; `None` for a type (or variant) whose entry is not known, and for
/// an object with an icon (`IconV=`) Lox Logic has no name for or whose entry has
/// no place for one.
fn entry(el: &Element, objs: &Objects) -> Option<String> {
    let io = el.child_elements().find(|c| c.name == "IoData")?;
    let entry = entry_any_icon(el, objs)?;
    match io.attr("IconV") {
        Some(_) if blocks::ignores_icon(el.attr("Type")?) => Some(entry),
        Some(v) => entry.contains(&default_icon(Some(v))?).then_some(entry),
        None => Some(entry),
    }
}

/// The member that names an object's icon, `null` without one. `None` for
/// a value without a file name.
fn default_icon(value: Option<&str>) -> Option<String> {
    let file = match value {
        Some(v) => json_str(&crate::icons::file(v)?),
        None => "null".to_string(),
    };
    Some(format!(r#""defaultIcon":{file},"#))
}

/// The app's view of the document's blocks, as the catalogue derives it:
/// UUID (lowercase) → app control type and states (state name → UUID),
/// for each object shown in the app whose entry Lox Logic knows. Automatic
/// Designer conditions name a block's state by this map.
pub(crate) fn app_controls(
    doc: &LoxoneDoc,
) -> BTreeMap<String, (String, BTreeMap<String, String>)> {
    let objs = Objects::of(doc);
    objs.shown_in_order
        .iter()
        .filter_map(|(uuid, el)| {
            let v: serde_json::Value = serde_json::from_str(&entry_any_icon(el, &objs)?).ok()?;
            let ty = v["type"].as_str()?.to_string();
            let states = v["states"]
                .as_object()?
                .iter()
                .filter_map(|(k, s)| Some((k.clone(), s.as_str()?.to_string())))
                .collect();
            Some((uuid.clone(), (ty, states)))
        })
        .collect()
}

/// [`entry`] for an object with or without an icon of its own.
fn entry_any_icon(el: &Element, objs: &Objects) -> Option<String> {
    let co = |k: &str| {
        el.child_elements()
            .find(|c| c.name == "Co" && c.attr("K") == Some(k))
            .and_then(|c| c.attr("U"))
            .map(str::to_string)
    };
    // The display settings Loxone Config writes last: a push button with
    // `Type="1"` is a switch in the app; a virtual input showing its state
    // only is an info display.
    let display = el.child_elements().filter(|c| c.name == "Display").last();
    let uuid = el.attr("U")?;
    // Most entries carry `"defaultIcon":null`; a jalousie's and a central
    // block's have no such key. What a block records in groups, and what
    // follows the statistic.
    let mut icon = true;
    let mut secured_details = "";
    let mut recorded = None;
    let mut tail = String::new();
    let sp = || -> Vec<&str> {
        el.attr("SpStates")
            .map_or_else(Vec::new, |s| s.split(',').collect())
    };
    let history = history(el)?;
    let lockable = format!(r#"{{"jLockable":true{history}}}"#);
    let (ty, details, states) = match el.attr("Type")? {
        "PButtonT" => (
            "Pushbutton",
            lockable,
            format!(
                r#"{{"jLocked":{},"active":{}}}"#,
                json_str(&locked(&co("Reset")?)?),
                json_str(&co("Q")?)
            ),
        ),
        "PushButton" => {
            let locked_on = el.attr("SpStates")?.split(',').nth(2)?.to_string();
            // One no save has written yet becomes a switch.
            let switch = display.is_none_or(|d| d.attr("Type") == Some("1"));
            (
                if switch { "Switch" } else { "Pushbutton" },
                lockable,
                format!(
                    r#"{{"jLocked":{},"active":{},"lockedOn":{}}}"#,
                    json_str(&locked(&co("Reset")?)?),
                    json_str(&co("Q")?),
                    json_str(&locked_on)
                ),
            )
        }
        "VirtualIn" if el.attr("Analog") == Some("false") => {
            let info = display.is_some_and(|d| d.attr("StateOnly") == Some("true"));
            let details = if info {
                on_off(history.as_str(), objs.lang)?
            } else {
                format!(r#"{{"jLockable":false{history},"type":71}}"#)
            };
            (
                if info { "InfoOnlyDigital" } else { "Switch" },
                details,
                format!(r#"{{"active":{}}}"#, json_str(uuid)),
            )
        }
        // A memory no save has written yet gets the settings of one that
        // shows its state only.
        t if INFO_DIGITAL.contains(&t)
            && (state_only(display) || t == "Memory" && display.is_none()) =>
        {
            (
                "InfoOnlyDigital",
                on_off("", objs.lang)?,
                format!(r#"{{"active":{}}}"#, json_str(uuid)),
            )
        }
        t if (INFO_ANALOG.contains(&t) || t == "StateV" && el.attr("Analog") == Some("true"))
            && state_only(display) =>
        {
            let (format, _) = value_format(&display?.attr_decoded("Unit")?)?;
            // The error output: `Qe`, or `Q` beside the value `AQ`.
            let error = co("Qe").or_else(|| co("AQ").and(co("Q")));
            (
                "InfoOnlyAnalog",
                format!(r#"{{"jLockable":false,"format":{}}}"#, json_str(&format)),
                match error {
                    Some(e) => {
                        format!(r#"{{"value":{},"error":{}}}"#, json_str(uuid), json_str(&e))
                    }
                    None => format!(r#"{{"value":{}}}"#, json_str(uuid)),
                },
            )
        }
        // The pulse at a time of day: locked by its disable input; start
        // time, one-time date and type are its special states.
        "PulseAt" => {
            let sp: Vec<&str> = el.attr("SpStates")?.split(',').collect();
            let [start, date, kind] = sp[..] else {
                return None;
            };
            (
                "PulseAt",
                format!(
                    r#"{{"jLockable":true,"pulseDurationLocked":{}}}"#,
                    wired(el, "Time")
                ),
                format!(
                    r#"{{"jLocked":{},"isActive":{},"pulseDuration":{},"startTime":{},"oneTimePulseDate":{},"type":{}}}"#,
                    json_str(&locked(&co("InputDisable")?)?),
                    json_str(&co("Q")?),
                    json_str(&co("Time")?),
                    json_str(start),
                    json_str(date),
                    json_str(kind),
                ),
            )
        }
        "DayTimer" => {
            let sp: Vec<&str> = el.attr("SpStates")?.split(',').collect();
            let [needs_activation, modes] = sp[..] else {
                return None;
            };
            let reset = co("Reset")?;
            let text = |k: &str, default| {
                Some(match el.attr_decoded(k).filter(|t| !t.is_empty()) {
                    Some(own) => json_str(&own),
                    None => json_str(objs.lang.text(default)?),
                })
            };
            let value = if el.attr("Analog") == Some("true") {
                let (format, _) = value_format(&display?.attr_decoded("Unit")?)?;
                format!(r#""analog":true,"format":{}"#, json_str(&format))
            } else {
                format!(
                    r#""analog":false,"text":{{"on":{},"off":{}}}"#,
                    text("On", "Aktiv")?,
                    text("Off", "Inaktiv")?
                )
            };
            (
                "Daytimer",
                format!(r#"{{"jLockable":true,{value}}}"#),
                format!(
                    r#"{{"jLocked":{},"mode":{},"override":{},"value":{},"needsActivation":{},"modeList":{},"entriesAndDefaultValue":{},"resetActive":{}}}"#,
                    json_str(&locked(&reset)?),
                    json_str(&co("AQm")?),
                    json_str(&co("AQmt")?),
                    json_str(&co("AQ")?),
                    json_str(needs_activation),
                    json_str(modes),
                    json_str(uuid),
                    json_str(&reset),
                ),
            )
        }
        // The automatic jalousie: its outputs and seven special states.
        "AutoJalousie" => {
            let sp = sp();
            let [
                info,
                auto_info,
                auto_state,
                device,
                target,
                target_lamelle,
                end_pos,
            ] = sp[..]
            else {
                return None;
            };
            if history.is_empty() {
                return None;
            }
            icon = false;
            (
                "Jalousie",
                format!(
                    r#"{{"jLockable":true{history},"isAutomatic":true,"animation":0,"type":348}}"#
                ),
                format!(
                    r#"{{"jLocked":{},"infoText":{},"up":{},"down":{},"position":{},"shadePosition":{},"safetyActive":{},"autoAllowed":{},"autoActive":{},"locked":{},"autoInfoText":{},"autoState":{},"deviceState":{},"targetPosition":{},"targetPositionLamelle":{},"adjustingEndPos":{}}}"#,
                    json_str(&locked(&co("Stop")?)?),
                    json_str(info),
                    json_str(&co("OutputUp")?),
                    json_str(&co("OutputDown")?),
                    json_str(&co("OutputPos")?),
                    json_str(&co("OutputLPos")?),
                    json_str(&co("OutputSafety")?),
                    json_str(&co("EnAutoShade")?),
                    json_str(&co("OutputAutoShade")?),
                    json_str(&co("OutputLock")?),
                    json_str(auto_info),
                    json_str(auto_state),
                    json_str(device),
                    json_str(target),
                    json_str(target_lamelle),
                    json_str(end_pos),
                ),
            )
        }
        // A central block lists its members (`rec=`, in order).
        t @ ("CentralLight" | "CentralShade") => {
            let sp = sp();
            let details = format!(
                r#"{{"jLockable":true{history},"controls":{},"parameterConnections":0}}"#,
                central_controls(el.attr("rec").unwrap_or(""))
            );
            icon = false;
            match (t, &sp[..]) {
                ("CentralLight", [events]) => (
                    "CentralLightController",
                    details,
                    format!(
                        r#"{{"jLocked":{},"events":{}}}"#,
                        json_str(&locked(&co("Reset")?)?),
                        json_str(events)
                    ),
                ),
                ("CentralShade", [events, safety]) => (
                    "CentralJalousie",
                    details,
                    format!(
                        r#"{{"jLocked":{},"events":{},"safetyActive":{}}}"#,
                        json_str(&locked(&co("Stop")?)?),
                        json_str(events),
                        json_str(safety)
                    ),
                ),
                _ => return None,
            }
        }
        "LightController2" => {
            let (details, states, subs) = light_controller(el, &co, objs)?;
            icon = false;
            tail = format!(r#","subControls":{{{subs}}}"#);
            ("LightControllerV2", details, states)
        }
        t if t.starts_with("Meter") => {
            let (details, states, groups) = meter(el, &co, objs.lang)?;
            if el.attr("StatsType").is_some() {
                recorded = Some(groups?);
            }
            ("Meter", details, states)
        }
        t => {
            let block = blocks::of(t)?;
            let parts = blocks::parts(block, el, objs)?;
            icon = block.icon;
            if parts.secured_details {
                secured_details = r#""securedDetails":true,"#;
            }
            recorded = parts.groups;
            if let Some(subs) = parts.sub_controls {
                tail = format!(r#","subControls":{subs}"#);
            }
            (block.app, parts.details, parts.states)
        }
    };
    let v = view(el);
    let statistic = match (el.attr("StatsType"), recorded) {
        (None, _) => String::new(),
        // A meter and an energy flow monitor record in groups.
        (Some(_), Some(groups)) => format!(r#","statisticV2":{{"groups":[{groups}]}}"#),
        (Some(_), None) => format!(r#","statistic":{}"#, statistic(el, ty, objs.lang)?),
    };
    // Notes on the object (`NTXT=`, not the documentation `NDOC=`).
    let notes = if v.hint {
        r#""hasControlNotes":true,"#
    } else {
        ""
    };
    let own = crate::app_entry::read(el, crate::app_entry::ICON);
    let icon = match icon {
        true => default_icon(own.as_deref()).or(default_icon(None))?,
        false => String::new(),
    };
    let details = match details.is_empty() {
        true => String::new(),
        false => format!(r#""details":{details},"#),
    };
    // Without a room or a category, the entry has none.
    let place = member("room", v.room.as_deref()) + &member("cat", v.cat.as_deref());
    Some(format!(
        r#"{{"name":{},"type":"{ty}","uuidAction":{}{place},"defaultRating":{},"isFavorite":{},"isSecured":{},{notes}{icon}"restrictions":0,{secured_details}{details}"states":{states}{statistic}{tail}}}"#,
        json_str(&v.name),
        json_str(uuid),
        v.rating,
        v.favorite,
        v.secured,
    ))
}

/// The colour range of a master over circuits that drive no actuator.
const UNDRIVEN: (u32, u32) = (16000, 0);
/// The one loxli wrote up to v0.110. An entry with it is still Lox Logic's.
const OLDER_UNDRIVEN: (u32, u32) = (1000, 16000);

/// What drives a light controller's circuit, as its catalogue entry has it.
#[derive(Clone, Copy, PartialEq)]
enum Circuit {
    Switch,
    Dimmer,
    /// A colour picker: `Rgb` or `TunableWhite` with the actuator's range,
    /// or `Lumitech`.
    Color(&'static str, (u32, u32)),
}

/// A light controller's details, states and sub-controls: a circuit per
/// named output (`NameAI<i>` is `AQ<i+1>`), its kind from the actuator's
/// capability Loxone Config copies onto the block (`CapAI<i>`, the
/// actuator's `CCap=`: `31` RGB, `80` tunable white) and the colour
/// range from the actuator itself (`TWMIN`/`TWMAX`, else 2200–6500 K);
/// without a capability a switch, when its moods only switch it (`0`/`1`)
/// and nothing analog takes the output, or a Lumitech colour, when its
/// moods all carry the Lumitech prefix (1000–16000 K, seen on one
/// controller). With two circuits or more a master: a switch over
/// switches, else a dimmer, and a master colour when every circuit is a
/// colour. Unknown and not written: other capabilities, other circuits
/// without one, a controller without its special states.
fn light_controller(
    el: &Element,
    co: &dyn Fn(&str) -> Option<String>,
    objs: &Objects,
) -> Option<(String, String, String)> {
    let uuid = el.attr("U")?;
    let sp: Vec<&str> = el.attr("SpStates")?.split(',').collect();
    let seq: Vec<&str> = el.attr("uuidSeqencing")?.split(',').collect();
    let seq_ix: Vec<&str> = el.attr("uuidSeqenceIx")?.split(',').collect();
    if sp.len() < 13 || seq.len() < 19 || seq_ix.len() < 19 {
        return None;
    }
    let moods: Vec<&Element> = el
        .child_elements()
        .find(|c| c.name == "LightscenesC")?
        .child_elements()
        .filter(|c| c.name == "LightsceneC")
        .collect();
    // The mood the movement switches on, by its place in the list.
    let movement = moods.iter().position(|m| m.attr("Move") == Some("true"))? + 1;
    let history = history(el)?;

    // Block version 179 (Loxone Config 17.3): three states more, other
    // ranges without the actuator's.
    let recent = sp.len() == 17;
    let mut circuits: Vec<(usize, String, Circuit)> = Vec::new();
    let mut driven: Vec<(u32, u32)> = Vec::new();
    for i in 0..18 {
        let Some(name) = el.attr_decoded(&format!("NameAI{i}")) else {
            continue;
        };
        let output = co(&format!("AQ{}", i + 1))?;
        let actuator = objs.tw.get(&output.to_ascii_lowercase()).copied();
        let range = match actuator {
            Some(Some(range)) => range,
            Some(None) if recent => (2000, 6500),
            None if recent => (1000, 16000),
            _ => (2200, 6500),
        };
        if actuator.is_some() {
            driven.push(range);
        }
        let kind = match el.attr(&format!("CapAI{i}")) {
            Some("31") => Circuit::Color("Rgb", range),
            Some("80") => Circuit::Color("TunableWhite", range),
            Some(_) => return None,
            None => {
                let q = format!("Q{}", i + 1);
                let switched = moods
                    .iter()
                    .all(|m| m.attr(&q).is_none_or(|v| v == "0" || v == "1"));
                let all_of = |prefix: u32| {
                    moods.iter().all(|m| {
                        m.attr(&q)
                            .and_then(|v| v.parse::<u32>().ok())
                            .is_some_and(|v| v >> 28 == prefix)
                    })
                };
                let analog = objs.analog_sink.contains(&output.to_ascii_lowercase());
                if all_of(crate::connectors::LUMITECH_PREFIX) {
                    // None seen that drives an actuator with a range.
                    if actuator.is_some() {
                        return None;
                    }
                    Circuit::Color("Lumitech", range)
                } else if objs.taken.contains(&output.to_ascii_lowercase())
                    && all_of(crate::connectors::DIMMER_PREFIX)
                {
                    Circuit::Dimmer
                } else if !switched || analog {
                    return None;
                } else {
                    Circuit::Switch
                }
            }
        };
        circuits.push((i, name.into_owned(), kind));
    }
    let sub = |key: &str, name: &str, ty: &str, details: Option<String>, states: String| {
        let action = format!("{uuid}/{key}");
        let details = details.map_or_else(String::new, |d| format!(r#""details":{d},"#));
        format!(
            r#"{}:{{"name":{},"type":"{ty}","uuidAction":{},"defaultRating":0,"isFavorite":false,"isSecured":false,"restrictions":0,{details}"states":{states}}}"#,
            json_str(&action),
            json_str(name),
            json_str(&action),
        )
    };
    let picker = |kind: &str, (min, max): (u32, u32)| {
        format!(r#"{{"pickerType":"{kind}","TWMin":{min},"TWMax":{max}}}"#)
    };
    let color = |output: String, i: usize| {
        format!(
            r#"{{"color":{},"sequence":{},"sequenceColorIdx":{}}}"#,
            json_str(&output),
            json_str(seq[i]),
            json_str(seq_ix[i])
        )
    };

    let mut details = format!(r#"{{"jLockable":true{history},"movementScene":{movement}"#);
    let mut subs = Vec::new();
    if circuits.len() > 1 {
        details.push_str(&format!(
            r#","masterValue":{}"#,
            json_str(&format!("{uuid}/masterValue"))
        ));
        let master = co("AQ20")?;
        if circuits.iter().all(|c| c.2 == Circuit::Switch) {
            subs.push(sub(
                "masterValue",
                objs.lang.text("Master-Schalter")?,
                "Switch",
                None,
                format!(r#"{{"active":{}}}"#, json_str(&master)),
            ));
        } else {
            subs.push(sub(
                "masterValue",
                objs.lang.text("Master-Helligkeit")?,
                "Dimmer",
                None,
                format!(
                    r#"{{"position":{},"min":{},"max":{},"step":{}}}"#,
                    json_str(&master),
                    json_str(sp[7]),
                    json_str(sp[8]),
                    json_str(&co("Step")?)
                ),
            ));
        }
        let ranges: Option<Vec<(u32, u32)>> = circuits
            .iter()
            .map(|c| match c.2 {
                Circuit::Color(_, r) => Some(r),
                Circuit::Switch | Circuit::Dimmer => None,
            })
            .collect();
        if let Some(mut ranges) = ranges {
            // A circuit that drives nothing does not widen the master: when
            // none does, the range stays at the ends it starts from.
            if recent {
                ranges = match driven.is_empty() {
                    true => vec![UNDRIVEN],
                    false => driven,
                };
            }
            details.push_str(&format!(
                r#","masterColor":{}"#,
                json_str(&format!("{uuid}/masterColor"))
            ));
            let range = (
                ranges.iter().map(|r| r.0).min()?,
                ranges.iter().map(|r| r.1).max()?,
            );
            subs.push(sub(
                "masterColor",
                objs.lang.text("Master-Farbe")?,
                "ColorPickerV2",
                Some(picker("Rgb", range)),
                color(co("AQ19")?, 18),
            ));
        }
    }
    details.push('}');
    for (i, name, kind) in &circuits {
        let output = co(&format!("AQ{}", i + 1))?;
        let key = format!("AI{}", i + 1);
        subs.push(match *kind {
            Circuit::Switch => sub(
                &key,
                name,
                "Switch",
                None,
                format!(r#"{{"active":{}}}"#, json_str(&output)),
            ),
            Circuit::Dimmer => sub(
                &key,
                name,
                "Dimmer",
                None,
                format!(
                    r#"{{"position":{},"min":{},"max":{},"step":{}}}"#,
                    json_str(&output),
                    json_str(&co("Min")?),
                    json_str(&co("Max")?),
                    json_str(&co("Step")?)
                ),
            ),
            Circuit::Color(kind, range) => sub(
                &key,
                name,
                "ColorPickerV2",
                Some(picker(kind, range)),
                color(output, *i),
            ),
        });
    }
    let since = match sp[..] {
        [.., automatic, previous, version] if recent => format!(
            r#","automaticConfig":{},"prevMoods":{},"moodOutputsVersion":{}"#,
            json_str(automatic),
            json_str(previous),
            json_str(version)
        ),
        _ => String::new(),
    };
    let states = format!(
        r#"{{"jLocked":{},"activeMoods":{},"moodList":{},"activeMoodsNum":{},"favoriteMoods":{},"additionalMoods":{},"circuitNames":{},"daylightConfig":{}{since},"presence":{}}}"#,
        json_str(&locked(&co("Reset")?)?),
        json_str(sp[2]),
        json_str(sp[3]),
        json_str(sp[10]),
        json_str(sp[4]),
        json_str(sp[5]),
        json_str(sp[9]),
        json_str(sp[11]),
        json_str(sp[12]),
    );
    Some((details, states, subs.join(",")))
}

/// The `statistic` of an object that records (`StatsType=`), on an app
/// control of type `ty`. Known for the info displays: every change of a
/// digital one, a value per interval of an analog one; for a presence
/// detector, an hour counter and a room controller. An interval has the
/// same number in both files (8 to 12, the structure file's `frequency`).
fn statistic(el: &Element, ty: &str, lang: Lang) -> Option<String> {
    let name = view(el).name;
    // The first connector is the one recorded, on most.
    let key = match el.attr("Type")? {
        "StateV" => Some("AQ"),
        "PresenceDetector" => Some("OutputActive"),
        "HourCounter" => Some("AQs"),
        _ => None,
    };
    let recorded = el
        .child_elements()
        .find(|c| c.name == "Co" && (key.is_none() || c.attr("K") == key))?
        .attr("U")?;
    Some(match (ty, el.attr("StatsType")?) {
        ("Hourcounter", "5") => format!(
            r#"{{"frequency":5,"outputs":[{{"id":0,"name":"{}","format":"<v.t>","uuid":{},"visuType":2}}]}}"#,
            lang.text("Betriebsstunden")?,
            json_str(recorded)
        ),
        // Temperature, target and mode, which the app names itself.
        ("IRoomControllerV2", "11") => concat!(
            r#"{"frequency":11,"outputs":[{"id":0,"visuType":0},"#,
            r#"{"id":1,"visuType":0},{"id":2,"visuType":0}]}"#
        )
        .to_string(),
        ("InfoOnlyDigital" | "PresenceDetector", "7") => format!(
            r#"{{"frequency":1,"outputs":[{{"id":0,"name":{},"uuid":{},"visuType":1}}]}}"#,
            json_str(&name),
            json_str(recorded)
        ),
        ("InfoOnlyAnalog", interval @ ("8" | "9" | "10" | "11" | "12")) => {
            let display = el.child_elements().filter(|c| c.name == "Display").last();
            let (_, plain) = value_format(&display?.attr_decoded("Unit")?)?;
            format!(
                r#"{{"frequency":{interval},"outputs":[{{"id":0,"name":{},"format":{},"uuid":{},"visuType":0}}]}}"#,
                json_str(&name),
                json_str(&plain),
                json_str(recorded)
            )
        }
        _ => return None,
    })
}

/// The member of a listed control's entry that names what it records, and
/// its value, `None` for an object that records nothing. The outer `None`
/// is a control or a recording kind whose member is not known.
fn recording(el: &Element, control: &str, lang: Lang) -> Option<(&'static str, Option<String>)> {
    let meter_entry = control == "Meter";
    let key = if meter_entry {
        "statisticV2"
    } else {
        "statistic"
    };
    if el.attr("StatsType").is_none() {
        return Some((key, None));
    }
    let value = if meter_entry {
        let co = |k: &str| {
            el.child_elements()
                .find(|c| c.name == "Co" && c.attr("K") == Some(k))
                .and_then(|c| c.attr("U"))
                .map(str::to_string)
        };
        format!(r#"{{"groups":[{}]}}"#, meter(el, &co, lang)?.2?)
    } else {
        statistic(el, control, lang)?
    };
    Some((key, Some(value)))
}

/// A meter's details, states and statistic groups, the groups for one
/// that records (`StatsType="8"`).
type Meter = (String, String, Option<String>);

/// A meter by its settings: the power's name and unit (`PwrN=`, `Un1=`),
/// the total's unit (`Un2=`), and a storage's (`UnSt=`).
fn meter(el: &Element, co: &dyn Fn(&str) -> Option<String>, lang: Lang) -> Option<Meter> {
    let unit = |k: &str| match el.attr_decoded(k).filter(|u| !u.is_empty()) {
        Some(u) => value_format(&u),
        None => Some((String::new(), String::new())),
    };
    let power = el.attr_decoded("PwrN").unwrap_or_default();
    let (actual, actual_stat) = unit("Un1")?;
    let (total, total_stat) = unit("Un2")?;
    let kind = match el.attr("Type")? {
        "MeterDig" | "MeterAbsUni" | "MeterPUni" => "unidirectional",
        "MeterAbsBi" | "MeterPBi" => "bidirectional",
        "MeterAbsSt" | "MeterPSt" => "storage",
        _ => return None,
    };
    let mut details = format!(
        r#"{{"jLockable":false,"type":"{kind}","displayType":0,"actualFormat":{},"totalFormat":{},"powerName":{}"#,
        json_str(&actual),
        json_str(&total),
        json_str(&power)
    );
    // State name → connector, in Loxone Config's order.
    let mut states: Vec<(&str, &str)> = vec![("jLocked", "R"), ("actual", "OPf")];
    let mut storage = None;
    if kind == "unidirectional" {
        states.extend([
            ("total", "OMr"),
            ("totalDay", "ORd"),
            ("totalWeek", "ORw"),
            ("totalMonth", "ORm"),
            ("totalYear", "ORy"),
        ]);
    } else {
        states.extend([("total", "OMr1"), ("totalNeg", "OMr2")]);
        if kind == "storage" {
            let (format, stat) = unit("UnSt")?;
            let max = float(el.attr("MaxLvl").unwrap_or("0"))?;
            details.push_str(&format!(
                r#","storageFormat":{},"storageMax":{}"#,
                json_str(&format),
                max
            ));
            states.push(("storage", "Slvl"));
            storage = Some(stat);
        }
        states.extend([
            ("totalDay", "ORd1"),
            ("totalWeek", "ORw1"),
            ("totalMonth", "ORm1"),
            ("totalYear", "ORy1"),
            ("totalNegDay", "ORd2"),
            ("totalNegWeek", "ORw2"),
            ("totalNegMonth", "ORm2"),
            ("totalNegYear", "ORy2"),
        ]);
    }
    details.push('}');
    let mut out = Vec::new();
    for (name, k) in states {
        let u = co(k)?;
        let u = if name == "jLocked" { locked(&u)? } else { u };
        out.push(format!("{}:{}", json_str(name), json_str(&u)));
    }
    let states = format!("{{{}}}", out.join(","));
    if el.attr("StatsType") != Some("8") {
        return Some((details, states, None));
    }
    let units = (
        actual_stat.as_str(),
        total_stat.as_str(),
        storage.as_deref(),
    );
    let groups = meter_groups(el, kind, &power, units, lang);
    Some((details, states, groups))
}

/// The groups a meter records into (`<statGrp id m acc>`): power, the
/// meter reading(s), the storage level.
fn meter_groups(
    el: &Element,
    kind: &str,
    power: &str,
    (actual, total, storage): (&str, &str, Option<&str>),
    lang: Lang,
) -> Option<String> {
    let point = |title: &str, format: &str, output: &str| {
        format!(
            r#"{{"title":{},"format":{},"output":"{output}"}}"#,
            json_str(title),
            json_str(format)
        )
    };
    let mut groups = Vec::new();
    for g in el.child_elements().filter(|c| c.name == "statGrp") {
        let id = g.attr("id")?;
        let mode: u32 = g.attr("m")?.parse().ok()?;
        let points = match id {
            "1" => point(power, &stat_format(actual)?, "actual"),
            "2" => {
                let (title, format) = (lang.text("Zählerstand")?, stat_format(total)?);
                let used = point(title, &format, "total");
                match kind {
                    "unidirectional" => used,
                    _ => format!("{used},{}", point(title, &format, "totalNeg")),
                }
            }
            "3" => point(
                lang.text("Speicherstand")?,
                &stat_format(storage?)?,
                "storageLevel",
            ),
            _ => return None,
        };
        let acc = match g.attr("acc") {
            None => "",
            Some("true") => r#","accumulated":true"#,
            Some(_) => return None,
        };
        groups.push(format!(
            r#"{{"id":{},"mode":{mode}{acc},"dataPoints":[{points}]}}"#,
            json_str(id)
        ));
    }
    Some(groups.join(","))
}

/// A statistic's number format from a printf one: `%.3fkW` is `0.000kW`.
/// Empty for a value without a unit.
fn stat_format(printf: &str) -> Option<String> {
    if printf.is_empty() {
        return Some(String::new());
    }
    let open = printf.find("%.")?;
    let close = open + printf[open..].find('f')?;
    let digits: usize = printf[open + 2..close].parse().ok()?;
    let number = if digits == 0 {
        "0".to_string()
    } else {
        format!("0.{}", "0".repeat(digits))
    };
    Some(format!(
        "{}{number}{}",
        &printf[..open],
        &printf[close + 1..]
    ))
}

/// The display shows the state only, with no settings beyond its type and
/// unit (texts or colours of its own are not known).
fn state_only(display: Option<&Element>) -> bool {
    display.is_some_and(|d| {
        d.attr("StateOnly") == Some("true")
            && d.attrs
                .iter()
                .all(|a| ["Type", "Unit", "StateOnly"].contains(&a.name.as_str()))
    })
}

/// The app's printf format of a display unit: `<v>` is `%.0f`, `<v.N>`
/// is `%.Nf`, the rest is literal. As the entry's `format` (`%` doubled)
/// and as the statistic's (`%` as it is).
fn value_format(unit: &str) -> Option<(String, String)> {
    let open = unit.find("<v")?;
    let close = open + unit[open..].find('>')?;
    let digits = match &unit[open + 2..close] {
        "" => "0",
        d => d
            .strip_prefix('.')
            .filter(|d| d.len() == 1 && d.bytes().all(|b| b.is_ascii_digit()))?,
    };
    let (before, after) = (&unit[..open], &unit[close + 1..]);
    if before.contains('<') || after.contains('<') {
        return None;
    }
    let value = format!("%.{digits}f");
    Some((
        format!(
            "{}{value}{}",
            before.replace('%', "%%"),
            after.replace('%', "%%")
        ),
        format!("{before}{value}{after}"),
    ))
}

/// A number setting as Loxone Config writes it: `2` is `2.000`.
fn float(value: &str) -> Option<String> {
    let v: f64 = value.parse().ok()?;
    v.is_finite().then(|| format!("{v:.3}"))
}

/// The `jLocked` state of a block: its `Reset` connector with the top bit
/// of the first byte set.
fn locked(reset: &str) -> Option<String> {
    let first = u8::from_str_radix(reset.get(..2)?, 16).ok()?;
    Some(format!("{:02x}{}", first | 0x80, &reset[2..]))
}

/// The members of `details` a block with a history in the app has
/// (`<COHist>`): Loxone Config 17.3 gives most controls one, older releases
/// a few.
fn history(el: &Element) -> Option<String> {
    let Some(h) = el.child_elements().find(|c| c.name == "COHist") else {
        return Some(String::new());
    };
    let n: u32 = h.attr("TRK_NE")?.parse().ok()?;
    Some(format!(r#","controlHistory":true,"hasHistory":{n}"#))
}

/// Whether a wire ends at the connector.
fn wired(el: &Element, key: &str) -> bool {
    el.child_elements()
        .filter(|c| c.name == "Co" && c.attr("K") == Some(key))
        .any(|c| c.child_elements().any(|i| i.name == "In"))
}

/// What the catalogue takes from an object for every control type.
struct AppView {
    /// `Desc=` when set, else the title
    name: String,
    room: Option<String>,
    cat: Option<String>,
    favorite: bool,
    /// `<IoData Rating=…>`, the stars in the app
    rating: u32,
    /// `NTXT=`: a hint text
    hint: bool,
    /// `<IoData VisuPwd=…>`: the app asks for the visualization password
    secured: bool,
}

fn view(el: &Element) -> AppView {
    let io = el.child_elements().find(|c| c.name == "IoData");
    let io_attr = |k: &str| {
        io.and_then(|io| io.attr(k))
            .filter(|v| !v.is_empty())
            .map(str::to_ascii_lowercase)
    };
    let name = el
        .attr_decoded("Desc")
        .filter(|d| !d.is_empty())
        .or_else(|| el.attr_decoded("Title"))
        .unwrap_or_default()
        .into_owned();
    AppView {
        name,
        room: io_attr("Pr"),
        cat: io_attr("Cr"),
        favorite: io.and_then(|io| io.attr("UseInFav")) == Some("true"),
        hint: el.attr("NTXT").is_some_and(|t| !t.is_empty()),
        secured: io.and_then(|io| io.attr("VisuPwd")) == Some("true"),
        rating: io
            .and_then(|io| io.attr("Rating"))
            .and_then(|r| r.parse().ok())
            .unwrap_or(0),
    }
}

/// The objects of a document as the catalogue sees them.
struct Objects<'d> {
    /// The language of the texts Loxone Config adds.
    lang: Lang,
    /// The project's currency (`Currency=`).
    currency: Option<&'d str>,
    /// Lowercase UUID → the object shown in the app (`<IoData
    /// Visu="true">`), in document order. The first object with an
    /// `<IoData>` wins (an `InputRef` twin shares the UUID).
    shown_in_order: Vec<(String, &'d Element)>,
    shown: BTreeMap<String, usize>,
    /// Lowercase UUID → the object, for every object of the program.
    by_uuid: BTreeMap<String, &'d Element>,
    /// The UUIDs an `InputRef` names (`Ref=`): virtual inputs a page uses.
    referenced: BTreeSet<String>,
    /// Lowercase output UUID → the colour range (`TWMIN`, `TWMAX`) of the
    /// colour actuator an `OutputRef` on it drives, `None` for one without.
    tw: BTreeMap<String, Option<(u32, u32)>>,
    /// The outputs an analog `OutputRef` takes.
    analog_sink: BTreeSet<String>,
    /// Every output a wire starts at.
    taken: BTreeSet<String>,
    /// Lowercase connector UUID → the object that has it; for the
    /// connector of an `InputRef`, the object it stands for.
    owner: BTreeMap<String, &'d Element>,
}

impl<'d> Objects<'d> {
    fn of(doc: &'d LoxoneDoc) -> Self {
        let mut out = Objects {
            lang: Lang::German,
            currency: None,
            shown_in_order: Vec::new(),
            shown: BTreeMap::new(),
            by_uuid: BTreeMap::new(),
            referenced: BTreeSet::new(),
            tw: BTreeMap::new(),
            analog_sink: BTreeSet::new(),
            taken: BTreeSet::new(),
            owner: BTreeMap::new(),
        };
        let mut output_refs: Vec<&'d Element> = Vec::new();
        let mut objects: Vec<&'d Element> = Vec::new();
        let mut seen = BTreeSet::new();
        for o in doc.objects() {
            let uuid = o.uuid.to_ascii_lowercase();
            let Some(el) = doc.element_at(&o.path) else {
                continue;
            };
            out.by_uuid.entry(uuid.clone()).or_insert(el);
            objects.push(el);
            if o.block_type == "Document" {
                out.currency = el.attr("Currency");
            }
            if o.block_type == "OutputRef" {
                output_refs.push(el);
            }
            if o.block_type == "InputRef"
                && let Some(r) = el.attr("Ref")
            {
                out.referenced.insert(r.to_ascii_lowercase());
            }
            let Some(io) = el.child_elements().find(|c| c.name == "IoData") else {
                continue;
            };
            if !seen.insert(uuid.clone()) {
                continue;
            }
            // The meter an energy flow monitor keeps for the rest is within
            // the monitor's entry.
            let within = o.path.split_last().and_then(|(_, p)| doc.element_at(p));
            if within.is_some_and(|p| p.attr("Type") == Some("EFM")) {
                continue;
            }
            if io.attr("Visu") == Some("true") {
                out.shown.insert(uuid.clone(), out.shown_in_order.len());
                out.shown_in_order.push((uuid, el));
            }
        }
        for r in output_refs {
            let target = r
                .attr("Ref")
                .and_then(|t| out.by_uuid.get(&t.to_ascii_lowercase()));
            let color = target.filter(|t| t.attr("CCap").is_some());
            let range = color.and_then(|t| {
                Some((
                    t.attr("TWMIN")?.parse().ok()?,
                    t.attr("TWMAX")?.parse().ok()?,
                ))
            });
            let analog = r.attr("Analog") == Some("true");
            for input in r
                .child_elements()
                .filter(|c| c.name == "Co")
                .flat_map(|c| c.child_elements().filter(|i| i.name == "In"))
                .filter_map(|i| i.attr("Input"))
            {
                let input = input.to_ascii_lowercase();
                if color.is_some() {
                    let known = out.tw.entry(input.clone()).or_default();
                    *known = known.or(range);
                }
                if analog {
                    out.analog_sink.insert(input);
                }
            }
        }
        for el in objects {
            let source = match el.attr("Type") {
                Some("InputRef") => el
                    .attr("Ref")
                    .and_then(|r| out.by_uuid.get(&r.to_ascii_lowercase()))
                    .copied(),
                _ => Some(el),
            };
            for co in el.child_elements().filter(|c| c.name == "Co") {
                if let (Some(u), Some(source)) = (co.attr("U"), source) {
                    out.owner.entry(u.to_ascii_lowercase()).or_insert(source);
                }
                out.taken.extend(
                    co.child_elements()
                        .filter_map(|i| i.attr("Input"))
                        .map(str::to_ascii_lowercase),
                );
            }
        }
        out
    }

    fn shown(&self, uuid: &str) -> Option<&'d Element> {
        self.shown.get(uuid).map(|&i| self.shown_in_order[i].1)
    }
}

/// A central block's `details.controls`: its members (`rec=`) in order,
/// numbered from 0.
fn central_controls(rec: &str) -> String {
    let members: Vec<String> = rec
        .split(',')
        .filter(|u| !u.is_empty())
        .enumerate()
        .map(|(i, u)| format!(r#"{{"id":{i},"uuid":{}}}"#, json_str(u)))
        .collect();
    format!("[{}]", members.join(","))
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).expect("a string serializes")
}

/// A member of a JSON object in the text: its decoded key, the span from
/// the key's opening quote to the end of the value, and the value's span.
struct Member {
    key: String,
    span: Range<usize>,
    value: Range<usize>,
}

/// The members of the object whose `{` is at `open`, and the index of its
/// `}`.
fn object(s: &str, open: usize) -> Result<(Vec<Member>, usize), String> {
    let b = s.as_bytes();
    let bad = |at: usize| format!("{MEMBER}: unexpected input at byte {at}");
    if b.get(open) != Some(&b'{') {
        return Err(bad(open));
    }
    let mut out = Vec::new();
    let mut i = skip_ws(s, open + 1);
    if b.get(i) == Some(&b'}') {
        return Ok((out, i));
    }
    loop {
        let key_start = i;
        let key_end = value_end(s, i)?;
        let key: String = serde_json::from_str(&s[key_start..key_end]).map_err(|_| bad(i))?;
        i = skip_ws(s, key_end);
        if b.get(i) != Some(&b':') {
            return Err(bad(i));
        }
        let start = skip_ws(s, i + 1);
        let end = value_end(s, start)?;
        out.push(Member {
            key,
            span: key_start..end,
            value: start..end,
        });
        i = skip_ws(s, end);
        match b.get(i) {
            Some(b',') => i = skip_ws(s, i + 1),
            Some(b'}') => return Ok((out, i)),
            _ => return Err(bad(i)),
        }
    }
}

/// Where the JSON value starting at `i` ends.
fn value_end(s: &str, i: usize) -> Result<usize, String> {
    let b = s.as_bytes();
    let bad = |at: usize| format!("{MEMBER}: unexpected input at byte {at}");
    match b.get(i) {
        Some(b'"') => {
            let mut j = i + 1;
            while j < b.len() {
                match b[j] {
                    b'\\' => j += 2,
                    b'"' => return Ok(j + 1),
                    _ => j += 1,
                }
            }
            Err(bad(i))
        }
        Some(b'{') | Some(b'[') => {
            let mut depth = 0usize;
            let mut j = i;
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = value_end(s, j)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            Err(bad(i))
        }
        Some(_) => {
            let mut j = i;
            while j < b.len() && !matches!(b[j], b',' | b'}' | b']') && !b[j].is_ascii_whitespace()
            {
                j += 1;
            }
            if j == i { Err(bad(i)) } else { Ok(j) }
        }
        None => Err(bad(i)),
    }
}

/// The string values of the `"format"` members anywhere in `range`.
fn format_values(s: &str, range: Range<usize>) -> Vec<Range<usize>> {
    const KEY: &str = "\"format\"";
    let mut out = Vec::new();
    let mut from = range.start;
    while let Some(at) = s[from..range.end].find(KEY).map(|i| from + i) {
        from = at + KEY.len();
        // A key, not the tail of an escaped string.
        if s[..at].ends_with('\\') {
            continue;
        }
        let colon = skip_ws(s, from);
        if s.as_bytes().get(colon) != Some(&b':') {
            continue;
        }
        let start = skip_ws(s, colon + 1);
        if s.as_bytes().get(start) == Some(&b'"')
            && let Ok(end) = value_end(s, start)
            && end <= range.end
        {
            out.push(start..end);
            from = end;
        }
    }
    out
}

fn skip_ws(s: &str, mut i: usize) -> usize {
    let b = s.as_bytes();
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// The spans that remove the members `removed` (indexes) from their
/// object, commas included: a run at the start up to the first member that
/// stays, every other one with the comma before it.
fn removal_spans<'a>(
    all: &'a [Member],
    removed: &'a BTreeSet<usize>,
) -> impl Iterator<Item = Range<usize>> + 'a {
    let first_kept = (0..all.len()).find(|i| !removed.contains(i));
    let prefix = match first_kept {
        Some(0) => None,
        Some(k) => Some(all[0].span.start..all[k].span.start),
        None => all
            .first()
            .map(|f| f.span.start..all[all.len() - 1].span.end),
    };
    let rest = removed
        .iter()
        .filter(move |&&i| first_kept.is_some_and(|k| i > k))
        .map(move |&i| all[i - 1].span.end..all[i].span.end);
    prefix.into_iter().chain(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: &str = "0f000000-0000-00a1-ffff000000000000";
    const ROOM2: &str = "0f000000-0000-00a2-ffff000000000000";
    const CAT: &str = "0f000000-0000-00b1-ffff000000000000";
    const BUTTON: &str = "0f000000-0000-0002-ffff000000000000";
    const INPUT: &str = "0f000000-0000-0003-ffff000000000000";
    const NEW: &str = "0f000000-0000-0004-ffff000000000000";
    const NOW: &str = "2026-10-30 21:00:00";

    /// A push button (shown as a switch) and a virtual input; `extra` goes
    /// on the page.
    fn doc(title: &str, room: &str, extra: &str) -> LoxoneDoc {
        LoxoneDoc::parse(
            format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<ControlList>
	<C Type="Document" V="178" U="0f000000-0000-0000-ffff000000000000">
		<C Type="VirtualInCaption" U="0f000000-0000-0010-ffff000000000000">
			<C Type="VirtualIn" U="{INPUT}" Title="Eingang" Analog="false">
				<Co K="Q" U="0f000000-0000-0011-00ff000000000000"/>
				<IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/>
				<Display Type="1" Unit="&lt;v.1&gt;" StateOnly="true"/>
			</C>
		</C>
		<C Type="Page" U="0f000000-0000-0001-ffff000000000000" Title="Licht">
			<C Type="InputRef" U="0f000000-0000-0012-ffff000000000000" Ref="{INPUT}"/>
			<C Type="PushButton" U="{BUTTON}" Title="{title}" SpStates="0f000000-0000-0020-ffff000000000000,0f000000-0000-0021-ffff000000000000,0f000000-0000-0022-ffff000000000000">
				<Co K="Reset" U="0f000000-0000-0023-02ff000000000000"/>
				<Co K="Q" U="0f000000-0000-0024-05ff000000000000"/>
				<IoData Visu="true" Pr="{room}" Cr="{CAT}"/>
				<Display Type="1" Unit="&lt;v.1&gt;"/>
			</C>
			{extra}
		</C>
	</C>
</ControlList>
"#
            )
            .as_bytes(),
        )
        .unwrap()
    }

    /// What Loxone Config writes for `doc("Licht", ROOM, "")`.
    fn catalogue(also: &str) -> String {
        format!(
            "\u{feff}{{\"lastModified\":\"2026-10-29 17:15:28\",\"msInfo\":{{\"latitude\":48.343000}},\
             \"rooms\":{{\"{ROOM}\":{{\"name\":\"Küche\"}},\"{ROOM2}\":{{\"name\":\"Bad\"}}}},\"cats\":{{\"{CAT}\":{{}}}},\
             \"controls\":{{\"U:{INPUT}\":{{\"name\":\"Eingang\",\"type\":\"InfoOnlyDigital\",\
             \"uuidAction\":\"{INPUT}\",\"room\":\"{ROOM}\",\"cat\":\"{CAT}\",\"defaultRating\":0,\
             \"isFavorite\":false,\"isSecured\":false,\"defaultIcon\":null,\"restrictions\":0,\
             \"details\":{{\"jLockable\":false,\"text\":{{\"off\":\"Aus\",\"on\":\"Ein\"}},\
             \"color\":{{\"off\":\"#FF0054\",\"on\":\"#8DFF70\"}}}},\"states\":{{\"active\":\"{INPUT}\"}}}},\
             \"U:{BUTTON}\":{{\"name\":\"Licht\",\"type\":\"Switch\",\"uuidAction\":\"{BUTTON}\",\
             \"room\":\"{ROOM}\",\"cat\":\"{CAT}\",\"defaultRating\":0,\"isFavorite\":false,\
             \"isSecured\":false,\"defaultIcon\":null,\"restrictions\":0,\"details\":{{\"jLockable\":true}},\
             \"states\":{{\"jLocked\":\"8f000000-0000-0023-02ff000000000000\",\
             \"active\":\"0f000000-0000-0024-05ff000000000000\",\
             \"lockedOn\":\"0f000000-0000-0022-ffff000000000000\"}}}}{also}}}}}"
        )
    }

    fn whats(u: &Update) -> (Vec<&str>, Vec<&str>) {
        (
            u.applied.iter().map(|c| c.what.as_str()).collect(),
            u.left.iter().map(|c| c.what.as_str()).collect(),
        )
    }

    #[test]
    fn the_generated_entries_are_loxone_configs() {
        // Hidden, then shown again: the entries come back as they were.
        let shown = doc("Licht", ROOM, "");
        let hidden = LoxoneDoc::parse(
            &String::from_utf8(shown.to_bytes())
                .unwrap()
                .replace("Visu=\"true\"", "Visu=\"false\"")
                .into_bytes(),
        )
        .unwrap();
        let cat = catalogue("");
        let gone = update(&cat, &shown, &hidden, NOW).unwrap();
        assert_eq!(
            whats(&gone).0,
            ["hidden from the app", "hidden from the app"]
        );
        assert!(gone.text.contains("\"controls\":{}"), "{}", gone.text);
        let back = update(&gone.text, &hidden, &shown, NOW).unwrap();
        assert_eq!(whats(&back).0, ["added to the app", "added to the app"]);
        let cat_now = cat.replace("2026-10-29 17:15:28", NOW);
        let (a, b): (Value, Value) = (
            serde_json::from_str(&back.text[3..]).unwrap(),
            serde_json::from_str(&cat_now[3..]).unwrap(),
        );
        assert_eq!(a, b);
        // In document order, as text: the button's entry is Loxone Config's.
        let button = cat.find(&format!("\"U:{BUTTON}\"")).unwrap();
        assert!(back.text.ends_with(&cat[button..]), "{}", back.text);
    }

    #[test]
    fn operating_modes_follow_the_program() {
        let mode = |n: i64, title: &str| {
            format!(
                r#"<C Type="Mode" U="0f000000-0000-00c{}-ffff000000000000" Title="{title}" Mode="{n}"/>"#,
                n.unsigned_abs()
            )
        };
        let live = doc("Licht", ROOM, &mode(-1, "Party"));
        let cat = catalogue("").replace(
            ",\"controls\"",
            ",\"operatingModes\":{\"0\":\"Feiertag\",\"-1\":\"Party\"},\"controls\"",
        );
        // A new mode is listed after the others.
        let added = doc("Licht", ROOM, &(mode(-1, "Party") + &mode(-2, "Probe")));
        let u = update(&cat, &live, &added, NOW).unwrap();
        assert_eq!(whats(&u).0, ["operating mode added to the app"]);
        assert!(
            u.text.contains(
                "\"operatingModes\":{\"0\":\"Feiertag\",\"-1\":\"Party\",\"-2\":\"Probe\"}"
            ),
            "{}",
            u.text
        );
        assert!(u.text.contains(NOW));
        // Renamed, then deleted.
        let renamed = doc("Licht", ROOM, &(mode(-1, "Fest") + &mode(-2, "Probe")));
        let r = update(&u.text, &added, &renamed, NOW).unwrap();
        assert_eq!(whats(&r).0, ["operating mode renamed \"Party\" → \"Fest\""]);
        assert!(r.text.contains("\"-1\":\"Fest\""), "{}", r.text);
        let back = update(&u.text, &added, &live, NOW).unwrap();
        assert_eq!(whats(&back).0, ["operating mode deleted"]);
        assert!(
            back.text
                .contains("\"operatingModes\":{\"0\":\"Feiertag\",\"-1\":\"Party\"}")
        );
        // Nothing changed: the catalogue as it was.
        assert_eq!(update(&cat, &live, &live, NOW).unwrap().text, cat);
        // A mode an older push left out of the catalogue is listed.
        let healed = update(&cat, &added, &added, NOW).unwrap();
        assert_eq!(whats(&healed).0, ["operating mode added to the app"]);
        assert!(healed.text.contains("\"-2\":\"Probe\""), "{}", healed.text);
    }

    /// The entry of the one object of type `ty` in a page holding `xml`.
    fn entry_of(ty: &str, xml: &str) -> Option<String> {
        let d = doc("Licht", ROOM, xml);
        let o = d.objects().into_iter().find(|o| o.block_type == ty)?;
        entry(d.element_at(&o.path)?, &Objects::of(&d))
    }

    /// The tail of an entry after `restrictions` (what the type decides).
    fn tail(e: &str) -> &str {
        &e[e.find("\"details\"").unwrap()..]
    }

    /// Connectors `K` with UUIDs `1f000000-0000-00NN-NNff000000000000`.
    fn cos(keys: &[&str]) -> String {
        keys.iter()
            .enumerate()
            .map(|(i, k)| {
                format!(r#"<Co K="{k}" U="1f000000-0000-00{i:02x}-{i:02x}ff000000000000"/>"#)
            })
            .collect()
    }

    #[test]
    fn meters_and_central_blocks_follow_loxone_config() {
        let io = format!(r#"<IoData Visu="true" Pr="{ROOM}" Cr="{CAT}" Rating="2"/>"#);
        let meter = |ty: &str, attrs: &str, keys: &[&str], groups: &str| {
            entry_of(
                ty,
                &format!(
                    r#"<C Type="{ty}" U="{NEW}" Title="Zähler" PwrN="Leistung" Un1="&lt;v.3&gt;kW"{attrs} StatsType="8">{}{io}{groups}</C>"#,
                    cos(keys)
                ),
            )
        };
        let uni = meter(
            "MeterDig",
            "",
            &["A", "R", "OPf", "OMr", "ORd", "ORw", "ORm", "ORy"],
            r#"<statGrp id="1" m="1"/><statGrp id="2" m="11" acc="true"/>"#,
        )
        .unwrap();
        assert!(uni.contains(r#""type":"Meter""#));
        assert!(uni.contains(r#""defaultRating":2,"#));
        assert!(uni.contains(r#""defaultIcon":null,"#));
        assert!(uni.ends_with(
            r#""details":{"jLockable":false,"type":"unidirectional","displayType":0,"actualFormat":"%.3fkW","totalFormat":"","powerName":"Leistung"},"states":{"jLocked":"9f000000-0000-0001-01ff000000000000","actual":"1f000000-0000-0002-02ff000000000000","total":"1f000000-0000-0003-03ff000000000000","totalDay":"1f000000-0000-0004-04ff000000000000","totalWeek":"1f000000-0000-0005-05ff000000000000","totalMonth":"1f000000-0000-0006-06ff000000000000","totalYear":"1f000000-0000-0007-07ff000000000000"},"statisticV2":{"groups":[{"id":"1","mode":1,"dataPoints":[{"title":"Leistung","format":"0.000kW","output":"actual"}]},{"id":"2","mode":11,"accumulated":true,"dataPoints":[{"title":"Zählerstand","format":"","output":"total"}]}]}}"#
        ));
        let bi_keys = [
            "R", "OPf", "OMr1", "OMr2", "Slvl", "ORd1", "ORw1", "ORm1", "ORy1", "ORd2", "ORw2",
            "ORm2", "ORy2",
        ];
        let st = meter(
            "MeterAbsSt",
            r#" UnSt="&lt;v&gt;%" MaxLvl="100""#,
            &bi_keys,
            r#"<statGrp id="1" m="12"/><statGrp id="2" m="11" acc="true"/><statGrp id="3" m="11"/>"#,
        )
        .unwrap();
        assert!(st.contains(r#""type":"storage","#));
        assert!(st.contains(r#""storageFormat":"%.0f%%","storageMax":100.000}"#));
        assert!(st.contains(r#""storage":"1f000000-0000-0004-04ff000000000000","totalDay""#));
        assert!(st.contains(r#"{"title":"Zählerstand","format":"","output":"totalNeg"}"#));
        assert!(st.contains(
            r#"{"id":"3","mode":11,"dataPoints":[{"title":"Speicherstand","format":"0%","output":"storageLevel"}]}"#
        ));
        let bi = meter(
            "MeterAbsBi",
            "",
            &bi_keys,
            r#"<statGrp id="1" m="12"/><statGrp id="2" m="11" acc="true"/>"#,
        )
        .unwrap();
        assert!(bi.contains(r#""type":"bidirectional","#));
        assert!(bi.contains(r#""totalNegYear":"1f000000-0000-000c-0cff000000000000""#));
        // A unit of its own for the total is not known.
        assert_eq!(
            meter("MeterDig", r#" Un2="&lt;v&gt;kWh""#, &["R"], ""),
            None
        );
        assert_eq!(stat_format("%.0f%"), Some("0%".to_string()));

        // A central block lists its members; one without is not known.
        let central = |ty: &str, rec: &str, sp: &str, keys: &[&str]| {
            entry_of(
                ty,
                &format!(
                    r#"<C Type="{ty}" U="{NEW}" Title="Zentral"{rec} SpStates="{sp}">{}{io}</C>"#,
                    cos(keys)
                ),
            )
        };
        let shade = central(
            "CentralShade",
            r#" rec="aa000000-0000-0000-ffff000000000000,bb000000-0000-0000-ffff000000000000""#,
            "e0000000-0000-0000-ffff000000000000,e1000000-0000-0000-ffff000000000000",
            &["Stop"],
        )
        .unwrap();
        assert!(!shade.contains("defaultIcon"));
        assert!(shade.ends_with(
            r#""details":{"jLockable":true,"controls":[{"id":0,"uuid":"aa000000-0000-0000-ffff000000000000"},{"id":1,"uuid":"bb000000-0000-0000-ffff000000000000"}],"parameterConnections":0},"states":{"jLocked":"9f000000-0000-0000-00ff000000000000","events":"e0000000-0000-0000-ffff000000000000","safetyActive":"e1000000-0000-0000-ffff000000000000"}}"#
        ));
        let light = central(
            "CentralLight",
            r#" rec="aa000000-0000-0000-ffff000000000000""#,
            "e0000000-0000-0000-ffff000000000000",
            &["Reset"],
        )
        .unwrap();
        assert!(light.contains(r#""type":"CentralLightController""#));
        let empty = central(
            "CentralLight",
            "",
            "e0000000-0000-0000-ffff000000000000",
            &["Reset"],
        )
        .unwrap();
        assert!(empty.contains(r#""controls":[],"parameterConnections":0"#));
    }

    #[test]
    fn light_controllers_list_their_circuits_and_masters() {
        let io = format!(r#"<IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/>"#);
        let list = |tag: &str, n: usize| {
            (0..n)
                .map(|i| format!("{tag}0000000-0000-00{i:02x}-ffff000000000000"))
                .collect::<Vec<_>>()
                .join(",")
        };
        // An RGB circuit on a tunable white actuator and a switched one;
        // the movement switches on the second mood.
        let lc = |names: &str, q2: &str, extra: &str| {
            entry_of(
                "LightController2",
                &format!(
                    r#"<C Type="LightController2" U="{NEW}" Title="Licht" {names} SpStates="{}" uuidSeqencing="{}" uuidSeqenceIx="{}">{}<COHist TRK_NE="20"/><LightscenesC><LightsceneC Title="Aus" Q1="0" Q2="0"/><LightsceneC Title="Bewegung" Move="true" Q1="0" Q2="{q2}"/></LightscenesC>{io}</C>
                    <C Type="TreeAactor" U="2f000000-0000-0000-ffff000000000000" TWMIN="2000" TWMAX="6000" CCap="31"/>
                    <C Type="OutputRef" U="2f000000-0000-0001-ffff000000000000" Ref="2f000000-0000-0000-ffff000000000000"><Co K="AI" U="2f000000-0000-0002-00ff000000000000"><In Input="1f000000-0000-0002-02ff000000000000"/></Co></C>{extra}"#,
                    list("e", 13),
                    list("a", 20),
                    list("b", 20),
                    cos(&["Reset", "Step", "AQ1", "AQ2", "AQ19", "AQ20"]),
                ),
            )
        };
        let both = lc(r#"NameAI0="Farbe" CapAI0="31" NameAI1="Spots""#, "1", "").unwrap();
        assert!(both.contains(r#""type":"LightControllerV2""#));
        assert!(!both.contains("defaultIcon"));
        assert!(both.contains(
            r#""details":{"jLockable":true,"controlHistory":true,"hasHistory":20,"movementScene":2,"masterValue":"0f000000-0000-0004-ffff000000000000/masterValue"},"states":{"jLocked":"9f000000-0000-0000-00ff000000000000","activeMoods":"e0000000-0000-0002-ffff000000000000","moodList":"e0000000-0000-0003-ffff000000000000","activeMoodsNum":"e0000000-0000-000a-ffff000000000000","#
        ));
        assert!(both.contains(
            r#""0f000000-0000-0004-ffff000000000000/masterValue":{"name":"Master-Helligkeit","type":"Dimmer","uuidAction":"0f000000-0000-0004-ffff000000000000/masterValue","defaultRating":0,"isFavorite":false,"isSecured":false,"restrictions":0,"states":{"position":"1f000000-0000-0005-05ff000000000000","min":"e0000000-0000-0007-ffff000000000000","max":"e0000000-0000-0008-ffff000000000000","step":"1f000000-0000-0001-01ff000000000000"}}"#
        ));
        assert!(both.contains(
            r#""details":{"pickerType":"Rgb","TWMin":2000,"TWMax":6000},"states":{"color":"1f000000-0000-0002-02ff000000000000","sequence":"a0000000-0000-0000-ffff000000000000","sequenceColorIdx":"b0000000-0000-0000-ffff000000000000"}}"#
        ));
        assert!(both.ends_with(
            r#""0f000000-0000-0004-ffff000000000000/AI2":{"name":"Spots","type":"Switch","uuidAction":"0f000000-0000-0004-ffff000000000000/AI2","defaultRating":0,"isFavorite":false,"isSecured":false,"restrictions":0,"states":{"active":"1f000000-0000-0003-03ff000000000000"}}}}"#
        ));
        assert!(!both.contains("masterColor"));

        // Two colours: a master colour over their range too (2200 K without
        // an actuator); two switches: a master switch.
        let colours = lc(
            r#"NameAI0="A" CapAI0="31" NameAI1="B" CapAI1="80""#,
            "1",
            "",
        )
        .unwrap();
        assert!(colours.contains(
            r#""name":"Master-Farbe","type":"ColorPickerV2","uuidAction":"0f000000-0000-0004-ffff000000000000/masterColor","defaultRating":0,"isFavorite":false,"isSecured":false,"restrictions":0,"details":{"pickerType":"Rgb","TWMin":2000,"TWMax":6500},"states":{"color":"1f000000-0000-0004-04ff000000000000","sequence":"a0000000-0000-0012-ffff000000000000""#
        ));
        assert!(colours.contains(r#""pickerType":"TunableWhite","TWMin":2200,"TWMax":6500"#));
        let switches = lc(r#"NameAI0="A" NameAI1="B""#, "1", "").unwrap();
        assert!(switches.contains(r#""name":"Master-Schalter","type":"Switch""#));
        // One circuit: no master.
        let one = lc(r#"NameAI1="B""#, "1", "").unwrap();
        assert!(!one.contains("master"));

        // Not known: a mood giving a switched output a value, an analog
        // output on a switched circuit, another capability.
        assert_eq!(lc(r#"NameAI1="B""#, "50", ""), None);
        assert_eq!(
            lc(
                r#"NameAI1="B""#,
                "1",
                r#"<C Type="OutputRef" U="2f000000-0000-0003-ffff000000000000" Analog="true"><Co K="AI" U="2f000000-0000-0004-00ff000000000000"><In Input="1f000000-0000-0003-03ff000000000000"/></Co></C>"#
            ),
            None
        );
        assert_eq!(lc(r#"NameAI0="A" CapAI0="7""#, "1", ""), None);
    }

    /// A controller with a switched circuit and a Lumitech one, whose
    /// moods carry the Lumitech prefix on `Q2`.
    fn lumitech(names: &str) -> String {
        let list = |tag: &str, n: usize| {
            (0..n)
                .map(|i| format!("{tag}0000000-0000-00{i:02x}-ffff000000000000"))
                .collect::<Vec<_>>()
                .join(",")
        };
        let (off, on) = (5u32 << 28, (5u32 << 28) + 201_002_700);
        format!(
            r#"<C Type="LightController2" U="{NEW}" Title="Licht" {names} SpStates="{}" uuidSeqencing="{}" uuidSeqenceIx="{}">{}<COHist TRK_NE="20"/><LightscenesC><LightsceneC Title="Aus" Q1="0" Q2="{off}"/><LightsceneC Title="Bewegung" Move="true" Q1="1" Q2="{on}"/></LightscenesC><IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/></C>"#,
            list("e", 17),
            list("a", 20),
            list("b", 20),
            cos(&["Reset", "Step", "AQ1", "AQ2", "AQ19", "AQ20"]),
        )
    }

    #[test]
    fn a_named_lumitech_circuit_is_a_colour_picker() {
        let e = entry_of(
            "LightController2",
            &lumitech(r#"NameAI0="Spots" NameAI1="Hue""#),
        )
        .unwrap();
        assert!(e.ends_with(
            r#""0f000000-0000-0004-ffff000000000000/AI2":{"name":"Hue","type":"ColorPickerV2","uuidAction":"0f000000-0000-0004-ffff000000000000/AI2","defaultRating":0,"isFavorite":false,"isSecured":false,"restrictions":0,"details":{"pickerType":"Lumitech","TWMin":1000,"TWMax":16000},"states":{"color":"1f000000-0000-0003-03ff000000000000","sequence":"a0000000-0000-0001-ffff000000000000","sequenceColorIdx":"b0000000-0000-0001-ffff000000000000"}}}}"#
        ));
        // Next to a switch: the master is a dimmer, as with any colour.
        assert!(e.contains(r#""name":"Master-Helligkeit","type":"Dimmer""#));
        assert!(!e.contains("masterColor"));
        // Only such circuits, on no actuator: a master colour whose range
        // is still the ends it starts from.
        let alone = with_q3(&lumitech(r#"NameAI1="Hue" NameAI2="Hue 2""#)).replace(
            r#"<Co K="AQ19""#,
            r#"<Co K="AQ3" U="3f000000-0000-0003-03ff000000000000"/><Co K="AQ19""#,
        );
        let master = entry_of("LightController2", &alone).unwrap();
        assert!(master.contains(r#""pickerType":"Rgb","TWMin":16000,"TWMax":0"#));
        // Before 17.3 the range was another.
        let older = lumitech(r#"NameAI0="Spots" NameAI1="Hue""#)
            .replace(",e0000000-0000-0010-ffff000000000000", "");
        let older = entry_of("LightController2", &older).unwrap();
        assert!(older.contains(r#""pickerType":"Lumitech","TWMin":2200,"TWMax":6500"#));
        // A mood without the prefix: not a Lumitech circuit.
        let mixed = lumitech(r#"NameAI0="Spots" NameAI1="Hue""#).replace(
            &format!(r#"Q2="{}"/><LightsceneC Title="Bew"#, 5u32 << 28),
            r#"Q2="0"/><LightsceneC Title="Bew"#,
        );
        assert_eq!(entry_of("LightController2", &mixed), None);
    }

    /// Gives every mood of [`lumitech`] the value of `Q2` on `Q3` too.
    fn with_q3(xml: &str) -> String {
        xml.split("<LightsceneC ")
            .map(|part| match part.split_once(" Q2=\"") {
                Some((head, rest)) => {
                    let (value, rest) = rest.split_once('"').unwrap();
                    format!("{head} Q2=\"{value}\" Q3=\"{value}\"{rest}")
                }
                None => part.to_string(),
            })
            .collect::<Vec<_>>()
            .join("<LightsceneC ")
    }

    #[test]
    fn a_dimmer_circuit_has_the_controllers_limits() {
        let dimmer = |q: u32| {
            lumitech(r#"NameAI0="Spots" NameAI1="Tisch""#)
                .replace(
                    &format!(r#"Q2="{}""#, 5u32 << 28),
                    &format!(r#"Q2="{}""#, 1u32 << 28),
                )
                .replace(
                    &format!(r#"Q2="{}""#, (5u32 << 28) + 201_002_700),
                    &format!(r#"Q2="{q}""#),
                )
                .replace(
                    r#"<Co K="AQ1""#,
                    r#"<Co K="Min" U="4f000000-0000-0001-01ff000000000000"/><Co K="Max" U="4f000000-0000-0002-02ff000000000000"/><Co K="AQ1""#,
                )
        };
        // The output drives an actuator.
        let wired = r#"<C Type="Memory" U="2f000000-0000-0003-ffff000000000000"><Co K="In" U="2f000000-0000-0004-00ff000000000000"><In Input="1f000000-0000-0003-03ff000000000000"/></Co></C>"#;
        let xml = dimmer((1 << 28) + 30);
        let e = entry_of("LightController2", &format!("{xml}{wired}")).unwrap();
        assert!(e.contains(
            r#""name":"Tisch","type":"Dimmer","uuidAction":"0f000000-0000-0004-ffff000000000000/AI2","defaultRating":0,"isFavorite":false,"isSecured":false,"restrictions":0,"states":{"position":"1f000000-0000-0003-03ff000000000000","min":"4f000000-0000-0001-01ff000000000000","max":"4f000000-0000-0002-02ff000000000000","step":"1f000000-0000-0001-01ff000000000000"}}"#
        ));
        assert!(e.contains(r#""name":"Master-Helligkeit""#));
        // None seen that drives nothing.
        assert_eq!(entry_of("LightController2", &xml), None);
    }

    #[test]
    fn a_master_range_from_an_older_loxli_does_not_block_new_controllers() {
        let one = with_q3(&lumitech(r#"NameAI1="Hue" NameAI2="Hue 2""#)).replace(
            r#"<Co K="AQ19""#,
            r#"<Co K="AQ3" U="3f000000-0000-0003-03ff000000000000"/><Co K="AQ19""#,
        );
        let renamed = one.replace("Hue 2", "Hue 3");
        let second = one.replace(NEW, "0f000000-0000-0014-ffff000000000000");
        let cat = catalogue(&format!(
            ",\"U:{NEW}\":{}",
            entry_of("LightController2", &one).unwrap()
        ));
        let older = cat.replace(
            r#""TWMin":16000,"TWMax":0"#,
            r#""TWMin":1000,"TWMax":16000"#,
        );
        assert_ne!(older, cat);
        let live = doc("Licht", ROOM, &one);
        // Nothing changed: the entry stays.
        let u = update(&older, &live, &live, NOW).unwrap();
        assert_eq!((whats(&u), &u.text), ((vec![], vec![]), &older));
        let u = update(&older, &live, &doc("Licht", ROOM, &renamed), NOW).unwrap();
        assert_eq!(whats(&u), (vec!["circuits: Hue, Hue 3"], vec![]));
        let both = doc("Licht", ROOM, &format!("{one}{second}"));
        let u = update(&older, &live, &both, NOW).unwrap();
        assert_eq!(whats(&u), (vec!["added to the app"], vec![]));
    }

    #[test]
    fn a_listed_controller_gets_the_circuits_a_compile_names() {
        let unnamed = lumitech(r#"NameAI0="Spots""#);
        let named = lumitech(r#"NameAI0="Spots" NameAI1="Hue""#);
        let (was, now) = (doc("Licht", ROOM, &unnamed), doc("Licht", ROOM, &named));
        let key = format!(",\"U:{NEW}\":");
        let listed = |xml: &str| {
            catalogue(&format!(
                "{key}{}",
                entry_of("LightController2", xml).unwrap()
            ))
        };
        let cat = listed(&unnamed);
        assert!(!cat.contains("/AI2") && !cat.contains("masterValue"));

        // Named by this compile, and named by an earlier push the
        // catalogue missed: both give Loxone Config's entry.
        for live in [&was, &now] {
            let u = update(&cat, live, &now, NOW).unwrap();
            assert_eq!(whats(&u), (vec!["circuits: Spots, Hue"], vec![]));
            assert_eq!(u.text, listed(&named).replace("2026-10-29 17:15:28", NOW));
        }
        // Up to date: nothing to write.
        let u = update(&listed(&named), &now, &now, NOW).unwrap();
        assert_eq!(u.text, listed(&named));
        assert!(u.applied.is_empty() && u.left.is_empty());

        // An entry Lox Logic does not explain stays, and the push says so
        // when the compile changes the circuits.
        let other = cat.replace(
            r#""name":"Spots","type":"Switch""#,
            r#""name":"Spots","type":"Dimmer""#,
        );
        assert_ne!(other, cat);
        let u = update(&other, &was, &now, NOW).unwrap();
        assert_eq!(whats(&u), (vec![], vec!["circuits: Spots, Hue"]));
        assert_eq!(u.text, other);
        let u = update(&other, &now, &now, NOW).unwrap();
        assert!(u.applied.is_empty() && u.left.is_empty());

        // A circuit Lox Logic writes no entry for: named, so reported.
        let odd = doc(
            "Licht",
            ROOM,
            &lumitech(r#"NameAI0="Spots" NameAI1="Hue" CapAI1="7""#),
        );
        let u = update(&cat, &was, &odd, NOW).unwrap();
        assert_eq!(whats(&u), (vec![], vec!["circuits: Spots, Hue"]));
    }

    #[test]
    fn info_displays_pulses_and_day_timers_follow_loxone_config() {
        // A memory flag with statistics and notes: an info display; the
        // first connector is recorded.
        let memory = entry_of(
            "Memory",
            r#"<C Type="Memory" U="0f000000-0000-0030-ffff000000000000" Title="Anwesend" StatsType="7" StatsAutoDel="1" NTXT="Notiz">
					<Co K="Input" U="0f000000-0000-0031-00ff000000000000"/>
					<Co K="AQ" U="0f000000-0000-0032-01ff000000000000"/>
					<Co K="Q" U="0f000000-0000-0033-02ff000000000000"/>
					<IoData Visu="true" Cr="0f000000-0000-00b1-ffff000000000000" Pr="0f000000-0000-00a1-ffff000000000000"/>
					<Display Unit="&lt;v.1&gt;" StateOnly="true"/>
				</C>"#,
        )
        .unwrap();
        assert!(memory.contains(r#""isSecured":false,"hasControlNotes":true,"defaultIcon""#));
        assert_eq!(
            tail(&memory),
            r##""details":{"jLockable":false,"text":{"off":"Aus","on":"Ein"},"color":{"off":"#FF0054","on":"#8DFF70"}},"states":{"active":"0f000000-0000-0030-ffff000000000000"},"statistic":{"frequency":1,"outputs":[{"id":0,"name":"Anwesend","uuid":"0f000000-0000-0031-00ff000000000000","visuType":1}]}}"##
        );

        // An analog sensor: the unit becomes a printf format (`%` doubled
        // in the entry, not in the statistic), `Q` beside `AQ` is the error.
        let sensor = entry_of(
            "LoxAIRAsensor",
            r#"<C Type="LoxAIRAsensor" U="0f000000-0000-0040-ffff000000000000" Title="Feuchte" Analog="true" StatsType="11" StatsAutoDel="1">
					<Co K="AQ" U="0f000000-0000-0041-00ff000000000000"/>
					<Co K="Q" U="0f000000-0000-0042-01ff000000000000"/>
					<IoData Visu="true" Cr="0f000000-0000-00b1-ffff000000000000" Pr="0f000000-0000-00a1-ffff000000000000" St="4"/>
					<Display Type="2" Unit="&lt;v&gt;%" StateOnly="true"/>
				</C>"#,
        )
        .unwrap();
        assert_eq!(
            tail(&sensor),
            r#""details":{"jLockable":false,"format":"%.0f%%"},"states":{"value":"0f000000-0000-0040-ffff000000000000","error":"0f000000-0000-0042-01ff000000000000"},"statistic":{"frequency":11,"outputs":[{"id":0,"name":"Feuchte","format":"%.0f%","uuid":"0f000000-0000-0041-00ff000000000000","visuType":0}]}}"#
        );
        // Display texts of its own, or a statistics type not seen: no entry.
        assert!(entry_of("LoxAIRAsensor", r#"<C Type="LoxAIRAsensor" U="0f000000-0000-0040-ffff000000000000" Title="F" Analog="true"><Co K="AQ" U="0f000000-0000-0041-00ff000000000000"/><IoData Visu="true" Cr="0f000000-0000-00b1-ffff000000000000" Pr="0f000000-0000-00a1-ffff000000000000"/><Display Unit="&lt;v&gt;" StateOnly="true" TextOn="x"/></C>"#).is_none());
        assert!(entry_of("Memory", r#"<C Type="Memory" U="0f000000-0000-0030-ffff000000000000" Title="A" StatsType="3"><Co K="Input" U="0f000000-0000-0031-00ff000000000000"/><IoData Visu="true" Cr="0f000000-0000-00b1-ffff000000000000" Pr="0f000000-0000-00a1-ffff000000000000"/><Display StateOnly="true"/></C>"#).is_none());

        let pulse = entry_of(
            "PulseAt",
            r#"<C Type="PulseAt" U="0f000000-0000-0050-ffff000000000000" Title="Impuls" SpStates="0f000000-0000-0056-ffff000000000000,0f000000-0000-0057-ffff000000000000,0f000000-0000-0058-ffff000000000000" Typ="0">
					<Co K="InputDisable" U="0f000000-0000-0051-00ff000000000000"/>
					<Co K="Time" Def="1" U="0f000000-0000-0053-02ff000000000000"/>
					<Co K="Q" U="0f000000-0000-0054-03ff000000000000"/>
					<IoData Visu="true" Cr="0f000000-0000-00b1-ffff000000000000" Pr="0f000000-0000-00a1-ffff000000000000"/>
				</C>"#,
        )
        .unwrap();
        assert_eq!(
            tail(&pulse),
            r#""details":{"jLockable":true,"pulseDurationLocked":false},"states":{"jLocked":"8f000000-0000-0051-00ff000000000000","isActive":"0f000000-0000-0054-03ff000000000000","pulseDuration":"0f000000-0000-0053-02ff000000000000","startTime":"0f000000-0000-0056-ffff000000000000","oneTimePulseDate":"0f000000-0000-0057-ffff000000000000","type":"0f000000-0000-0058-ffff000000000000"}}"#
        );

        let timer = entry_of(
            "DayTimer",
            r#"<C Type="DayTimer" U="0f000000-0000-0060-ffff000000000000" Title="Schaltuhr" On="" Off="" SpStates="0f000000-0000-0068-ffff000000000000,0f000000-0000-0069-ffff000000000000">
					<Co K="Reset" U="0f000000-0000-0061-01ff000000000000"/>
					<Co K="AQ" U="0f000000-0000-0062-07ff000000000000"/>
					<Co K="AQm" U="0f000000-0000-0063-0aff000000000000"/>
					<Co K="AQmt" U="0f000000-0000-0064-0bff000000000000"/>
					<IoData Visu="true" Cr="0f000000-0000-00b1-ffff000000000000" Pr="0f000000-0000-00a1-ffff000000000000"/>
				</C>"#,
        )
        .unwrap();
        assert!(timer.contains(r#""type":"Daytimer""#));
        assert_eq!(
            tail(&timer),
            r#""details":{"jLockable":true,"analog":false,"text":{"on":"Aktiv","off":"Inaktiv"}},"states":{"jLocked":"8f000000-0000-0061-01ff000000000000","mode":"0f000000-0000-0063-0aff000000000000","override":"0f000000-0000-0064-0bff000000000000","value":"0f000000-0000-0062-07ff000000000000","needsActivation":"0f000000-0000-0068-ffff000000000000","modeList":"0f000000-0000-0069-ffff000000000000","entriesAndDefaultValue":"0f000000-0000-0060-ffff000000000000","resetActive":"0f000000-0000-0061-01ff000000000000"}}"#
        );
    }

    #[test]
    fn units_become_printf_formats() {
        assert_eq!(
            value_format("<v.1> °C"),
            Some(("%.1f °C".into(), "%.1f °C".into()))
        );
        assert_eq!(
            value_format("<v>%"),
            Some(("%.0f%%".into(), "%.0f%".into()))
        );
        assert_eq!(
            value_format("<v>ppm"),
            Some(("%.0fppm".into(), "%.0fppm".into()))
        );
        assert_eq!(value_format("<v.12>"), None);
        assert_eq!(value_format("<v.1> <v.2>"), None);
        assert_eq!(value_format("kein Wert"), None);
    }

    #[test]
    fn a_central_blocks_members_follow_its_list() {
        let central = "0f000000-0000-0030-ffff000000000000";
        let (a, b) = (
            "0f000000-0000-0031-ffff000000000000",
            "0f000000-0000-0032-ffff000000000000",
        );
        let el = |rec: &str| {
            format!(
                r#"<C Type="CentralLight" U="{central}" Title="Zentral" rec="{rec}"><IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/></C>"#
            )
        };
        let entry = |controls: &str| {
            format!(
                ",\"U:{central}\":{{\"name\":\"Zentral\",\"type\":\"CentralLightController\",\
                 \"uuidAction\":\"{central}\",\"room\":\"{ROOM}\",\"cat\":\"{CAT}\",\
                 \"details\":{{\"jLockable\":true,\"controls\":{controls},\"parameterConnections\":0}}}}"
            )
        };
        let cat = catalogue(&entry(&format!(
            "[{{\"id\":0,\"uuid\":\"{a}\"}},{{\"id\":1,\"uuid\":\"{b}\"}}]"
        )));
        let u = update(
            &cat,
            &doc("Licht", ROOM, &el(&format!("{a},{b}"))),
            &doc("Licht", ROOM, &el(b)),
            NOW,
        )
        .unwrap();
        assert_eq!(whats(&u).0, ["members 2 → 1"]);
        assert!(
            u.text
                .contains(&entry(&format!("[{{\"id\":0,\"uuid\":\"{b}\"}}]"))),
            "{}",
            u.text
        );
        // An unchanged list leaves the entry alone.
        let u = update(
            &cat,
            &doc("Licht", ROOM, &el(&format!("{a},{b}"))),
            &doc("Licht", ROOM, &el(&format!("{a},{b}"))),
            NOW,
        )
        .unwrap();
        assert_eq!(u.text, cat);

        // A deleted member goes with the list that named it, in the push
        // that deletes it or in a later one.
        let cat = catalogue(&entry(&format!(
            "[{{\"id\":0,\"uuid\":\"{BUTTON}\"}},{{\"id\":1,\"uuid\":\"{b}\"}}]"
        )));
        let with = doc("Licht", ROOM, &el(&format!("{BUTTON},{b}")));
        let mut dangling = with.clone();
        dangling.remove_by_uuid(BUTTON);
        let mut without = doc("Licht", ROOM, &el(b));
        without.remove_by_uuid(BUTTON);
        for live in [&with, &dangling] {
            let u = update(&cat, live, &without, NOW).unwrap();
            assert_eq!(whats(&u).0, ["members 2 → 1", "deleted"]);
            assert!(whats(&u).1.is_empty(), "{:?}", u.left);
            assert!(!u.text.contains(BUTTON), "{}", u.text);
        }
        // While the list names it, the entry stays.
        let u = update(&cat, &with, &dangling, NOW).unwrap();
        assert_eq!(whats(&u).1, ["deleted: other entries refer to it"]);
        assert_eq!(u.text, cat);
    }

    #[test]
    fn the_password_and_a_hint_text_reach_the_entry() {
        let plain = doc("Licht", ROOM, "");
        // An edit of the button, not of the input and the page before it.
        let edit = |from: &str, to: &str| {
            let text = String::from_utf8(plain.to_bytes()).unwrap();
            let (head, button) = text.split_once(r#"<C Type="PushButton""#).unwrap();
            assert!(button.contains(from), "{from}: {button}");
            let button = button.replacen(from, to, 1);
            LoxoneDoc::parse(format!(r#"{head}<C Type="PushButton"{button}"#).as_bytes()).unwrap()
        };
        let locked = edit(
            r#"<IoData Visu="true""#,
            r#"<IoData Visu="true" VisuPwd="true""#,
        );
        let hint = edit(r#"Title="Licht""#, r#"Title="Licht" NTXT="Nur nachts""#);
        let light = |t: &str| {
            let v: Value = serde_json::from_str(&t[3..]).unwrap();
            v["controls"][format!("U:{BUTTON}")].clone()
        };
        let cat = catalogue("");
        let u = update(&cat, &plain, &locked, NOW).unwrap();
        assert_eq!(whats(&u).0, ["asks for the visualization password"]);
        assert_eq!(light(&u.text)["isSecured"], true);
        let back = update(&u.text, &locked, &plain, NOW).unwrap();
        assert_eq!(light(&back.text)["isSecured"], false);

        let u = update(&cat, &plain, &hint, NOW).unwrap();
        assert_eq!(whats(&u).0, ["hint text added"]);
        assert!(
            u.text
                .contains(r#""isSecured":false,"hasControlNotes":true,"defaultIcon""#),
            "{}",
            u.text
        );
        let back = update(&u.text, &hint, &plain, NOW).unwrap();
        assert_eq!(whats(&back).0, ["hint text removed"]);
        assert!(light(&back.text).get("hasControlNotes").is_none());
    }

    #[test]
    fn renames_and_moves_edit_the_entry_in_place() {
        let cat = catalogue("");
        let u = update(
            &cat,
            &doc("Licht", ROOM, ""),
            &doc("Deckenlicht", ROOM2, ""),
            NOW,
        )
        .unwrap();
        assert_eq!(
            whats(&u).0,
            [
                "renamed \"Licht\" → \"Deckenlicht\"",
                "room \"Küche\" → \"Bad\"",
            ]
        );
        let want = cat
            .replace("\"name\":\"Licht\"", "\"name\":\"Deckenlicht\"")
            .replace(
                &format!("\"room\":\"{ROOM}\",\"cat\":\"{CAT}\",\"defaultRating\":0,\"isFavorite\":false,\"isSecured\":false,\"defaultIcon\":null,\"restrictions\":0,\"details\":{{\"jLockable\":true}}"),
                &format!("\"room\":\"{ROOM2}\",\"cat\":\"{CAT}\",\"defaultRating\":0,\"isFavorite\":false,\"isSecured\":false,\"defaultIcon\":null,\"restrictions\":0,\"details\":{{\"jLockable\":true}}"),
            )
            .replace("2026-10-29 17:15:28", NOW);
        assert_eq!(u.text, want);
        // The rest stays as Loxone Config wrote it.
        assert!(u.text.contains("48.343000"));

        // A room the catalogue does not know stays for a save.
        let elsewhere = "0f000000-0000-00a9-ffff000000000000";
        let u = update(
            &cat,
            &doc("Licht", ROOM, ""),
            &doc("Licht", elsewhere, ""),
            NOW,
        )
        .unwrap();
        assert!(u.applied.is_empty());
        assert_eq!(u.text, cat);
        assert!(whats(&u).1[0].ends_with("which the catalogue does not list"));
    }

    #[test]
    fn a_rating_and_a_favourite_reach_the_entry() {
        let cat = catalogue("");
        let old = doc("Licht", ROOM, "");
        let entry = format!(
            r#"<IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/>
				<Display Type="1" Unit="&lt;v.1&gt;"/>"#
        );
        let text = String::from_utf8(old.to_bytes()).unwrap();
        assert_eq!(text.matches(&entry).count(), 1);
        let new = LoxoneDoc::parse(
            text.replace(
                &entry,
                &entry.replace("/>\n", " Rating=\"4\" UseInFav=\"true\"/>\n"),
            )
            .as_bytes(),
        )
        .unwrap();
        let u = update(&cat, &old, &new, NOW).unwrap();
        assert_eq!(whats(&u).0, ["rating 0 → 4", "added to the favourites"]);
        assert!(whats(&u).1.is_empty());
        let light = |t: &str| {
            let v: Value = serde_json::from_str(&t[3..]).unwrap();
            v["controls"][format!("U:{BUTTON}")].clone()
        };
        assert_eq!(light(&u.text)["defaultRating"], 4);
        assert_eq!(light(&u.text)["isFavorite"], true);
        // And back.
        let u = update(&u.text, &new, &old, NOW).unwrap();
        assert_eq!(light(&u.text), light(&cat));
    }

    #[test]
    fn an_icon_reaches_the_entry() {
        let shown = |icon: &str| {
            let el = format!(
                r#"<C Type="Memory" U="{NEW}" Title="Wert">
					<Co K="Q" U="0f000000-0000-0042-01ff000000000000"/>
					<IoData Visu="true" Cr="{CAT}" Pr="{ROOM}"{icon}/>
					<Display Unit="&lt;v.1&gt;" StateOnly="true"/>
				</C>"#
            );
            doc("Licht", ROOM, &el)
        };
        let own = |d: &LoxoneDoc| {
            let o = d.objects().into_iter().find(|o| o.uuid == NEW).unwrap();
            entry(d.element_at(&o.path).unwrap(), &Objects::of(d))
        };
        let bulb = shown(r#" IconV="00000153-00ff-0000-0000000000000000""#);
        let (none, symbol) = (
            shown(""),
            shown(r#" IconV="00000000-0000-001a-2000000000000000""#),
        );
        let listing = |d: &LoxoneDoc| catalogue(&format!(",\"U:{NEW}\":{}", own(d).unwrap()));
        assert!(
            own(&bulb)
                .unwrap()
                .contains(r#""isSecured":false,"defaultIcon":"IconsFilled/lightbulb-3.svg","#)
        );
        let u = update(&listing(&none), &none, &bulb, NOW).unwrap();
        assert_eq!(whats(&u).0, ["icon none → lightbulb-3"]);
        assert_eq!(u.text, listing(&bulb).replace("2026-10-29 17:15:28", NOW));
        let u = update(&listing(&bulb), &bulb, &none, NOW).unwrap();
        assert_eq!(u.text, listing(&none).replace("2026-10-29 17:15:28", NOW));
        // The file of a symbol of the project is not known.
        assert_eq!(own(&symbol), None);
        let u = update(&listing(&bulb), &bulb, &symbol, NOW).unwrap();
        assert!(u.applied.is_empty());
        assert_eq!(whats(&u).1.len(), 1);
    }

    #[test]
    fn a_statistic_reaches_the_entry_and_leaves_it() {
        let shown = |ty: &str, attrs: &str, unit: &str| {
            let el = format!(
                r#"<C Type="{ty}" U="{NEW}" Title="Wert"{attrs}>
					<Co K="AQ" U="0f000000-0000-0041-00ff000000000000"/>
					<Co K="Q" U="0f000000-0000-0042-01ff000000000000"/>
					<IoData Visu="true" Cr="{CAT}" Pr="{ROOM}"/>
					<Display Unit="{unit}" StateOnly="true"/>
				</C>"#
            );
            doc("Licht", ROOM, &el)
        };
        let el = |d: &LoxoneDoc| {
            let o = d.objects().into_iter().find(|o| o.uuid == NEW).unwrap();
            entry(d.element_at(&o.path).unwrap(), &Objects::of(d)).unwrap()
        };
        let listing = |d: &LoxoneDoc| catalogue(&format!(",\"U:{NEW}\":{}", el(d)));
        let unit = "&lt;v.1&gt;W";
        let hourly = r#" StatsType="11" StatsAutoDel="1""#;
        // From nothing to a value every hour, to one every 5 minutes with
        // a new unit, and back to nothing: always the entry Loxone Config
        // would write anew.
        let steps = [
            (shown("LoxAIRAsensor", "", unit), "statistics off → 60min"),
            (
                shown("LoxAIRAsensor", hourly, unit),
                "statistics 60min → 5min",
            ),
            (
                shown("LoxAIRAsensor", r#" StatsType="8""#, "&lt;v.2&gt;kW"),
                "statistics 5min → off",
            ),
            (shown("LoxAIRAsensor", "", "&lt;v.2&gt;kW"), ""),
        ];
        for pair in steps.windows(2) {
            let ((was, what), (now, _)) = (&pair[0], &pair[1]);
            let u = update(&listing(was), was, now, NOW).unwrap();
            assert!(whats(&u).0.contains(what), "{:?}", whats(&u));
            assert!(whats(&u).1.is_empty(), "{:?}", whats(&u));
            assert_eq!(u.text, listing(now).replace("2026-10-29 17:15:28", NOW));
        }
        // A flag records every change.
        let (off, on) = (
            shown("Memory", "", unit),
            shown("Memory", r#" StatsType="7""#, unit),
        );
        let u = update(&listing(&off), &off, &on, NOW).unwrap();
        assert_eq!(whats(&u).0, ["statistics off → on"]);
        assert_eq!(u.text, listing(&on).replace("2026-10-29 17:15:28", NOW));
        // How the catalogue names every change of a number is not known.
        let (off, all) = (
            shown("LoxAIRAsensor", "", unit),
            shown("LoxAIRAsensor", r#" StatsType="7""#, unit),
        );
        let u = update(&listing(&off), &off, &all, NOW).unwrap();
        assert!(u.applied.is_empty());
        assert_eq!(whats(&u).1, ["statistics off → every change"]);
    }

    #[test]
    fn a_new_unit_rewrites_the_formats() {
        let sensor = |unit: &str| {
            format!(
                r#"<C Type="LoxAIRAsensor" U="{NEW}" Title="Feuchte" Analog="true" StatsType="11" StatsAutoDel="1">
					<Co K="AQ" U="0f000000-0000-0041-00ff000000000000"/>
					<Co K="Q" U="0f000000-0000-0042-01ff000000000000"/>
					<IoData Visu="true" Cr="{CAT}" Pr="{ROOM}" St="4"/>
					<Display Type="2" Unit="{unit}" StateOnly="true"/>
				</C>"#
            )
        };
        let (was, now) = (
            doc("Licht", ROOM, &sensor("&lt;v&gt;%")),
            doc("Licht", ROOM, &sensor("&lt;v.1&gt; % rF")),
        );
        let el = |d: &LoxoneDoc| {
            let o = d.objects().into_iter().find(|o| o.uuid == NEW).unwrap();
            entry(d.element_at(&o.path).unwrap(), &Objects::of(d)).unwrap()
        };
        let cat = catalogue(&format!(",\"U:{NEW}\":{}", el(&was)));
        let u = update(&cat, &was, &now, NOW).unwrap();
        assert_eq!(whats(&u).0, ["unit \"<v>%\" → \"<v.1> % rF\""]);
        let want =
            catalogue(&format!(",\"U:{NEW}\":{}", el(&now))).replace("2026-10-29 17:15:28", NOW);
        assert_eq!(u.text, want);

        // A unit the app has no format for stays for a save.
        let odd = doc("Licht", ROOM, &sensor("&lt;v.1&gt; &lt;b&gt;"));
        let u = update(&cat, &was, &odd, NOW).unwrap();
        assert!(u.applied.is_empty());
        assert_eq!(whats(&u).1, ["unit \"<v>%\" → \"<v.1> <b>\""]);
    }

    #[test]
    fn a_deleted_control_goes_unless_another_entry_names_it() {
        // The central block is in the config, hidden from the app.
        let live = doc(
            "Licht",
            ROOM,
            "<C Type=\"CentralLight\" U=\"0f000000-0000-0099-ffff000000000000\" Title=\"Zentral\"/>",
        );
        let mut compiled = live.clone();
        compiled.remove_by_uuid(BUTTON);
        let u = update(&catalogue(""), &live, &compiled, NOW).unwrap();
        assert_eq!(whats(&u).0, ["deleted"]);
        assert!(!u.text.contains(BUTTON));
        assert!(u.text.contains(&format!("\"U:{INPUT}\"")));

        // A central block listing it.
        let central = format!(
            ",\"U:0f000000-0000-0099-ffff000000000000\":{{\"name\":\"Zentral\",\
             \"uuidAction\":\"0f000000-0000-0099-ffff000000000000\",\"details\":{{\"controls\":[{{\"uuid\":\"{BUTTON}\"}}]}}}}"
        );
        let cat = catalogue(&central);
        let u = update(&cat, &live, &compiled, NOW).unwrap();
        assert_eq!(whats(&u).1, ["deleted: other entries refer to it"]);
        assert_eq!(u.text, cat);

        // The next push finds the object gone from both configs. The
        // entry stays while the central block lists it, and goes after.
        let u = update(&cat, &compiled, &compiled, NOW).unwrap();
        assert_eq!(whats(&u).1, ["deleted: other entries refer to it"]);
        assert_eq!(u.text, cat);
        let u = update(&catalogue(""), &compiled, &compiled, NOW).unwrap();
        assert_eq!(whats(&u).0, ["deleted"]);
        assert!(!u.text.contains(BUTTON));
        assert!(u.text.contains(&format!("\"U:{INPUT}\"")));
    }

    #[test]
    fn new_controls_get_an_entry_when_loxone_config_would_list_them() {
        let button = |u: &str, io: &str| {
            format!(
                r#"<C Type="PButtonT" U="{u}" Title="Taster"><Co K="Reset" U="1f000000-0000-0030-01ff000000000000"/><Co K="Q" U="1f000000-0000-0031-05ff000000000000"/>{io}</C>"#
            )
        };
        let live = doc("Licht", ROOM, "");
        let with_room = doc(
            "Licht",
            ROOM,
            &button(
                NEW,
                &format!(r#"<IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/>"#),
            ),
        );
        let u = update(&catalogue(""), &live, &with_room, NOW).unwrap();
        assert_eq!(whats(&u).0, ["added to the app"]);
        assert!(u.text.contains(&format!(
            ",\"U:{NEW}\":{{\"name\":\"Taster\",\"type\":\"Pushbutton\",\"uuidAction\":\"{NEW}\",\
             \"room\":\"{ROOM}\",\"cat\":\"{CAT}\",\"defaultRating\":0,\"isFavorite\":false,\
             \"isSecured\":false,\"defaultIcon\":null,\"restrictions\":0,\"details\":{{\"jLockable\":true}},\
             \"states\":{{\"jLocked\":\"9f000000-0000-0030-01ff000000000000\",\
             \"active\":\"1f000000-0000-0031-05ff000000000000\"}}}}}}}}"
        )));
        assert!(u.text.contains(&format!("\"lastModified\":\"{NOW}\"")));

        // Without a room nothing is written, and the push says why the
        // app lacks it.
        let no_room = doc("Licht", ROOM, &button(NEW, r#"<IoData Visu="true"/>"#));
        let u = update(&catalogue(""), &live, &no_room, NOW).unwrap();
        assert_eq!(u.text, catalogue(""));
        assert_eq!(
            whats(&u).1,
            ["not in the app: it needs a room and a category"]
        );
        assert_eq!(unplaced(&live, &no_room), u.left);

        // A room alone is not enough, and the next push still says so.
        let no_cat = doc(
            "Licht",
            ROOM,
            &button(NEW, &format!(r#"<IoData Visu="true" Pr="{ROOM}"/>"#)),
        );
        for before in [&no_room, &no_cat] {
            let u = update(&catalogue(""), before, &no_cat, NOW).unwrap();
            assert_eq!(whats(&u).1, ["not in the app: it needs a category"]);
        }
        assert_eq!(unplaced(&no_room, &no_cat).len(), 1);
        assert!(unplaced(&no_cat, &no_cat).is_empty(), "not this change's");
        assert!(unplaced(&no_cat, &with_room).is_empty());
        let u = update(&catalogue(""), &no_cat, &with_room, NOW).unwrap();
        assert_eq!(whats(&u), (vec!["added to the app"], vec![]));

        // A block type Lox Logic does not write an entry for is named: here
        // for its texts.
        let memory = format!(
            r#"<C Type="Memory" U="{NEW}" Title="Merker"><Display Type="1" StateOnly="true" On="Da" Off="Weg"/><IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/></C>"#
        );
        let u = update(&catalogue(""), &live, &doc("Licht", ROOM, &memory), NOW).unwrap();
        assert_eq!(
            whats(&u).1,
            ["not added: Lox Logic does not write this kind of Memory entry"]
        );
    }

    #[test]
    fn an_entry_loxl_does_not_reproduce_stops_new_ones_of_its_type() {
        // The live button's entry differs from what Lox Logic would write.
        let cat = catalogue("").replace("\"lockedOn\"", "\"lockedOff\"");
        let other = r#"<C Type="PushButton" U="0f000000-0000-0005-ffff000000000000" Title="Zwei" SpStates="a,b,0f000000-0000-0052-ffff000000000000"><Co K="Reset" U="0f000000-0000-0053-02ff000000000000"/><Co K="Q" U="0f000000-0000-0054-05ff000000000000"/>"#.to_string()
            + &format!(r#"<IoData Visu="true" Pr="{ROOM}" Cr="{CAT}"/></C>"#);
        let u = update(
            &cat,
            &doc("Licht", ROOM, ""),
            &doc("Licht", ROOM, &other),
            NOW,
        )
        .unwrap();
        assert_eq!(
            whats(&u).1,
            ["not added: Lox Logic does not reproduce the catalogue's PushButton entries"]
        );
        assert_eq!(u.text, cat);
    }

    #[test]
    fn removing_runs_of_entries_keeps_the_json_valid() {
        let cat = r#"{"o":{"a":1,"b":2,"c":3,"d":4}}"#;
        let (top, _) = object(cat, 0).unwrap();
        let (all, _) = object(cat, top[0].value.start).unwrap();
        for set in [
            vec![0],
            vec![0, 1],
            vec![1, 3],
            vec![0, 2, 3],
            vec![0, 1, 2, 3],
        ] {
            let removed: BTreeSet<usize> = set.iter().copied().collect();
            let mut spans: Vec<_> = removal_spans(&all, &removed).collect();
            spans.sort_by_key(|r| r.start);
            let mut out = String::new();
            let mut at = 0;
            for r in spans {
                out.push_str(&cat[at..r.start]);
                at = r.end;
            }
            out.push_str(&cat[at..]);
            let v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{out}: {e}"));
            assert_eq!(v["o"].as_object().unwrap().len(), 4 - set.len(), "{out}");
        }
    }

    /// Opt-in, on the saves of `tests/catalogue.rs`: every entry Lox Logic
    /// writes is Loxone Config's, byte for byte, and which it does not
    /// write is printed.
    #[test]
    fn the_entries_of_real_saves() {
        let Ok(dir) = std::env::var("LOXL_CATALOGUE_CORPUS") else {
            return;
        };
        let mut same = BTreeMap::<String, usize>::new();
        let mut none = BTreeMap::<String, Vec<String>>::new();
        let mut wrong = Vec::new();
        for d in std::fs::read_dir(&dir).unwrap() {
            let d = d.unwrap().path();
            let (Ok(xml), Ok(cat)) = (
                std::fs::read(d.join("prog.Loxone")),
                std::fs::read_to_string(d.join(MEMBER)),
            ) else {
                continue;
            };
            let save = d.file_name().unwrap().to_string_lossy().into_owned();
            let doc = LoxoneDoc::parse(&xml).unwrap();
            let mut objs = Objects::of(&doc);
            let body = cat.strip_prefix(BOM).unwrap_or(&cat);
            let root: Value = serde_json::from_str(body).unwrap();
            objs.lang = Lang::of(root["msInfo"]["languageCode"].as_str());
            let (top, _) = object(body, skip_ws(body, 0)).unwrap();
            let controls = top.iter().find(|m| m.key == "controls").unwrap();
            for e in object(body, controls.value.start).unwrap().0 {
                let theirs = &body[e.value.clone()];
                let v: Value = serde_json::from_str(theirs).unwrap();
                let Some(el) = v["uuidAction"]
                    .as_str()
                    .and_then(|u| objs.shown(&u.to_ascii_lowercase()))
                else {
                    continue;
                };
                let ty = el.attr("Type").unwrap().to_string();
                match entry(el, &objs) {
                    Some(ours) if without_rest_uuids(&ours) == without_rest_uuids(theirs) => {
                        *same.entry(ty).or_default() += 1;
                    }
                    Some(ours) => {
                        let ours = without_rest_uuids(&ours);
                        let theirs = without_rest_uuids(theirs);
                        let at = ours
                            .bytes()
                            .zip(theirs.bytes())
                            .position(|(a, b)| a != b)
                            .unwrap_or(ours.len().min(theirs.len()));
                        let around = |s: &str| {
                            let (a, b) = (at.saturating_sub(60), (at + 100).min(s.len()));
                            String::from_utf8_lossy(&s.as_bytes()[a..b]).into_owned()
                        };
                        wrong.push(format!(
                            "{save}: {ty} {}\n  ours   {}\n  theirs {}",
                            v["name"],
                            around(&ours),
                            around(&theirs)
                        ));
                    }
                    None => none
                        .entry(ty)
                        .or_default()
                        .push(format!("{save} {}", v["name"])),
                }
            }
        }
        eprintln!("same: {same:?}");
        for (ty, names) in &none {
            let some: Vec<_> = names.iter().take(6).collect();
            eprintln!("not written: {} {ty}, e.g. {some:?}", names.len());
        }
        assert!(
            wrong.is_empty(),
            "{} wrong:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }
}
