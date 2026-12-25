//! What an object records: *Statistics* in the properties pane of Loxone
//! Config 17.3, stored as `StatsType=` with *Delete statistics*
//! (`StatsAutoDel=`) and *Differential recording* (`StatsAcc=`). A meter
//! records into the groups of its `<statGrp>` children.
//!
//! In source it is one setting, `Statistics: on`, `off` or how often an
//! analog value is recorded (`5min`, `"every change"`). The other two and a
//! meter's groups stay as they are in the program file. The facts are in
//! docs/loxone-format.md (*Statistics*).

use crate::logic::{Unit, Value};
use crate::xml::{Attr, Element, Node};

/// The setting's name in source.
pub const SETTING: &str = "Statistics";

pub(crate) const TYPE: &str = "StatsType";
const AUTO_DELETE: &str = "StatsAutoDel";
const DIFFERENCE: &str = "StatsAcc";

/// The attributes a save writes after the statistics.
const AFTER: &[&str] = &["MailMode", "Mailer", "TRK_NE", "TRK_MAX", "NTXT", "NDOC"];

/// The recording kinds with a word (minutes for an interval), as the pane
/// offers them on an analog value. The averages (2 to 6) of older versions
/// have none: Loxone Config no longer offers them.
const EVERY_CHANGE: (&str, &str) = ("every change", "7");
const EVERY_MINUTE: (&str, &str) = ("every minute", "1");
const INTERVALS: [(u32, &str); 5] = [(5, "8"), (10, "9"), (15, "12"), (30, "10"), (60, "11")];

/// What an object records, which decides what the pane offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Records {
    /// On and off: every change.
    Digital,
    /// A number: every change, or one value per interval.
    Analog,
    /// Groups with an interval each.
    Groups,
    /// A runtime counter. Ticking the box writes 7, and opening the project
    /// again makes any kind a 5.
    Hours,
}

/// How a type tells what it records.
enum By {
    Type(Records),
    /// `Analog="true"` is analog, all else digital.
    Analog,
    /// *Frequency Counter* (`Counter="true"`) makes it analog.
    Counter,
    /// A memory flag's `Tp=`: 1 is analog, 2 a text, which records nothing.
    Flag,
}

/// The types whose *Statistics* section the pane was seen to show and a
/// save to keep (oracle sessions 122 to 124). `None` for a type without
/// one (a switch, a push button) and for those Lox Logic does not know: a
/// system variable or a weather value can be digital or analog, and
/// nothing in the file says which.
fn by(block_type: &str) -> Option<By> {
    Some(match block_type {
        "HourCounter" => By::Type(Records::Hours),
        "PresenceDetector" | "TreeSensor" | "TreeActor" | "LoxAIRsensor" | "LoxAIRactor"
        | "Actor" | "ModbusSensor" | "ModbusActor" => By::Type(Records::Digital),
        "AnalogStepper"
        | "HeatIRoomController2"
        | "TreeAsensor"
        | "TreeAactor"
        | "LoxAIRAsensor"
        | "LoxAIRAactor"
        | "VoltageOut"
        | "Lox1wireAsensor"
        | "ModbusASensor"
        | "ModbusAActor" => By::Type(Records::Analog),
        "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterAbsSt" | "MeterPUni" | "MeterPBi"
        | "MeterPSt" => By::Type(Records::Groups),
        "VirtualIn" | "StateV" | "VirtualHttpInCmd" | "VirtualUdpInCmd" | "VirtualOutCmd"
        | "VoltageIn" => By::Analog,
        "DigitalIn" => By::Counter,
        "Memory" => By::Flag,
        _ => return None,
    })
}

/// Whether objects of this type have the setting.
pub fn has(block_type: &str) -> bool {
    by(block_type).is_some()
}

/// Whether `name` is the statistics setting of `block_type`.
pub fn applies(block_type: &str, name: &str) -> bool {
    name == SETTING && has(block_type)
}

/// What the setting takes on `block_type`, for `loxli logic types` and the editor.
pub fn takes(block_type: &str) -> &'static str {
    match by(block_type) {
        Some(By::Type(r)) if r != Records::Analog => "on or off",
        _ => {
            "on or off, or for an analog value 5min, 10min, 15min, 30min, 60min, \
             \"every change\" or \"every minute\""
        }
    }
}

