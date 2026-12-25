//! The fields of a form: every setting of every object in the example
//! configs, and the values the source takes for them.

use std::collections::BTreeSet;

use loxone_config::LoxoneDoc;
use loxone_config::form::{Content, Field, Group, Kind, field, fields};
use loxone_config::logic::Value;

const FILES: [&str; 3] = ["haus", "pool", "rohbau"];

fn config(name: &str) -> LoxoneDoc {
    let path = format!(
        "{}/examples/configs/{name}.Loxone",
        env!("CARGO_MANIFEST_DIR")
    );
    LoxoneDoc::parse(&std::fs::read(path).unwrap()).unwrap()
}

/// An element of a program file, by its attributes and children.
fn with(attrs: &str, inner: &str) -> LoxoneDoc {
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ControlList Version=\"275\">\
         <C Type=\"Document\" V=\"175\" U=\"d\"><C {attrs} U=\"x\">{inner}</C></C></ControlList>\n"
    );
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
}

fn named(doc: &LoxoneDoc, name: &str) -> Field {
    let o = doc.objects().into_iter().find(|o| o.uuid == "x").unwrap();
    field(doc.element_at(&o.path).unwrap(), name).unwrap_or_else(|| panic!("no {name}"))
}

fn kind(k: &Kind) -> &'static str {
    match k {
        Kind::Number => "number",
        Kind::Switch => "switch",
        Kind::Choice(_) => "choice",
        Kind::Text { .. } => "text",
        Kind::Clock => "clock",
        Kind::Stars => "stars",
        Kind::Icon => "icon",
    }
}

#[test]
fn every_field_can_be_written_as_it_is() {
    let mut kinds = BTreeSet::new();
    for file in FILES {
        let doc = config(file);
        for o in doc.objects() {
            let all = fields(doc.element_at(&o.path).unwrap());
            let names: BTreeSet<_> = all.iter().map(|f| &f.name).collect();
            assert_eq!(names.len(), all.len(), "{} has a name twice", o.block_type);
            for f in all {
                kinds.insert(kind(&f.kind));
                let Some(content) = f.content.clone().filter(|_| !f.wired) else {
                    continue;
                };
                // What is not set reads as empty or 0, which the setting may not take.
                let unset = matches!(&content, Content::Text(t) if t.is_empty())
                    || content == Content::Number(0.0);
                if let Err(e) = f.value(&o.block_type, &content)
                    && !unset
                {
                    panic!("{}.{} {content:?}: {e}", o.block_type, f.name);
                }
            }
        }
    }
    assert!(kinds.len() >= 6, "{kinds:?}");
}

#[test]
fn a_parameter_has_its_documentation() {
    let doc = with(
        "Type=\"Monoflop\" V=\"175\" Title=\"M\"",
        "<Co K=\"Time\" Def=\"300\" U=\"x1\"/><Co K=\"InputTrigger\" U=\"x2\"/>",
    );
    let f = named(&doc, "Time");
    assert_eq!((f.kind.clone(), f.group), (Kind::Number, Group::Setting));
    assert_eq!(f.content, Some(Content::Number(300.0)));
    assert_eq!((f.unit, f.min), (Some("s"), Some(0.0)));
    assert!(f.help.is_some() && f.default.is_some() && f.anywhere);
    let v = |n: f64| {
        f.value("Monoflop", &Content::Number(n))
            .map(|v| v.to_string())
    };
    assert_eq!(v(300.0), Ok("5min".into()));
    assert_eq!(v(0.3), Ok("300ms".into()));
    assert_eq!(v(0.0), Ok("0".into()));
    assert_eq!(v(-1.0), Err("takes 0 s or more".into()));
    assert!(f.value("Monoflop", &Content::On(true)).is_err());
}

#[test]
fn what_a_wire_decides_is_marked() {
    let doc = with(
        "Type=\"Monoflop\" V=\"175\" Title=\"M\"",
        "<Co K=\"Time\" Def=\"3\" U=\"x1\"><In Input=\"q\"/></Co>",
    );
    assert!(named(&doc, "Time").wired);
}

#[test]
fn a_missing_attribute_reads_as_loxone_config_leaves_it_out() {
    let doc = with(
        "Type=\"VirtualHttpInCmd\" V=\"175\" Title=\"T\" Analog=\"true\"",
        "",
    );
    assert_eq!(named(&doc, "Signed").content, Some(Content::On(false)));
    assert_eq!(named(&doc, "MinVal").content, Some(Content::Number(0.0)));
    let doc = with("Type=\"Memory\" V=\"175\" Title=\"T\"", "");
    let hint = named(&doc, "Hint");
    assert_eq!(hint.content, Some(Content::Text(String::new())));
    let long = Content::Text("x".repeat(501));
    assert_eq!(
        hint.value("Memory", &long),
        Err("takes up to 500 characters".into())
    );
}

#[test]
fn statistics_offer_what_the_object_records() {
    let of = |analog: &str| {
        let doc = with(
            &format!(
                "Type=\"VirtualIn\" V=\"175\" Title=\"T\" Analog=\"{analog}\" StatsType=\"10\""
            ),
            "",
        );
        named(&doc, "Statistics")
    };
    let f = of("true");
    assert_eq!(f.content, Some(Content::Text("30min".into())));
    let v = |t: &str| f.value("VirtualIn", &Content::Text(t.into()));
    assert_eq!(v("on"), Ok(Value::Bool(true)));
    assert_eq!(v("off"), Ok(Value::Bool(false)));
    assert_eq!(v("5min").map(|v| v.to_string()), Ok("5min".into()));
    assert_eq!(v("every change"), Ok(Value::Str("every change".into())));
    assert!(v("2min").is_err());
    let Kind::Choice(digital) = of("false").kind else {
        panic!("a choice")
    };
    assert_eq!(digital.len(), 2);
}

#[test]
fn a_digital_input_has_no_correction() {
    let doc = with(
        "Type=\"TreeSensor\" V=\"175\" Title=\"T\" MinTime=\"10\"",
        "",
    );
    let o = &doc.objects().into_iter().find(|o| o.uuid == "x").unwrap();
    let names: Vec<_> = (fields(doc.element_at(&o.path).unwrap()).into_iter())
        .map(|f| f.name)
        .collect();
    assert!(names.contains(&"MinTime".into()) && names.contains(&"Desc".into()));
    assert!(!names.contains(&"DestValLow".into()) && !names.contains(&"MinVal".into()));
}

#[test]
fn a_time_of_day_is_in_minutes() {
    let doc = with("Type=\"PulseAt\" V=\"175\" Title=\"T\" Sec=\"70200\"", "");
    let f = named(&doc, "At");
    assert_eq!(f.content, Some(Content::Number(1170.0)));
    let v = f.value("PulseAt", &Content::Number(390.0)).unwrap();
    assert_eq!(v, Value::Clock("06:30".into()));
    assert!(f.value("PulseAt", &Content::Number(1440.0)).is_err());
}
