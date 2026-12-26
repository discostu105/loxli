//! Rooms and categories from source (#324).
//!
//! A room is a `Place` in the "Räume" folder, a category a `Category` in
//! "Kategorien"; objects name them with `<IoData Pr=… Cr=…>`. Declaring one
//! (`garage = Place("Garage")`) mints it like any object of the object
//! tree (see `periphery`). What a fresh one needs beyond its own element
//! is here: Loxone Config gives every room and category a permission
//! group (`RightGroup`, named by `RGR=`) and every room a node in the
//! folder's sort tree (`<nd>`), and keeps the group's title equal to the
//! object's (oracle session 95).
//!
//! What a setting takes and how it is stored is here for user groups as well
//! ([`groups`]).

use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::lock::Lockfile;
use crate::xml::{Element, Node};
use std::collections::BTreeSet;

use super::{Value, groups};

/// The block types of rooms and categories.
pub const TYPES: [&str; 2] = ["Place", "Category"];

/// The icon of a room "Create room" makes: the location pin.
pub const ROOM_ICON: &str = "0000015c-00ff-0000-0000000000000000";

/// The icon of a category "Create category" makes: the binders.
pub const CATEGORY_ICON: &str = "00000038-00ff-0000-0000000000000000";

/// The room types of `PType=`, as the room dialog lists them.
pub const ROOM_TYPES: [(u8, &str); 6] = [
    (1, "Bedroom"),
    (2, "Common Room"),
    (3, "Thoroughfare"),
    (4, "Central"),
    (5, "Other"),
    (6, "Outdoor area"),
];

/// *Category Group* of a category (`CatGroup=`): the entries of the list in
/// Loxone Config 17.3 and their numbers, in real configs always the ones of
/// the categories a new project has under these names (oracle session 127).
pub const GROUPS: &[(&str, &str)] = &[
    ("none", "0"),
    ("access", "31"),
    ("alarm", "14"),
    ("alarm clock", "43"),
    ("climate", "5"),
    ("controls", "57"),
    ("electric vehicle", "41"),
    ("energy", "51"),
    ("garage door", "15"),
    ("heating", "8"),
    ("indoor temperature", "3"),
    ("irrigation", "35"),
    ("lighting", "2"),
    ("load", "33"),
    ("multimedia", "4"),
    ("presence detection", "9"),
    ("security", "12"),
    ("sensors", "6"),
    ("settings", "52"),
    ("shading", "1"),
    ("valve actuator", "7"),
    ("ventilation", "10"),
    ("weather", "48"),
    ("wellness", "16"),
    ("window", "58"),
];

/// *Accent Color* (`BkColor=`): the colors Loxone Config 17.3 offers, by
/// red, green and blue (oracle session 127).
pub const COLORS: [(&str, [u8; 3]); 8] = [
    (DEFAULT_COLOR, [141, 255, 112]),
    ("red", [255, 0, 84]),
    ("orange", [255, 125, 48]),
    ("yellow", [255, 230, 71]),
    ("cyan", [115, 224, 255]),
    ("pink", [255, 92, 221]),
    ("purple", [164, 112, 255]),
    ("blue", [15, 164, 255]),
];

/// The color without a `BkColor=`.
const DEFAULT_COLOR: &str = "green";

/// `Icon=` of a room or category without an icon.
pub(crate) const NO_ICON: &str = "00000000-0000-0000-0000000000000000";

/// What a setting takes whose value is not simply the attribute's, `None`
/// for any other.
pub fn takes(block_type: &str, param: &str) -> Option<&'static str> {
    if block_type == groups::TYPE {
        return groups::takes(param);
    }
    if !TYPES.contains(&block_type) {
        return None;
    }
    Some(match (block_type, param) {
        (_, "Icon") => "the name of an icon, such as \"sofa-1\", or \"none\"",
        (_, "Color") => "green, red, orange, yellow, cyan, pink, purple, blue, or \"#RRGGBB\"",
        ("Place", "Area") => "square meters, 0 for none",
        _ => return None,
    })
}

