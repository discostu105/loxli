//! The settings of an object as the fields of a form: which there are, what
//! each holds, what it takes, and the source value for a new content.
//!
//! The lists come from the tables the compiler checks against (connectors,
//! ranges, attribute settings), so a field here is one the source can set. A
//! content is read as decompile reads it.

use serde::{Deserialize, Serialize};

use crate::LoxoneDoc;
use crate::connectors::{self as con, PortDir};
use crate::logic::{Value, attr_source, clock_text, duration_value, groups};
use crate::xml::Element;

/// The settings that say which physical device an Intercom or a 1-Wire device
/// is. Another device takes its place when they get its numbers. Empty for
/// every other type.
pub fn device_numbers(block_type: &str) -> Vec<&'static str> {
    (crate::settings::IDENTITY.iter())
        .filter(|(typ, _)| *typ == block_type)
        .map(|(_, name)| *name)
        .collect()
}

/// A number of [`device_numbers`] as the program file has it: without colons
/// and dots, in capital letters. The error says what is wrong with it.
pub fn device_number(setting: &str, text: &str) -> Result<String, String> {
    crate::settings::encode_identity(setting, text)
}

/// The [`device_numbers`] of all devices in a program: the UUID of the device,
/// the setting and its value.
pub fn devices_by_number(doc: &LoxoneDoc) -> Vec<(String, &'static str, String)> {
    let mut out = Vec::new();
    let numbered = |el: &Element| (el.attr("Type")).is_some_and(|t| !device_numbers(t).is_empty());
    for o in doc.objects_where(&numbered) {
        for name in device_numbers(&o.block_type) {
            let value = doc.element_at(&o.path).and_then(|el| el.attr(name));
            out.push((o.uuid.clone(), name, value.unwrap_or_default().to_string()));
        }
    }
    out
}

/// What a field holds: `on`, a number in the field's unit, or a text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Content {
    On(bool),
    Number(f64),
    Text(String),
}

/// One of the contents a field offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub content: Content,
    pub name: String,
    /// What the source writes for it.
    value: Value,
}

impl Choice {
    fn new(value: Value, name: &str) -> Choice {
        let content = match &value {
            Value::Number(n) => Content::Number(number(n).unwrap_or(0.0)),
            Value::Bool(b) => Content::Text(if *b { "on" } else { "off" }.to_string()),
            Value::Str(s) => Content::Text(s.clone()),
            v => Content::Text(v.to_string()),
        };
        Choice {
            content,
            name: name.to_string(),
            value,
        }
    }
}

/// What a field takes.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Number,
    Switch,
    /// One of these. A number of the program file that none stands for is
    /// allowed as well.
    Choice(Vec<Choice>),
    Text {
        /// It may be empty.
        empty: bool,
        /// Characters.
        max: Option<usize>,
    },
    /// A time of day, in minutes since midnight.
    Clock,
    /// 0 to 10.
    Stars,
    /// The name of an icon ([`crate::icons`]) or `none`.
    Icon,
}

/// Where a field belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// How the block works.
    Setting,
    /// The value of an input nothing is connected to.
    Input,
    /// How the app shows it.
    App,
    /// What it records.
    Statistics,
}

/// One setting of an object.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Its name in the source.
    pub name: String,
    pub kind: Kind,
    pub group: Group,
    /// `None`: the program file holds something the source has no word for.
    pub content: Option<Content>,
    /// What a new block has, where that is known.
    pub default: Option<Content>,
    /// The documented unit.
    pub unit: Option<&'static str>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// What it does, where Loxone documents it.
    pub help: Option<String>,
    /// The load or state it is about, from 1.
    pub row: Option<usize>,
    /// Something is connected, which decides it.
    pub wired: bool,
    /// The source can also set it on an object it does not declare
    /// (`extern`), or on an input or output of a device.
    pub anywhere: bool,
}

