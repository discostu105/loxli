//! Reading the Miniserver's XML answers with quick-xml: the element name and
//! its attributes, in one place for every parser.

use quick_xml::XmlVersion;
use quick_xml::events::BytesStart;

/// The element's tag name.
pub fn tag(e: &BytesStart) -> String {
    e.name().as_ref().to_string()
}

/// The attribute `name` with its entities resolved (`&amp;` → `&`), or as
/// written when one cannot be (a bare `&`). For answers that may not escape
/// what they write, and are shown in a terminal: line breaks and tabs become
/// spaces, other control characters (a resolved `&#27;` starts an escape
/// sequence) and bidi overrides are dropped.
pub fn attr_or_raw(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .map(|a| {
            let value = a
                .normalized_value(XmlVersion::default())
                .map(|v| v.to_string())
                .unwrap_or_else(|_| a.value.to_string());
            value
                .chars()
                .filter_map(|c| match c {
                    '\n' | '\r' | '\t' => Some(' '),
                    '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => None,
                    c if c.is_control() => None,
                    c => Some(c),
                })
                .collect()
        })
}

/// The attribute `name` as XML defines its value: entities resolved (`&amp;`
/// → `&`), line breaks and tabs as spaces. `None` when it is missing or an
/// entity is unknown.
pub fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .and_then(|a| {
            a.normalized_value(XmlVersion::default())
                .ok()
                .map(|v| v.to_string())
        })
}

/// Every attribute as (name, value), entities resolved where they can be.
pub fn attrs(e: &BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| {
            let value = a
                .normalized_value(XmlVersion::default())
                .map(|v| v.to_string())
                .unwrap_or_else(|_| a.value.to_string());
            (a.key.as_ref().to_string(), value)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use quick_xml::Reader;
    use quick_xml::events::Event;

    fn first(xml: &str, read: impl Fn(&BytesStart)) {
        let mut reader = Reader::from_str(xml);
        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) => return read(&e),
                Ok(Event::Eof) | Err(_) => panic!("no element in {xml}"),
                _ => {}
            }
        }
    }

    /// An answer that does not escape `&` keeps it.
    #[test]
    fn a_bare_ampersand_stays() {
        first(r#"<Device Type="Door & Window Contact Air"/>"#, |e| {
            assert_eq!(
                attr_or_raw(e, "Type").as_deref(),
                Some("Door & Window Contact Air")
            );
        });
    }

    /// A resolved `&#27;` would start an escape sequence in the terminal.
    #[test]
    fn control_characters_are_dropped() {
        first(
            r#"<Device Name="a&#27;[31mb&#155;c&#x202E;d" Place="x&#10;y"/>"#,
            |e| {
                assert_eq!(attr_or_raw(e, "Name").as_deref(), Some("a[31mbcd"));
                assert_eq!(attr_or_raw(e, "Place").as_deref(), Some("x y"));
            },
        );
    }

    #[test]
    fn reads_the_tag_and_attributes_with_umlauts_and_entities() {
        let xml =
            r#"<?xml version="1.0"?><TreeDevice Name="Küche &amp; Bad" Place=" EG " Empty=""/>"#;
        first(xml, |e| {
            assert_eq!(tag(e), "TreeDevice");
            assert_eq!(attr_or_raw(e, "Name").as_deref(), Some("Küche & Bad"));
            assert_eq!(attr(e, "Name").as_deref(), Some("Küche & Bad"));
            assert_eq!(attr_or_raw(e, "Place").as_deref(), Some(" EG "));
            assert_eq!(attr_or_raw(e, "Empty").as_deref(), Some(""));
            assert_eq!(attr_or_raw(e, "Missing"), None);
            assert_eq!(attr_or_raw(e, "name"), None, "names are case-sensitive");
            assert_eq!(
                attrs(e),
                [
                    ("Name".to_string(), "Küche & Bad".to_string()),
                    ("Place".to_string(), " EG ".to_string()),
                    ("Empty".to_string(), String::new()),
                ]
            );
        });
    }

    #[test]
    fn an_unknown_entity_keeps_the_raw_value_in_attrs() {
        first(r#"<output name="a &unknown; b"/>"#, |e| {
            assert_eq!(attr(e, "name"), None);
            assert_eq!(attr_or_raw(e, "name").as_deref(), Some("a &unknown; b"));
            assert_eq!(
                attrs(e),
                [("name".to_string(), "a &unknown; b".to_string())]
            );
        });
    }
}