/// What this object records, `None` for a text and for a colour output (a
/// `CCap=` on an Air or Tree output): a save takes the statistics off one.
fn records(el: &Element) -> Option<Records> {
    let analog = |yes: bool| {
        if yes {
            Records::Analog
        } else {
            Records::Digital
        }
    };
    Some(match by(el.attr("Type").unwrap_or(""))? {
        By::Type(_) if el.attr("CCap").is_some() => return None,
        By::Type(r) => r,
        By::Analog => analog(el.attr("Analog") == Some("true")),
        By::Counter => analog(el.attr("Counter") == Some("true")),
        By::Flag => match el.attr("Tp") {
            None | Some("0") => Records::Digital,
            Some("1") => Records::Analog,
            Some(_) => return None,
        },
    })
}

/// The code `on` stands for: what ticking the box in the pane writes.
fn on(records: Records) -> &'static str {
    match records {
        Records::Digital => "7",
        Records::Analog => "11",
        Records::Groups => "8",
        Records::Hours => "5",
    }
}

/// The checked form of a source value: `on`, `off` or a `StatsType` code.
/// Whether the object records an analog value shows only on the element,
/// see [`write`].
pub(crate) fn encode(block_type: &str, value: &Value) -> Result<String, String> {
    let analog = !matches!(by(block_type), Some(By::Type(r)) if r != Records::Analog);
    let code = match value {
        Value::Bool(true) => return Ok("on".to_string()),
        Value::Bool(false) => return Ok("off".to_string()),
        Value::Str(word) if analog => [EVERY_CHANGE, EVERY_MINUTE]
            .iter()
            .find(|(w, _)| w == word)
            .map(|(_, code)| *code),
        Value::Unit { number, unit } if analog => {
            let minutes = number.parse::<u32>().ok().and_then(|n| match unit {
                Unit::Min => Some(n),
                Unit::H => n.checked_mul(60),
                _ => None,
            });
            INTERVALS
                .iter()
                .find(|(m, _)| Some(*m) == minutes)
                .map(|(_, code)| *code)
        }
        _ => None,
    };
    code.map(str::to_string)
        .ok_or_else(|| format!("is {}, not `{value}`", takes(block_type)))
}

/// Whether the object records anything.
fn recorded(el: &Element) -> Option<&str> {
    el.attr(TYPE).filter(|v| !v.is_empty() && *v != "0")
}

/// The statistics of an object as one text, `<StatsType>/<StatsAutoDel>/
/// <StatsAcc>` without empty ends: the original a claim gives back.
/// `None` where the object records nothing.
pub(crate) fn read(el: &Element) -> Option<String> {
    let mut out = recorded(el)?.to_string();
    let delete = el.attr(AUTO_DELETE).unwrap_or("");
    let difference = el.attr(DIFFERENCE).unwrap_or("");
    if !delete.is_empty() || !difference.is_empty() {
        out.push_str(&format!("/{delete}"));
    }
    if !difference.is_empty() {
        out.push_str(&format!("/{difference}"));
    }
    Some(out)
}

/// Gives an object the statistics [`read`] returned.
pub(crate) fn restore(el: &mut Element, original: Option<&str>) {
    if read(el).as_deref() == original {
        return;
    }
    for name in [TYPE, AUTO_DELETE, DIFFERENCE] {
        el.remove_attr(name);
    }
    let Some(original) = original else { return };
    let parts = original.splitn(3, '/').chain(std::iter::repeat(""));
    for (name, value) in [TYPE, AUTO_DELETE, DIFFERENCE].into_iter().zip(parts) {
        if !value.is_empty() {
            set(el, name, value);
        }
    }
}