/// The stored form of such a value, or what the setting takes.
pub(crate) fn encode(param: &str, value: &Value) -> std::result::Result<String, String> {
    match param {
        groups::GRANTED | groups::DENIED => groups::encode(param, value),
        "Icon" => crate::app_entry::encode(param, value).map(|v| match v.is_empty() {
            true => NO_ICON.to_string(),
            false => v,
        }),
        "Color" => {
            let [r, g, b] = match value {
                Value::Str(s) => color(s),
                _ => None,
            }
            .ok_or_else(|| {
                let names: Vec<_> = COLORS.iter().map(|(n, _)| format!("\"{n}\"")).collect();
                format!(
                    "takes one of {}, or red, green and blue as \"#FF8800\", not `{value}`",
                    names.join(", ")
                )
            })?;
            if (r, g, b) == (0, 0, 0) {
                return Err("cannot be black: Loxone Config drops it. Write \"#010101\"".into());
            }
            Ok(format!("{r},{g},{b}"))
        }
        _ => match value {
            Value::Number(n)
                if n.parse::<f64>().is_ok_and(|v| (0.0..=1e6).contains(&v))
                    && n.split_once('.').is_none_or(|(_, d)| d.len() <= 3) =>
            {
                Ok(n.parse::<f64>().expect("checked").to_string())
            }
            _ => Err(format!(
                "takes the square meters as a number with up to 3 decimals, not `{value}`"
            )),
        },
    }
}

/// The source form of a stored value, `None` where source has none (a
/// symbol of the project as icon, a group the list does not have).
pub(crate) fn decode(param: &str, stored: &str) -> Option<Value> {
    let value = match param {
        groups::GRANTED | groups::DENIED => {
            return groups::decode(param, stored).map(Value::Str);
        }
        "Group" => {
            let (word, _) = GROUPS.iter().find(|(_, n)| *n == stored)?;
            return Some(Value::Str(word.to_string()));
        }
        "Icon" if stored == NO_ICON => Value::Str(crate::icons::NONE.to_string()),
        "Icon" => Value::Str(crate::icons::name(stored)?.to_string()),
        "Color" => {
            let rgb = rgb(stored)?;
            Value::Str(match COLORS.iter().find(|(_, c)| *c == rgb) {
                Some((name, _)) => name.to_string(),
                None => hex(rgb),
            })
        }
        _ => Value::Number(stored.to_string()),
    };
    encode(param, &value).ok()?;
    Some(value)
}

/// Whether [`decode`] reads the setting.
pub(crate) fn decodes(block_type: &str, param: &str) -> bool {
    takes(block_type, param).is_some() || (block_type, param) == ("Category", "Group")
}

/// `image` of a room or category in the app's catalogue, `None` for an icon
/// whose file is not known.
pub(crate) fn image(el: &Element) -> Option<String> {
    crate::icons::file(el.attr("Icon")?)
}

/// `color` in the app's catalogue, and `colorShade`: the darker tone Loxone
/// Config adds for its yellow only (structure-file-1700, *cats*).
pub(crate) fn colors(el: &Element) -> Option<(String, Option<&'static str>)> {
    let rgb = match el.attr("BkColor") {
        Some(v) => rgb(v)?,
        None => COLORS[0].1,
    };
    Some((hex(rgb), (rgb == [255, 230, 71]).then_some("#D6B900")))
}

/// `type` of a category in the app's catalogue. The catalogue of a real
/// house has every group but irrigation.
pub(crate) fn kind(el: &Element) -> Option<&'static str> {
    Some(match el.attr("CatGroup").unwrap_or("0") {
        "1" => "shading",
        "2" => "lights",
        "3" => "indoortemperature",
        "4" => "multimedia",
        "35" => return None,
        n if GROUPS.iter().any(|(_, g)| *g == n) => "undefined",
        _ => return None,
    })
}