/// Numbers with a meaning: what `port_doc` says about them.
fn numbers(block_type: &str, port: &str) -> Option<&'static [(i32, &'static str)]> {
    const AIR: &[(i32, &str)] = &[
        (1, "auto"),
        (2, "position 1"),
        (3, "position 2"),
        (4, "position 3"),
        (5, "position 4"),
        (6, "position 5"),
        (7, "swing"),
        (8, "no swing"),
    ];
    Some(match (block_type, port) {
        ("AutoJalousie", "AutoShadeEnd") => &[
            (0, "nothing"),
            (1, "open"),
            (2, "close"),
            (3, "slats level"),
        ],
        ("AutoJalousie", "Type") => &[
            (0, "venetian blinds"),
            (1, "roller blinds"),
            (2, "curtains (2)"),
            (3, "curtains (3)"),
            (4, "curtains (4)"),
            (5, "curtains (5)"),
            (6, "awning"),
        ],
        ("HourCounter", "Unit") => &[(0, "seconds"), (1, "minutes"), (2, "hours"), (3, "days")],
        ("AnalogStepper", "Direction") => &[(0, "up"), (1, "down")],
        ("AcControl", "Mode") => &[
            (1, "auto"),
            (2, "heat"),
            (3, "cool"),
            (4, "dry"),
            (5, "fan"),
        ],
        ("AcControl" | "HeatIRoomController2", "AirDirection") => AIR,
        ("Heatmixer", "OffMode") => &[(0, "stays as it is"), (1, "open"), (2, "closed")],
        ("HvacAC", "Mode") => &[
            (0, "off"),
            (1, "automatic"),
            (2, "heating only"),
            (3, "cooling only"),
        ],
        ("HvacAC", "OutdoorTempMode") => &[
            (0, "not used"),
            (1, "average of the last 48 h"),
            (2, "average of the next 48 h"),
            (3, "now"),
        ],
        ("NfcCodeTouch", "Authentication") => &[
            (0, "code and NFC"),
            (1, "code or NFC"),
            (2, "NFC"),
            (3, "code"),
            (4, "OCPP or NFC"),
        ],
        ("Place", "PType") => &[
            (1, "bedroom"),
            (2, "common room"),
            (3, "thoroughfare"),
            (4, "central"),
            (5, "other"),
            (6, "outdoor area"),
        ],
        // What the value becomes after the timeout.
        ("VirtualUdpInCmd", "ValOT") => &[(0, "the default value"), (1, "the last value")],
        _ => return None,
    })
}

/// Connectors that are on or off: what `port_doc` says about them.
fn is_switch(block_type: &str, port: &str) -> bool {
    matches!(
        (block_type, port),
        (_, "Remanence")
            | ("DayTimer", "Manual")
            | (
                "LightController2",
                "DimMode" | "LastValue" | "RgbAlternative"
            )
            | ("Radio" | "Radio2" | "StepSel", "SkipOff")
            | ("PushDimmer", "DimWrap" | "OnToMax")
            | ("AlarmClock", "SoundFadeIn")
            | ("Heatmixer", "Cooling" | "Invert")
            | ("Alarm", "ArmOpenContact" | "AutoConfirm" | "TestMode")
            | ("SmokeAlarm", "Autoconfirm")
            | ("NfcCodeTouch", "NightLight")
            | ("Intercom", "ButtonLight")
    )
}