/// Writes an [`encode`]d value. An object that already records keeps its
/// *Delete statistics* and *Differential recording*, `off` takes them away,
/// as unticking the box does. The error completes "`x.Statistics` …".
pub(crate) fn write(el: &mut Element, value: &str) -> Result<(), String> {
    if value == "off" {
        for name in [TYPE, AUTO_DELETE, DIFFERENCE] {
            el.remove_attr(name);
        }
        return Ok(());
    }
    let Some(records) = records(el) else {
        return Err("cannot be set here: a text or a colour output records nothing".into());
    };
    let code = match (value, records) {
        // Its two codes say the same.
        ("on", Records::Hours) if recorded(el).is_some() => return Ok(()),
        ("on", _) => on(records),
        (code, Records::Analog) => code,
        (code, _) if code == on(records) => code,
        _ => {
            return Err(
                "is `on` or `off` here: the object is digital, which records every change".into(),
            );
        }
    };
    set(el, TYPE, code);
    if records == Records::Groups {
        ensure_groups(el);
    }
    Ok(())
}

/// Makes a meter or a wallbox that records nothing record, which is what
/// Loxone Config does with one added to an energy flow monitor or a wallbox
/// manager.
pub(crate) fn record(el: &mut Element) {
    let wallbox = el.attr("Type") == Some("Wallbox");
    if recorded(el).is_none() && (wallbox || records(el) == Some(Records::Groups)) {
        set(el, TYPE, on(Records::Groups));
        ensure_groups(el);
    }
}

/// Sets one of the three attributes, a new one where a save writes it.
fn set(el: &mut Element, name: &str, value: &str) {
    if el.attr(name).is_some() {
        el.set_attr(name, value);
        return;
    }
    let own = [TYPE, AUTO_DELETE, DIFFERENCE];
    let later = own.iter().skip_while(|n| **n != name).chain(AFTER);
    let later: Vec<&str> = later.copied().collect();
    let at = el
        .attrs
        .iter()
        .position(|a| later.contains(&a.name.as_str()))
        .unwrap_or(el.attrs.len());
    el.attrs.insert(
        at,
        Attr {
            name: name.to_string(),
            value: value.to_string(),
        },
    );
}

/// Gives a meter without recording groups the ones a save gives it: the
/// power every 30 minutes, the meter reading and a storage's level every
/// hour.
fn ensure_groups(el: &mut Element) {
    if el.child_elements().any(|c| c.name == "statGrp") {
        return;
    }
    let storage = matches!(el.attr("Type"), Some("MeterAbsSt" | "MeterPSt"));
    let mut groups: Vec<&[(&str, &str)]> = vec![
        &[("id", "1"), ("m", "10")],
        &[("id", "2"), ("m", "11"), ("acc", "true")],
    ];
    if storage {
        groups.push(&[("id", "3"), ("m", "11")]);
    }
    for attrs in groups {
        let mut g = Element::new("statGrp");
        for (k, v) in attrs {
            g.set_attr(k, v);
        }
        g.self_closing = true;
        el.children.push(Node::Element(g));
    }
    el.self_closing = false;
}

/// The settings an object takes besides off, in the order of the dialog; empty
/// for one that records in no way the source knows.
pub(crate) fn choices(el: &Element) -> Vec<Value> {
    let Some(records) = records(el) else {
        return Vec::new();
    };
    if records != Records::Analog {
        return vec![Value::Bool(true)];
    }
    let words = [EVERY_CHANGE, EVERY_MINUTE].map(|(w, _)| Value::Str(w.to_string()));
    let times = INTERVALS.iter().map(|(minutes, _)| match minutes {
        60 => Value::Bool(true),
        n => Value::Unit {
            number: n.to_string(),
            unit: Unit::Min,
        },
    });
    words.into_iter().chain(times).collect()
}

/// The setting to state in source, `None` where the object records nothing
/// (as a new one does) or in a way the source has no word for: that is
/// carried.
pub(crate) fn lifted(el: &Element) -> Option<Value> {
    let code = recorded(el)?;
    let records = records(el)?;
    if code == on(records) || (records, code) == (Records::Hours, "7") {
        return Some(Value::Bool(true));
    }
    if records != Records::Analog {
        return None;
    }
    if let Some((word, _)) = [EVERY_CHANGE, EVERY_MINUTE].iter().find(|w| w.1 == code) {
        return Some(Value::Str((*word).to_string()));
    }
    let (minutes, _) = INTERVALS.iter().find(|(_, c)| *c == code)?;
    Some(Value::Unit {
        number: minutes.to_string(),
        unit: Unit::Min,
    })
}

