//! The app settings of an object: what its `<IoData>` child holds beside
//! the room and the category. *Use in User Interface* (`Visu=`), the stars
//! (`Rating=`), the favourite (`UseInFav=`), *User interface password*
//! (`VisuPwd=`) and the icon (`IconV=`), as the
//! properties pane of Loxone Config 17.3 shows them on a block, an input or
//! an output.
//!
//! In source they bind like any parameter (`Rating: 5`, `UseFav: on`,
//! `Visu: off`, `Icon: "lightbulb-3"`), or claim the value of an extern (`x.Rating = 5`). The
//! facts are in docs/loxone-format.md (*The app entry*).

use crate::logic::Value;
use crate::xml::{Attr, Element, Node, escape};

/// The settings, in the order Loxone Config writes their attributes. The
/// favourite and the icon have the names they have on a room (`UseFav=`,
/// `Icon=`).
pub const SETTINGS: [&str; 5] = ["Visu", PASSWORD, "Rating", "UseFav", ICON];

/// The setting that asks for the visualization password before the object
/// can be switched.
pub(crate) const PASSWORD: &str = "VisuPwd";

/// The setting for the icon, see [`crate::icons`].
pub(crate) const ICON: &str = "Icon";

/// The highest rating: a save drops a higher one.
const STARS: u32 = 10;

/// The attribute of `<IoData>` a setting is stored in.
fn attr(name: &str) -> Option<&'static str> {
    match name {
        "Visu" => Some("Visu"),
        PASSWORD => Some("VisuPwd"),
        "Rating" => Some("Rating"),
        "UseFav" => Some("UseInFav"),
        ICON => Some("IconV"),
        _ => None,
    }
}

/// The order a save writes the attributes of `<IoData>` in.
pub(crate) const ORDER: &[&str] = &[
    "Visu", "VisuPwd", "Cr", "Pr", "Ugr", "Ugx", "Rating", "UseInFav", "St", "Sf", "Sm", "IconV",
];

/// The `<IoData>` a Loxone Config save gives a new block of a type (17.3,
/// oracle sessions 120 and 126), `None` for a block without an app entry: a save
/// drops the element from a gate or a comparator.
fn block_default(block_type: &str) -> Option<&'static [(&'static str, &'static str)]> {
    Some(match block_type {
        "Memory" | "JoinWindowSensor" | "Ping" | "AlarmChain" => &[],
        "PushButton"
        | "PButtonT"
        | "AutoJalousie"
        | "PulseAt"
        | "DayTimer"
        | "StairwayLS"
        | "State"
        | "StateV"
        | "HourCounter"
        | "Radio"
        | "Radio2"
        | "PushDimmer"
        | "AlarmClock"
        | "PresenceDetector"
        | "Ventilation"
        | "PVProductionForecast"
        | "MeterDig"
        | "MeterAbsUni"
        | "MeterAbsBi"
        | "MeterAbsSt"
        | "MeterPUni"
        | "MeterPBi"
        | "MeterPSt"
        | "Alarm"
        | "SmokeAlarm"
        | "LoadShed"
        | "SpotOpt"
        | "PushButton2"
        | "PushButtonSel"
        | "PushButton2Sel"
        | "StepSel"
        | "MultiFuncSW"
        | "Leaf"
        | "Heatmixer" => &[("Visu", "true")],
        "Door" | "RoofWindow" => &[("Visu", "true"), ("St", "4")],
        "VirtualIn" => &[("Visu", "true"), ("St", "2")],
        "LightController2" | "CentralShade" | "CentralLight" | "WindowsMonitor" | "Irrigation"
        | "StatusMonitor" | "MailBox" | "CentralPresence" | "CentralRoofwindow" | "HvacAC" => {
            &[("Visu", "true"), ("Rating", "1")]
        }
        "AcControl" => &[("Visu", "true"), ("Rating", "5")],
        "HeatIRoomController2" => &[("Visu", "true"), ("Rating", "2"), ("St", "4")],
        "EFM" | "EnergyManager2" | "Wallbox" | "WBEM" | "CentralAlarm" | "CentralGate" => {
            &[("Visu", "true"), ("UseInFav", "true")]
        }
        _ => return None,
    })
}