fn number(raw: &str) -> Option<f64> {
    raw.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The content of a stored value.
fn content(kind: &Kind, raw: &str) -> Option<Content> {
    Some(match kind {
        Kind::Switch => match raw {
            "true" => Content::On(true),
            "false" | "" => Content::On(false),
            n => Content::On(number(n)? != 0.0),
        },
        Kind::Number | Kind::Stars | Kind::Choice(_) => Content::Number(number(raw)?),
        Kind::Clock => Content::Number(number(raw)? / 60.0),
        Kind::Text { .. } | Kind::Icon => Content::Text(raw.to_string()),
    })
}

/// A source value, as a content.
fn held(value: &Value, raw: &str) -> Option<Content> {
    Some(match value {
        Value::Bool(b) => Content::On(*b),
        Value::Str(s) => Content::Text(s.clone()),
        Value::Clock(_) => Content::Number(number(raw)? / 60.0),
        _ => Content::Number(number(raw)?),
    })
}

/// The settings of an object. Empty for a type Lox Logic does not know.
pub fn fields(el: &Element) -> Vec<Field> {
    let block_type = el.attr("Type").unwrap_or("");
    let mut out = ports(el, block_type);
    attributes(el, block_type, &mut out);
    out
}

/// What a calendar entry says: the operating mode it switches on, and the days
/// in words ("1 October to 30 April every year").
pub fn calendar(doc: &crate::LoxoneDoc, el: &Element) -> (Option<String>, Option<String>) {
    let number = el.attr("CalType").map_or(Ok(0), str::parse::<i64>).ok();
    let mode = (crate::doc::config_modes(doc).into_iter())
        .find(|(_, _, n)| Some(*n) == number)
        .map(|(_, title, _)| title);
    let days = crate::logic::calendar::date_words(|n| el.attr_decoded(n).map(Into::into));
    (mode, days)
}

/// One setting of an object, by its name in the source.
pub fn field(el: &Element, name: &str) -> Option<Field> {
    fields(el).into_iter().find(|f| f.name == name)
}

/// The parameters, and the inputs that take a value.
fn ports(el: &Element, block_type: &str) -> Vec<Field> {
    let Some(specs) = con::builtin(block_type) else {
        return Vec::new();
    };
    let hidden = con::hidden_ports(block_type, |a| el.attr(a)).map_or(&[][..], |(p, _)| p);
    let mut out = Vec::new();
    for p in crate::doc::ports(el) {
        // An inverted connector stays with Loxone Config.
        let Some(spec) = specs.iter().find(|s| s.key == p.key).filter(|_| !p.inv) else {
            continue;
        };
        if hidden.contains(&spec.key) || !matches!(spec.dir, PortDir::Input | PortDir::Param) {
            continue;
        }
        let name = crate::port_names::name_of(block_type, spec.key);
        let meta = crate::port_meta::port_meta(block_type, name);
        let default = crate::gui_defaults::gui_default(block_type, spec.key)
            .or_else(|| con::added_default(block_type, spec.key))
            .or_else(|| meta.and_then(|m| m.default))
            .or_else(|| crate::observed_defaults::observed_default(block_type, spec.key));
        let wired = !p.inputs.is_empty();
        let kind = match numbers(block_type, name) {
            _ if is_switch(block_type, name) => Kind::Switch,
            Some(list) => Kind::Choice(
                (list.iter())
                    .map(|(n, name)| Choice::new(Value::Number(n.to_string()), name))
                    .collect(),
            ),
            None => Kind::Number,
        };
        let timed = meta
            .and_then(|m| m.unit)
            .is_some_and(|u| matches!(u, "s" | "min" | "ms" | "h"));
        let group = match spec.dir {
            PortDir::Param => Group::Setting,
            // An input with a value of its own is a setting as well.
            _ if kind != Kind::Number || timed || default.is_some_and(con::def_written) => {
                Group::Setting
            }
            _ => Group::Input,
        };
        // An input that is only switched has no value to set.
        let takes = default.is_some()
            || meta.is_some_and(|m| m.unit.or(m.min).or(m.max).is_some())
            || p.def.as_deref().is_some_and(con::def_written);
        if group == Group::Input && (wired || !takes) {
            continue;
        }
        out.push(Field {
            name: name.to_string(),
            content: content(&kind, p.def.as_deref().unwrap_or("0")),
            default: default.and_then(|d| content(&kind, d)),
            unit: meta.and_then(|m| m.unit),
            min: meta.and_then(|m| m.min).and_then(number),
            max: meta.and_then(|m| m.max).and_then(number),
            help: crate::port_doc::describe(block_type, spec.key),
            row: None,
            wired,
            anywhere: true,
            kind,
            group,
        });
    }
    out
}

/// The settings that are attributes of the object: its own, those of an input
/// or output of a device, the app's and the statistics.
fn attributes(el: &Element, block_type: &str, out: &mut Vec<Field>) {
    // The source says its mode and its days in words of their own.
    if block_type == "CalendarEntry" {
        return;
    }
    let mut names = con::attr_params(block_type);
    if !crate::settings::SYSTEM_TYPES.contains(&block_type) {
        for n in crate::settings::names(block_type) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    let digital = block_type == "VirtualIn" && el.attr("Analog") != Some("true");
    for name in names {
        if con::file_params(block_type).contains(&name)
            // A digital input is 0 or 1, whatever they say.
            || (digital && matches!(name, "MinVal" | "MaxVal"))
            // `At:` is only for a fixed time of day.
            || (con::clock_params(block_type).contains(&name)
                && el.attr("Typ").is_some_and(|t| t != "0"))
        {
            continue;
        }
        let addable = crate::settings::setting(block_type, name);
        let mut field = Field {
            name: name.to_string(),
            kind: Kind::Number,
            group: Group::Setting,
            content: None,
            default: None,
            unit: None,
            min: None,
            max: None,
            help: None,
            row: con::row_setting(block_type, name).map(|(_, n)| n),
            wired: false,
            anywhere: false,
        };
        if crate::app_entry::applies(block_type, name) {
            // Loxone Config adds the entry of an object the source does not
            // declare.
            field.anywhere = crate::app_entry::present(el);
            app(el, name, &mut field);
        } else if crate::statistics::applies(block_type, name) {
            let choices = crate::statistics::choices(el);
            if choices.is_empty() {
                continue;
            }
            field.anywhere = true;
            statistics(el, choices, &mut field);
        } else {
            let attr = con::attr_name(block_type, name);
            let stored = read(el, attr);
            // The high end of the correction shows that a value is analog.
            let digital = addable.is_some()
                && block_type != groups::TYPE
                && !matches!(name, "Desc" | "Installation")
                && el.attr("SourceValHigh").is_none();
            if stored.is_none() && (addable == Some(false) || (addable.is_some() && digital)) {
                continue;
            }
            field.anywhere = addable.is_some();
            attribute(el, block_type, name, stored.as_deref(), &mut field);
        }
        out.push(field);
    }
}

fn read(el: &Element, attr: &str) -> Option<String> {
    if attr == "Unit" && crate::settings::SETTING_TYPES.contains(&el.attr("Type")?) {
        let display = el.child_elements().find(|e| e.name == "Display")?;
        return display.attr_decoded(attr).map(|v| v.into_owned());
    }
    crate::rows::read(el, attr).map(|v| v.into_owned())
}

fn app(el: &Element, name: &str, field: &mut Field) {
    let fields = crate::app_entry::fields(el);
    let now = (fields.iter())
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v.as_str());
    field.group = Group::App;
    field.kind = match name {
        crate::app_entry::ICON => Kind::Icon,
        n if crate::app_entry::is_switch(n) => Kind::Switch,
        _ => Kind::Stars,
    };
    field.content = match field.kind {
        Kind::Icon => match now {
            None => Some(Content::Text(crate::icons::NONE.to_string())),
            Some(v) => crate::icons::name(v).map(|n| Content::Text(n.to_string())),
        },
        _ => content(&field.kind, now.unwrap_or("0")),
    };
}

fn statistics(el: &Element, choices: Vec<Value>, field: &mut Field) {
    // "on" is a value every hour where there are other intervals.
    let analog = choices.len() > 1;
    let name = |v: &Value| match v {
        Value::Bool(false) => "off".to_string(),
        Value::Bool(true) if analog => "every hour".to_string(),
        Value::Bool(true) => "on".to_string(),
        Value::Str(word) => word.clone(),
        Value::Unit { number, .. } => format!("every {number} minutes"),
        v => v.to_string(),
    };
    let choices: Vec<Choice> = std::iter::once(Value::Bool(false))
        .chain(choices)
        .map(|v| {
            let name = name(&v);
            Choice::new(v, &name)
        })
        .collect();
    field.group = Group::Statistics;
    field.content = match crate::statistics::lifted(el) {
        Some(v) => choices.iter().find(|c| c.value == v),
        None if crate::statistics::shown(el).is_none() => choices.first(),
        None => None,
    }
    .map(|c| c.content.clone());
    field.default = Some(choices[0].content.clone());
    field.kind = Kind::Choice(choices);
}

/// A setting that is an attribute of the element or of one of its rows.
fn attribute(el: &Element, block_type: &str, name: &str, stored: Option<&str>, field: &mut Field) {
    if block_type == groups::TYPE && groups::takes(name).is_some() {
        let words = |raw| groups::decode(name, raw).map(Content::Text);
        field.kind = Kind::Text {
            empty: false,
            max: None,
        };
        field.default = words("0");
        field.content = words(stored.unwrap_or("0"));
        return;
    }
    let attr = con::attr_name(block_type, name);
    let meta = crate::port_meta::port_meta(block_type, name);
    field.unit = meta.and_then(|m| m.unit);
    field.min = meta.and_then(|m| m.min).and_then(number);
    field.max = meta.and_then(|m| m.max).and_then(number);
    field.kind = if name == "Color" && con::taxonomy_values(block_type, name).is_some() {
        let colors = crate::logic::taxonomy::COLORS.iter();
        let words = colors.map(|(w, _)| Choice::new(Value::Str((*w).to_string()), w));
        Kind::Choice(words.collect())
    } else if con::is_rating(name) {
        Kind::Stars
    } else if con::is_icon(block_type, name) {
        Kind::Icon
    } else if con::clock_params(block_type).contains(&name) {
        Kind::Clock
    } else if let Some(list) = con::choice_values(block_type, name) {
        let words = list
            .iter()
            .map(|(w, _)| Choice::new(Value::Str((*w).to_string()), w));
        Kind::Choice(words.collect())
    } else if let Some(list) = numbers(block_type, name) {
        let numbers = list
            .iter()
            .map(|(n, name)| Choice::new(Value::Number(n.to_string()), name));
        Kind::Choice(numbers.collect())
    } else if con::bool_params(block_type).contains(&name)
        || (con::takes_on_off(block_type, name) && matches!(stored, Some("true" | "false")))
    {
        Kind::Switch
    } else if con::text_params(block_type).contains(&name) || is_text(block_type, name) {
        Kind::Text {
            empty: name == "Desc" || con::empty_ok(block_type, name) || name.starts_with("Cmd"),
            max: (name == "Hint").then_some(con::HINT_MAX),
        }
    } else {
        Kind::Number
    };
    let read = |raw: &str| attr_source(el, block_type, name, raw).and_then(|v| held(&v, raw));
    let as_kind = |raw: &str| match &field.kind {
        Kind::Choice(_) | Kind::Icon | Kind::Clock => read(raw),
        k => content(k, raw),
    };
    field.default = match con::attr_save_default(block_type, attr) {
        Some(raw) => as_kind(raw),
        // The first color is the one of an object without the attribute.
        None if name == "Color" => match &field.kind {
            Kind::Choice(colors) => colors.first().map(|c| c.content.clone()),
            _ => None,
        },
        None => None,
    };
    // What a save leaves out: 0, unticked, no text.
    let missing = || {
        let raw = match &field.kind {
            Kind::Switch => "false",
            Kind::Text { .. } => "",
            _ => "0",
        };
        field.default.clone().or_else(|| as_kind(raw))
    };
    field.content = match stored {
        Some(raw) => as_kind(raw),
        None => missing(),
    };
}

/// Settings that hold text besides those of [`con::text_params`].
fn is_text(block_type: &str, name: &str) -> bool {
    let of_hardware = crate::settings::names(block_type).contains(&name)
        && matches!(
            name,
            "Desc" | "Unit" | "Installation" | "SwitchBoard" | "SwitchBoardRow" | "SwitchBoardPos"
        );
    of_hardware
        || crate::settings::is_identity(block_type, name)
        || matches!(
            (block_type, name),
            ("Formula", "Formula")
                | ("VirtualTextIn", "Def")
                | ("VirtualHttpInCmd" | "VirtualUdpInCmd", "Check")
                | (
                    "VirtualHttpIn" | "VirtualUdpIn" | "VirtualOut" | "ModbusServer",
                    "Address"
                )
                | ("VirtualOut", "CmdSep")
                | (
                    "VirtualOutCmd",
                    "CmdOn" | "CmdOnHTTP" | "CmdOnPost" | "CmdOff" | "CmdAnswer"
                )
        )
}

impl Field {
    /// The source value for a new content, or what the field takes.
    pub fn value(&self, block_type: &str, content: &Content) -> Result<Value, String> {
        let raw = |n: f64| {
            let n = (n * 1e6).round() / 1e6;
            (if n == 0.0 { 0.0 } else { n }).to_string()
        };
        Ok(match (&self.kind, content) {
            (Kind::Switch, Content::On(b)) => Value::Bool(*b),
            (Kind::Stars, Content::Number(n)) => {
                let v = Value::Number(raw(*n));
                crate::app_entry::encode("Rating", &v)?;
                v
            }
            (Kind::Icon, Content::Text(t)) => {
                let v = Value::Str(t.clone());
                crate::app_entry::encode(crate::app_entry::ICON, &v)?;
                v
            }
            (Kind::Clock, Content::Number(m)) => (0.0..1440.0)
                .contains(m)
                .then(|| clock_text((m * 60.0).round() as u32))
                .flatten()
                .map(Value::Clock)
                .ok_or("takes a time of day")?,
            (Kind::Choice(choices), _) => match choices.iter().find(|c| c.content == *content) {
                Some(c) => c.value.clone(),
                None => {
                    let names: Vec<_> = choices.iter().map(|c| c.name.as_str()).collect();
                    return Err(format!("is one of {}", names.join(", ")));
                }
            },
            (Kind::Number, Content::Number(n)) if n.is_finite() => {
                if self.min.is_some_and(|m| *n < m) || self.max.is_some_and(|m| *n > m) {
                    return Err(self.range());
                }
                let raw = raw(*n);
                duration_value(block_type, &self.name, &raw).unwrap_or(Value::Number(raw))
            }
            (Kind::Text { empty, max }, Content::Text(t)) => {
                if t.is_empty() && !empty {
                    return Err("cannot be empty".into());
                }
                if max.is_some_and(|m| t.chars().count() > m) {
                    return Err(format!("takes up to {} characters", max.unwrap_or(0)));
                }
                if let Some(c) = t.chars().find(|c| c.is_control()) {
                    return Err(format!("cannot contain {}", c.escape_default()));
                }
                Value::Str(if crate::settings::is_identity(block_type, &self.name) {
                    crate::settings::encode_identity(&self.name, t)?
                } else if block_type == groups::TYPE && groups::takes(&self.name).is_some() {
                    // in the order it has when it is read again
                    let bits = groups::encode(&self.name, &Value::Str(t.clone()))?;
                    groups::decode(&self.name, &bits).unwrap_or_default()
                } else {
                    t.clone()
                })
            }
            _ => {
                return Err(match &self.kind {
                    Kind::Switch => "is on or off".into(),
                    Kind::Text { .. } | Kind::Icon => "takes a text".into(),
                    _ => "takes a number".into(),
                });
            }
        })
    }

    /// The range in words.
    pub fn range(&self) -> String {
        let unit = self.unit.map_or(String::new(), |u| format!(" {u}"));
        match (self.min, self.max) {
            (Some(a), Some(b)) => format!("takes {a} to {b}{unit}"),
            (Some(a), None) => format!("takes {a}{unit} or more"),
            (None, Some(b)) => format!("takes {b}{unit} at most"),
            (None, None) => "takes a number".into(),
        }
    }
}