/// The recording kind for the comparison: `StatsType` as it stands, and one
/// for both kinds of a runtime counter, which turns 7 into 5 by itself.
pub(crate) fn compared(el: &Element) -> Option<String> {
    let code = el.attr(TYPE)?;
    let same = matches!(lifted(el), Some(Value::Bool(_))) && records(el) == Some(Records::Hours);
    Some(if same { "5" } else { code }.to_string())
}

/// How the diff shows the recording kind of an object: the word of the
/// source, or what a kind without one records.
pub(crate) fn shown(el: &Element) -> Option<String> {
    let code = recorded(el)?;
    Some(match lifted(el) {
        Some(Value::Bool(_)) if records(el) == Some(Records::Analog) => "60min".to_string(),
        Some(Value::Bool(_)) => "on".to_string(),
        Some(Value::Str(word)) => word,
        Some(v) => v.to_string(),
        None => match code {
            "2" => "average of 1min".to_string(),
            "3" => "average of 5min".to_string(),
            "4" => "average of 10min".to_string(),
            "5" => "average of 30min".to_string(),
            "6" => "average of 60min".to_string(),
            _ => format!("StatsType {code}"),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(attrs: &str) -> Element {
        crate::xml::XmlDocument::parse(format!("<C {attrs}><IoData/></C>").as_bytes())
            .unwrap()
            .root
    }

    fn attrs(el: &Element) -> String {
        let all: Vec<String> = el
            .attrs
            .iter()
            .map(|a| format!("{}={}", a.name, a.value))
            .collect();
        all.join(" ")
    }

    fn written(object_attrs: &str, value: &str) -> Result<String, String> {
        let mut el = object(object_attrs);
        write(&mut el, value)?;
        Ok(attrs(&el))
    }

    fn min(n: &str) -> Value {
        Value::Unit {
            number: n.into(),
            unit: Unit::Min,
        }
    }

    #[test]
    fn on_is_what_ticking_the_box_writes() {
        let on = |a: &str| written(a, "on").unwrap();
        assert!(on(r#"Type="Memory""#).ends_with("StatsType=7"));
        assert!(on(r#"Type="Memory" Tp="1""#).ends_with("StatsType=11"));
        assert!(on(r#"Type="VirtualIn" Analog="false""#).ends_with("StatsType=7"));
        assert!(on(r#"Type="VoltageIn" Analog="true""#).ends_with("StatsType=11"));
        assert!(on(r#"Type="DigitalIn" Counter="true""#).ends_with("StatsType=11"));
        assert!(on(r#"Type="TreeActor""#).ends_with("StatsType=7"));
        assert!(on(r#"Type="MeterDig""#).ends_with("StatsType=8"));
        assert!(written(r#"Type="Memory" Tp="2""#, "on").is_err());
        assert!(written(r#"Type="TreeAactor" CCap="31" Analog="true""#, "on").is_err());
    }

    #[test]
    fn a_runtime_counters_two_kinds_are_one() {
        let ticked = r#"Type="HourCounter" StatsType="7" StatsAutoDel="1""#;
        let opened = r#"Type="HourCounter" StatsType="5" StatsAutoDel="1""#;
        assert!(
            written(r#"Type="HourCounter""#, "on")
                .unwrap()
                .ends_with("StatsType=5")
        );
        for a in [ticked, opened] {
            let el = object(a);
            assert_eq!(lifted(&el).unwrap().to_string(), "on");
            assert_eq!(written(a, "on").unwrap(), attrs(&el), "kept as it is");
            assert_eq!(compared(&el).as_deref(), Some("5"));
        }
        assert_eq!(compared(&object(r#"Type="HourCounter""#)), None);
        let flag = object(r#"Type="Memory" StatsType="7""#);
        assert_eq!(compared(&flag).as_deref(), Some("7"));
    }

    #[test]
    fn an_interval_is_for_an_analog_value() {
        assert_eq!(encode("Memory", &min("5")).unwrap(), "8");
        assert_eq!(encode("Memory", &min("60")).unwrap(), "11");
        assert_eq!(
            encode(
                "VirtualIn",
                &Value::Unit {
                    number: "1".into(),
                    unit: Unit::H
                }
            )
            .unwrap(),
            "11"
        );
        assert!(encode("Memory", &min("7")).is_err());
        assert!(encode("Memory", &Value::Str("hourly".into())).is_err());
        assert!(encode("Memory", &Value::Number("8".into())).is_err());
        // The type alone rules it out, or only the element does.
        assert!(encode("TreeSensor", &min("5")).is_err());
        assert!(encode("MeterDig", &min("5")).is_err());
        assert!(written(r#"Type="Memory" Tp="0""#, "8").is_err());
        assert!(written(r#"Type="Memory" Tp="1""#, "8").is_ok());
    }

    #[test]
    fn the_other_two_stay_and_go_with_off() {
        let all =
            r#"Type="Memory" Tp="1" StatsType="11" StatsAutoDel="3" StatsAcc="true" NTXT="n""#;
        assert_eq!(
            written(all, "8").unwrap(),
            "Type=Memory Tp=1 StatsType=8 StatsAutoDel=3 StatsAcc=true NTXT=n"
        );
        assert_eq!(written(all, "off").unwrap(), "Type=Memory Tp=1 NTXT=n");
        // A new one goes before what a save writes after it.
        assert_eq!(
            written(r#"Type="PresenceDetector" DEVS="" TRK_NE="0""#, "on").unwrap(),
            "Type=PresenceDetector DEVS= StatsType=7 TRK_NE=0"
        );
    }

    #[test]
    fn an_original_comes_back_whole() {
        for original in [
            "StatsType=11 StatsAutoDel=3 StatsAcc=true",
            "StatsType=11 StatsAcc=true",
            "StatsType=8 StatsAutoDel=24",
            "StatsType=7",
        ] {
            let xml = original
                .split(' ')
                .map(|a| a.replace('=', "=\"") + "\"")
                .collect::<Vec<_>>()
                .join(" ");
            let mut el = object(&format!(r#"Type="Memory" Tp="1" {xml} NTXT="n""#));
            let kept = read(&el);
            write(&mut el, "off").unwrap();
            assert_eq!(read(&el), None);
            restore(&mut el, kept.as_deref());
            assert_eq!(attrs(&el), format!("Type=Memory Tp=1 {original} NTXT=n"));
            restore(&mut el, None);
            assert_eq!(attrs(&el), "Type=Memory Tp=1 NTXT=n");
        }
    }

    #[test]
    fn a_kind_without_a_word_is_not_lifted() {
        let lift = |a: &str| lifted(&object(a)).map(|v| v.to_string());
        assert_eq!(lift(r#"Type="Memory""#), None);
        assert_eq!(
            lift(r#"Type="Memory" StatsType="7""#).as_deref(),
            Some("on")
        );
        assert_eq!(lift(r#"Type="Memory" StatsType="11""#), None);
        let analog = |code: &str| lift(&format!(r#"Type="Memory" Tp="1" StatsType="{code}""#));
        assert_eq!(analog("11").as_deref(), Some("on"));
        assert_eq!(analog("12").as_deref(), Some("15min"));
        assert_eq!(analog("7").as_deref(), Some("\"every change\""));
        assert_eq!(analog("6"), None);
        assert_eq!(lift(r#"Type="EFM" StatsType="8""#), None);
        // What is lifted compiles to the same code.
        for code in ["1", "7", "8", "9", "10", "12"] {
            let el = object(&format!(r#"Type="Memory" Tp="1" StatsType="{code}""#));
            assert_eq!(encode("Memory", &lifted(&el).unwrap()).unwrap(), code);
        }
    }

    #[test]
    fn a_meter_without_groups_gets_the_ones_a_save_writes() {
        let groups = |ty: &str| {
            let mut el = object(&format!(r#"Type="{ty}""#));
            write(&mut el, "on").unwrap();
            write(&mut el, "on").unwrap();
            el.child_elements()
                .filter(|c| c.name == "statGrp")
                .map(attrs)
                .collect::<Vec<_>>()
        };
        assert_eq!(groups("MeterAbsBi"), ["id=1 m=10", "id=2 m=11 acc=true"]);
        assert_eq!(groups("MeterPSt").len(), 3);
    }
}