/// Other objects whose app settings the source may set: the properties
/// pane shows them, or real configs carry them, and a save keeps them.
const OTHERS: &[&str] = &[
    // Blocks a device brings.
    "NfcCodeTouch",
    "Intercom",
    // Virtual and Modbus inputs and outputs, operating modes.
    "VirtualTextIn",
    "VirtualHttpInCmd",
    "VirtualUdpInCmd",
    "VirtualOutCmd",
    "ModbusASensor",
    "ModbusSensor",
    "ModbusAActor",
    "ModbusActor",
    "Mode",
    // A tracker, the list of messages the app shows.
    "Tracker",
    // Hardware inputs and outputs, and the system's own values.
    "TreeSensor",
    "TreeAsensor",
    "TreeActor",
    "TreeAactor",
    "LoxAIRsensor",
    "LoxAIRAsensor",
    "LoxAIRactor",
    "LoxAIRAactor",
    "DigitalIn",
    "VoltageIn",
    "Actor",
    "Lox1wireAsensor",
    "SysVar",
    "Online",
    "WeatherData",
];

/// Whether objects of this type have app settings the source may set.
pub fn has_entry(block_type: &str) -> bool {
    block_default(block_type).is_some() || OTHERS.contains(&block_type)
}

/// Whether `name` is an app setting.
pub fn is_setting(name: &str) -> bool {
    attr(name).is_some()
}

/// Whether `name` is an app setting of `block_type`. A room's or
/// category's `Rating` is not: it is an attribute of the object itself.
pub fn applies(block_type: &str, name: &str) -> bool {
    is_setting(name) && has_entry(block_type) && (name != PASSWORD || has_password(block_type))
}

/// Whether Loxone Config asks for the visualization password on the type:
/// the panes of the blocks have the field, except those that only show
/// something, and the smoke alarm, which anybody may acknowledge (oracle
/// session 128). Beside them the types real configs carry it on.
fn has_password(block_type: &str) -> bool {
    match block_type {
        "JoinWindowSensor" | "AlarmChain" | "Ping" | "State" | "StateV" | "SmokeAlarm"
        | "WindowsMonitor" => false,
        "NfcCodeTouch" => true,
        t => has_default(t),
    }
}

/// Whether the type is a block or a virtual input a save gives an app entry.
pub(crate) fn has_default(block_type: &str) -> bool {
    block_default(block_type).is_some()
}

/// Whether the setting is `on` or `off`.
pub(crate) fn is_switch(name: &str) -> bool {
    matches!(name, "Visu" | PASSWORD | "UseFav")
}

/// The stored form of a source value, or what the setting takes.
pub(crate) fn encode(name: &str, value: &Value) -> Result<String, String> {
    if name == ICON {
        let Value::Str(icon) = value else {
            return Err(format!(
                "takes the name of an icon in quotes, not `{value}`"
            ));
        };
        return crate::icons::value(icon).ok_or_else(|| {
            let near = crate::logic::suggest(icon, crate::icons::search(""));
            format!("takes an icon from the list of `loxli logic icons`, or \"none\", not `{icon}`{near}")
        });
    }
    match value {
        Value::Bool(b) if is_switch(name) => Ok(b.to_string()),
        Value::Number(n) if !is_switch(name) && n.parse::<u32>().is_ok_and(|n| n <= STARS) => {
            Ok(n.parse::<u32>().expect("checked").to_string())
        }
        _ if is_switch(name) => Err(format!(
            "is on or off. Write `{name}: on` or `{name}: off`, not `{value}`"
        )),
        _ => Err(format!(
            "takes 0 to {STARS} stars, a whole number, not `{value}`"
        )),
    }
}

/// The object's `<IoData>`. An empty `<IoData/>` counts as none: a save
/// fills in the type's default, and keeps `<IoData></IoData>` empty.
fn entry(el: &Element) -> Option<&Element> {
    el.child_elements()
        .find(|c| c.name == "IoData")
        .filter(|io| !(io.attrs.is_empty() && io.self_closing))
}

/// Whether the object has an app entry to set anything on.
pub(crate) fn present(el: &Element) -> bool {
    entry(el).is_some()
}

/// A setting's value on an object, `None` where it is off or 0: a save
/// writes neither.
pub(crate) fn read(el: &Element, name: &str) -> Option<String> {
    let v = entry(el)?.attr_decoded(attr(name)?)?.into_owned();
    (!off(&v)).then_some(v)
}