/// `#RRGGBB`, as the app's catalogue writes a color.
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn rgb(stored: &str) -> Option<[u8; 3]> {
    let parts: Vec<u8> = stored
        .split(',')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn color(text: &str) -> Option<[u8; 3]> {
    if let Some((_, c)) = COLORS.iter().find(|(n, _)| *n == text) {
        return Some(*c);
    }
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// How many companion objects a fresh object of this type gets: a room
/// its permission group and its sort node, a category its group.
pub fn companion_count(block_type: &str) -> usize {
    match block_type {
        "Place" => 2,
        "Category" => 1,
        _ => 0,
    }
}

/// The permission group (`RGR=`) of a room or category, when the document
/// has it.
pub(crate) fn right_group(doc: &LoxoneDoc, uuid: &str) -> Option<String> {
    let group = find(&doc.xml.root, &|e| is_c(e, uuid))?.attr("RGR")?;
    find(&doc.xml.root, &|e| is_c(e, group))?;
    Some(group.to_string())
}

/// `GT=` of a permission group: 1 a room's, 2 a category's.
fn group_type(block_type: &str) -> &'static str {
    if block_type == "Place" { "1" } else { "2" }
}

/// After the managed objects are rebuilt: give a room or category the
/// compiler created its permission group and sort node, keep a managed
/// one's group titled like it, and take the group and node of a removed
/// one with it. A removed room or category that objects are still
/// assigned to is an error.
pub(crate) fn apply(doc: &mut LoxoneDoc, base: &LoxoneDoc, lock: &Lockfile) -> Result<()> {
    let managed: std::collections::BTreeMap<&str, (&String, &crate::lock::LockedObject)> = lock
        .objects
        .iter()
        .filter(|(_, o)| TYPES.contains(&o.block_type.as_str()))
        .map(|(slug, o)| (o.uuid.as_str(), (slug, o)))
        .collect();
    let in_base: BTreeSet<String> = base.objects().into_iter().map(|o| o.uuid).collect();
    // In document order: groups and nodes are appended as Loxone Config
    // appends them, in the order the objects were made.
    let taxonomy: Vec<_> = doc
        .objects()
        .into_iter()
        .filter(|o| TYPES.contains(&o.block_type.as_str()))
        .collect();
    for obj in &taxonomy {
        let Some(&(slug, o)) = managed.get(obj.uuid.as_str()) else {
            continue;
        };
        // By UUID: a node inserted into the folder shifts the paths.
        let el = find(&doc.xml.root, &|e| is_c(e, &obj.uuid)).expect("listed object");
        // A new one must not repeat a title: rooms and categories are
        // named by title everywhere else.
        if !in_base.contains(&o.uuid)
            && let Some(twin) = taxonomy.iter().find(|t| {
                t.uuid != obj.uuid && t.block_type == obj.block_type && t.title == obj.title
            })
        {
            return Err(Error::Compile(format!(
                "`{slug}`: a {} titled {:?} already exists ({}). Name it with \
                 `extern {slug} = {}(uuid: \"{}\")`, or adopt it.",
                obj.block_type,
                obj.title.as_deref().unwrap_or_default(),
                twin.uuid,
                obj.block_type,
                twin.uuid
            )));
        }
        if o.block_type == "Place"
            && let Some(t) = el.attr("PType")
            && !ROOM_TYPES.iter().any(|(n, _)| n.to_string() == t)
        {
            return Err(Error::Compile(format!(
                "room `{slug}`: `PType: {t}` is no room type. Use {}.",
                ROOM_TYPES
                    .iter()
                    .map(|(n, name)| format!("{n} ({name})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        let title = el.attr("Title").unwrap_or_default().to_string();
        let group = el.attr("RGR").map(str::to_string);
        if let Some(el) = find_mut(&mut doc.xml.root, &|e| is_c(e, &o.uuid)) {
            order_attrs(el, ORDER, ORDER);
        }
        // The version it was saved at, a fresh one its folder's: Loxone
        // Config writes the folders' objects at its own version (17.3
        // saves them at 179 while old blocks stay at 175), and a save
        // keeps an existing object's.
        let version = match find(&base.xml.root, &|e| is_c(e, &o.uuid)) {
            Some(b) => b.attr("V").map(str::to_string),
            None => {
                let folder = crate::periphery::folder(&o.block_type).expect("a folder type");
                find(&doc.xml.root, &|e| {
                    e.name == "C" && e.attr("Type") == Some(folder)
                })
                .and_then(|f| f.attr("V"))
                .map(str::to_string)
            }
        };
        if let Some(v) = version
            && let Some(el) = find_mut(&mut doc.xml.root, &|e| is_c(e, &o.uuid))
        {
            el.set_attr_raw("V", &v);
        }
        let Some(group) = group else { continue };
        if o.companions.first() == Some(&group)
            && find(&doc.xml.root, &|e| is_c(e, &group)).is_none()
        {
            let version = find(&doc.xml.root, &groups_folder)
                .and_then(|f| f.attr("V"))
                .unwrap_or_default()
                .to_string();
            let mut g = Element::new("C");
            for (k, v) in [
                ("Type", "RightGroup"),
                ("V", version.as_str()),
                ("U", group.as_str()),
            ] {
                g.set_attr(k, v);
            }
            g.set_attr_raw("Title", &title);
            for (k, v) in [
                ("Cl", "0,0,0"),
                ("WF", "16384"),
                ("GT", group_type(&o.block_type)),
                ("MG", ""),
            ] {
                g.set_attr(k, v);
            }
            let groups = find_mut(&mut doc.xml.root, &groups_folder).ok_or_else(|| {
                Error::Compile(format!(
                    "`{slug}`: the base config has no permission groups folder \
                     (\"Berechtigungsgruppen\") for its group"
                ))
            })?;
            groups.push_child(g);
        }
        if let Some(node) = o.companions.get(1) {
            let folder = find_mut(&mut doc.xml.root, &|e| {
                e.name == "C" && e.attr("Type") == Some("PlaceCaption")
            })
            .expect("the room was put into this folder");
            let has_node = folder
                .child_elements()
                .any(|c| c.name == "nd" && c.attr("ctrlUuid") == Some(o.uuid.as_str()));
            if !has_node {
                let mut nd = Element::new("nd");
                for (k, v) in [
                    ("u", node.as_str()),
                    ("t", "1"),
                    ("ico", ROOM_ICON),
                    ("ctrlUuid", o.uuid.as_str()),
                ] {
                    nd.set_attr(k, v);
                }
                // After the folder's other nodes, before its rooms.
                let at = folder
                    .children
                    .iter()
                    .rposition(|n| matches!(n, Node::Element(e) if e.name == "nd"))
                    .map_or(0, |i| i + 1);
                folder.self_closing = false;
                folder.children.insert(at, Node::Element(nd));
            }
        }
    }
    rename_groups(doc, base);
    remove_gone(doc, base)
}

/// Loxone Config renames a permission group with its room or category:
/// so does a compile that renamed one (a label, a `.title`).
fn rename_groups(doc: &mut LoxoneDoc, base: &LoxoneDoc) {
    let was: std::collections::BTreeMap<String, Option<String>> = base
        .objects()
        .into_iter()
        .filter(|o| TYPES.contains(&o.block_type.as_str()))
        .map(|o| (o.uuid, o.title))
        .collect();
    let renamed: Vec<(String, String)> = doc
        .objects()
        .into_iter()
        .filter(|o| TYPES.contains(&o.block_type.as_str()))
        .filter(|o| was.get(&o.uuid).is_some_and(|t| *t != o.title))
        .filter_map(|o| {
            let el = doc.element_at(&o.path)?;
            Some((el.attr("RGR")?.to_string(), el.attr("Title")?.to_string()))
        })
        .collect();
    for (group, title) in renamed {
        if let Some(g) = find_mut(&mut doc.xml.root, &|e| is_c(e, &group)) {
            g.set_attr_raw("Title", &title);
        }
    }
}

/// A room or category the base has and the compiled document has not was
/// removed from source: its group and node go with it.
fn remove_gone(doc: &mut LoxoneDoc, base: &LoxoneDoc) -> Result<()> {
    let now: BTreeSet<String> = doc
        .objects()
        .into_iter()
        .filter(|o| TYPES.contains(&o.block_type.as_str()))
        .map(|o| o.uuid)
        .collect();
    for o in base.objects() {
        if !TYPES.contains(&o.block_type.as_str()) || now.contains(&o.uuid) {
            continue;
        }
        let el = base.element_at(&o.path).expect("path from objects()");
        if let Some(group) = el.attr("RGR") {
            remove_where(&mut doc.xml.root, &|e| is_c(e, group));
        }
        remove_where(&mut doc.xml.root, &|e| {
            e.name == "nd" && e.attr("ctrlUuid") == Some(o.uuid.as_str())
        });
        let users = count_refs(&doc.xml.root, &o.uuid);
        if users > 0 {
            let what = if o.block_type == "Place" {
                "room"
            } else {
                "category"
            };
            return Err(Error::Compile(format!(
                "the {what} {:?} ({}) is removed, but {users} object(s) still name it. \
                 Assign them another {what} first.",
                o.title.as_deref().unwrap_or_default(),
                o.uuid
            )));
        }
    }
    Ok(())
}

/// The order a save writes a room's or category's settings in (oracle
/// sessions 95 and 127).
const ORDER: &[&str] = &[
    "Icon", "First", "Rating", "UseFav", "CatGroup", "PGroup", "PType", "Sqm", "BkColor", "RGR",
];

/// The settings `names`, which the source may have added, go where Loxone
/// Config writes them.
pub(super) fn order_attrs(el: &mut Element, order: &[&str], names: &[&str]) {
    for name in names {
        let Some(at) = el.attrs.iter().position(|a| a.name == *name) else {
            continue;
        };
        let attr = el.attrs.remove(at);
        let names: Vec<&str> = el.attrs.iter().map(|a| a.name.as_str()).collect();
        let at = crate::settings::insert_position_in(order, &names, name);
        el.attrs.insert(at, attr);
    }
}

/// The "Berechtigungsgruppen" folder.
fn groups_folder(e: &Element) -> bool {
    e.name == "C" && e.attr("Type") == Some("LoxCaption") && e.attr("CaptionType") == Some("13")
}

pub(super) fn is_c(e: &Element, uuid: &str) -> bool {
    e.name == "C" && e.attr("U") == Some(uuid)
}

pub(super) fn find<'a>(el: &'a Element, pred: &dyn Fn(&Element) -> bool) -> Option<&'a Element> {
    if pred(el) {
        return Some(el);
    }
    el.child_elements().find_map(|c| find(c, pred))
}

pub(super) fn find_mut<'a>(
    el: &'a mut Element,
    pred: &dyn Fn(&Element) -> bool,
) -> Option<&'a mut Element> {
    if pred(el) {
        return Some(el);
    }
    el.child_elements_mut().find_map(|c| find_mut(c, pred))
}

fn remove_where(el: &mut Element, pred: &dyn Fn(&Element) -> bool) {
    el.children
        .retain(|n| !matches!(n, Node::Element(e) if pred(e)));
    for c in el.child_elements_mut() {
        remove_where(c, pred);
    }
}

/// How many elements name `uuid` in an attribute (`Pr=`, `Cr=`, …).
fn count_refs(el: &Element, uuid: &str) -> usize {
    let own = usize::from(el.attrs.iter().any(|a| a.value == uuid));
    own + el
        .child_elements()
        .map(|c| count_refs(c, uuid))
        .sum::<usize>()
}
