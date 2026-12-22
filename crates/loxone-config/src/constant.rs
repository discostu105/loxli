//! A `Constant` of the *Constants* folder: an object that always gives the
//! same value.
//!
//! Loxone Config keeps the value in three attributes: `Analog="true"` with
//! the number in `AnalogConstant=`, or, for a digital one, `Constant="true"`
//! when it is on. What is 0 or off has no attribute, and the attribute of
//! the other kind may stay behind when the kind is changed (oracle session
//! 130). In source that is one setting, `Value: 21.5` or `Value: on`. Inside
//! the compiler it is named by a slot, like the cells of [`crate::rows`]: no
//! XML attribute has that name, so it travels through the same tables.

use crate::xml::Element;
use std::borrow::Cow;

pub(crate) const BLOCK_TYPE: &str = "Constant";
/// The setting in source.
pub(crate) const SETTING: &str = "Value";
/// The setting's name in the compiler's tables.
pub(crate) const SLOT: &str = "Constant[].value";

/// Whether `param` is the value of a constant.
pub(crate) fn is_value(block_type: &str, param: &str) -> bool {
    block_type == BLOCK_TYPE && param == SETTING
}

/// A number as a save writes it. Loxone Config rounds to three decimals, so
/// `0.0004` would become 0: that is refused.
pub(crate) fn encode(value: &str) -> Result<String, String> {
    let n: f64 = value
        .parse()
        .map_err(|_| "takes a number, `on` or `off`".to_string())?;
    if value.split_once('.').is_some_and(|(_, d)| d.len() > 3) {
        return Err("takes a number with up to 3 decimals: Loxone Config rounds it".into());
    }
    if n.abs() > 1e15 {
        return Err("is too large for a constant".into());
    }
    Ok(if n == 0.0 { 0.0 } else { n }.to_string())
}

/// The value: `true`/`false` for a digital constant, else the number.
pub(crate) fn read(el: &Element) -> Option<Cow<'_, str>> {
    if el.attr("Type") != Some(BLOCK_TYPE) {
        return None;
    }
    if el.attr("Analog") == Some("true") {
        return Some(
            el.attr_decoded("AnalogConstant")
                .unwrap_or(Cow::Borrowed("0")),
        );
    }
    let on = el.attr("Constant") == Some("true");
    Some(Cow::Borrowed(if on { "true" } else { "false" }))
}

/// Writes the value as Loxone Config does. An element that has it already
/// stays as it is, with whatever the other kind left behind.
pub(crate) fn write(el: &mut Element, value: &str) {
    if read(el).as_deref() == Some(value) && el.attr("Analog").is_some() == is_number(value) {
        return;
    }
    for a in ["Analog", "Constant", "AnalogConstant"] {
        el.remove_attr(a);
    }
    match value {
        "true" => el.set_attr("Constant", "true"),
        "false" => {}
        n => {
            el.set_attr("Analog", "true");
            if !crate::connectors::is_zero(n) {
                el.set_attr("AnalogConstant", n);
            }
        }
    }
}

fn is_number(value: &str) -> bool {
    !matches!(value, "true" | "false")
}