fn off(value: &str) -> bool {
    value.is_empty() || value == "false" || crate::connectors::is_zero(value)
}

/// Every setting an object has, for the comparison. A block without an app
/// entry (minted, never saved by Loxone Config) counts as having the one a
/// save gives it, so that the save is no change.
pub(crate) fn fields(el: &Element) -> Vec<(&'static str, String)> {
    if !present(el) {
        let default = block_default(el.attr("Type").unwrap_or("")).unwrap_or(&[]);
        return SETTINGS
            .iter()
            .filter_map(|n| {
                let (_, v) = default.iter().find(|(k, _)| Some(*k) == attr(n))?;
                Some((*n, v.to_string()))
            })
            .collect();
    }
    SETTINGS
        .iter()
        .filter_map(|n| Some((*n, read(el, n)?)))
        .collect()
}

/// Writes a setting onto an object's `<IoData>`, off and 0 as no
/// attribute.
pub(crate) fn write(el: &mut Element, name: &str, value: Option<&str>) {
    let Some(attr) = attr(name) else { return };
    let value = value.filter(|v| !off(v));
    if read(el, name).as_deref() == value {
        return;
    }
    let Some(io) = el.child_elements_mut().find(|c| c.name == "IoData") else {
        return;
    };
    match value {
        Some(v) => set(io, attr, v),
        None => {
            io.remove_attr(attr);
        }
    }
    shape(io);
}

/// Sets an attribute of `<IoData>`, a new one where a save writes it.
pub(crate) fn set(io: &mut Element, name: &str, value: &str) {
    if io.attr(name).is_some() {
        io.set_attr(name, value);
        return;
    }
    let names: Vec<&str> = io.attrs.iter().map(|a| a.name.as_str()).collect();
    let at = crate::settings::insert_position_in(ORDER, &names, name);
    io.attrs.insert(
        at,
        Attr {
            name: name.to_string(),
            value: escape(value).into_owned(),
        },
    );
    shape(io);
}

/// An element without attributes stays `<IoData></IoData>`: a save reads
/// `<IoData/>` as missing.
fn shape(io: &mut Element) {
    io.self_closing = !io.attrs.is_empty() && io.children.is_empty();
}

/// Gives a block without an app entry (minted, never saved by Loxone
/// Config) the one a save gives it, after its connectors.
pub(crate) fn ensure(el: &mut Element) {
    if present(el) {
        return;
    }
    let default = block_default(el.attr("Type").unwrap_or("")).unwrap_or(&[("Visu", "true")]);
    el.children
        .retain(|n| !matches!(n, Node::Element(e) if e.name == "IoData"));
    let mut io = Element::new("IoData");
    for (k, v) in default {
        io.set_attr(k, v);
    }
    shape(&mut io);
    let at = el
        .children
        .iter()
        .rposition(|n| matches!(n, Node::Element(e) if e.name == "Co"))
        .map_or(el.children.len(), |i| i + 1);
    el.self_closing = false;
    el.children.insert(at, Node::Element(io));
}

/// The app settings to state in source: those that differ from what a save
/// gives a new block of the type. A value the source could not state (11
/// stars) is left out, and carried.
pub(crate) fn lifted(el: &Element) -> Vec<(&'static str, Value)> {
    let block_type = el.attr("Type").unwrap_or("");
    if !has_entry(block_type) || !present(el) {
        return Vec::new();
    }
    let default = |name: &str| {
        block_default(block_type)?
            .iter()
            .find(|(k, _)| Some(*k) == attr(name))
            .map(|(_, v)| *v)
    };
    SETTINGS
        .iter()
        .filter(|name| applies(block_type, name))
        .filter_map(|name| {
            let now = read(el, name);
            if now.as_deref() == default(name) {
                return None;
            }
            let value = if *name == ICON {
                Value::Str(crate::icons::name(&now?)?.to_string())
            } else if is_switch(name) {
                match now.as_deref() {
                    None => Value::Bool(false),
                    Some("true") => Value::Bool(true),
                    Some(_) => return None,
                }
            } else {
                Value::Number(now.unwrap_or_else(|| "0".to_string()))
            };
            encode(name, &value).ok()?;
            Some((*name, value))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(ty: &str, io: &str) -> Element {
        let xml = format!("<C Type=\"{ty}\"><Co K=\"Q\"/>{io}</C>");
        crate::xml::XmlDocument::parse(xml.as_bytes()).unwrap().root
    }

    fn text(el: &Element) -> String {
        let doc = crate::xml::XmlDocument::parse(b"<x/>").unwrap();
        let mut doc = doc;
        doc.root = el.clone();
        String::from_utf8(doc.to_bytes()).unwrap()
    }

    #[test]
    fn an_attribute_goes_where_a_save_writes_it() {
        let mut el = object(
            "PushButton",
            r#"<IoData Visu="true" Cr="c" Pr="p" St="2"/>"#,
        );
        write(&mut el, "UseFav", Some("true"));
        write(&mut el, "Rating", Some("3"));
        assert!(
            text(&el).contains(
                r#"<IoData Visu="true" Cr="c" Pr="p" Rating="3" UseInFav="true" St="2"/>"#
            ),
            "{}",
            text(&el)
        );
        write(&mut el, "Icon", Some("00000153-00ff-0000-0000000000000000"));
        assert!(
            text(&el).contains(r#" St="2" IconV="00000153-00ff-0000-0000000000000000"/>"#),
            "{}",
            text(&el)
        );
        write(&mut el, "Icon", Some(""));
        write(&mut el, "Rating", Some("0"));
        write(&mut el, "UseFav", Some("false"));
        assert!(text(&el).contains(r#"<IoData Visu="true" Cr="c" Pr="p" St="2"/>"#));
    }

    #[test]
    fn an_entry_without_attributes_stays_open() {
        let mut el = object("PushButton", r#"<IoData Visu="true"/>"#);
        write(&mut el, "Visu", Some("false"));
        assert!(text(&el).contains("<IoData></IoData>"), "{}", text(&el));
        write(&mut el, "Visu", Some("true"));
        assert!(text(&el).contains(r#"<IoData Visu="true"/>"#));
    }

    #[test]
    fn what_a_save_writes_anyway_is_not_lifted() {
        let lift = |ty: &str, io: &str| -> Vec<String> {
            lifted(&object(ty, io))
                .into_iter()
                .map(|(n, v)| format!("{n}: {v}"))
                .collect()
        };
        assert!(lift("PushButton", r#"<IoData Visu="true"/>"#).is_empty());
        assert_eq!(lift("PushButton", "<IoData></IoData>"), ["Visu: off"]);
        // No entry yet: a save fills in the default.
        assert!(lift("PushButton", "<IoData/>").is_empty());
        assert!(lift("PushButton", "").is_empty());
        assert_eq!(
            lift("AcControl", r#"<IoData Visu="true" UseInFav="true"/>"#),
            ["Rating: 0", "UseFav: on"]
        );
        assert_eq!(lift("Memory", r#"<IoData Visu="true"/>"#), ["Visu: on"]);
        assert_eq!(
            lift("Actor", r#"<IoData Rating="4" St="2"/>"#),
            ["Rating: 4"]
        );
        assert_eq!(
            lift(
                "PushButton",
                r#"<IoData Visu="true" IconV="00000153-00ff-0000-0000000000000000"/>"#
            ),
            [r#"Icon: "lightbulb-3""#]
        );
        // A symbol of the project has no name in source.
        assert!(
            lift(
                "PushButton",
                r#"<IoData Visu="true" IconV="00000000-0000-001a-2000000000000000"/>"#
            )
            .is_empty()
        );
        // A gate has no entry, and no save writes 11 stars.
        assert!(lift("And", r#"<IoData Visu="true"/>"#).is_empty());
        assert!(lift("PushButton", r#"<IoData Visu="true" Rating="11"/>"#).is_empty());
    }

    #[test]
    fn a_rating_is_ten_stars_at_most() {
        assert_eq!(encode("Rating", &Value::Number("10".into())).unwrap(), "10");
        assert!(encode("Rating", &Value::Number("11".into())).is_err());
        assert!(encode("Rating", &Value::Number("2.5".into())).is_err());
        assert!(encode("Rating", &Value::Bool(true)).is_err());
        assert!(encode("UseFav", &Value::Number("1".into())).is_err());
    }
}
