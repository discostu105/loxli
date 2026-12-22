//! The icon an object has in the app: `IconV=` on its `<IoData>`. It holds
//! the number of an icon Loxone Config installs, written as a UUID, or the
//! UUID of a symbol of the project. In source an icon has the name of its
//! file (`Icon: "lightbulb-3"`). The facts are in docs/loxone-format.md
//! (*Icons*).

use crate::icon_names::ICONS;

/// The word for no icon of its own: the empty tile of the icon dialog.
pub(crate) const NONE: &str = "none";

/// What follows the number in the UUID of an installed icon.
const SUFFIX: &str = "-00ff-0000-0000000000000000";

/// The value of `IconV=` for an icon, empty for [`NONE`].
pub(crate) fn value(name: &str) -> Option<String> {
    if name == NONE {
        return Some(String::new());
    }
    let (number, _) = ICONS.iter().find(|(_, n)| *n == name)?;
    Some(format!("{number:08x}{SUFFIX}"))
}

/// The name of an installed icon, `None` for a symbol of the project and a
/// number the library does not have.
pub(crate) fn name(value: &str) -> Option<&'static str> {
    let value = value.to_ascii_lowercase();
    let number = u16::from_str_radix(value.strip_suffix(SUFFIX)?, 16).ok()?;
    ICONS.iter().find(|(n, _)| *n == number).map(|(_, n)| *n)
}

/// How the app's catalogue names an installed icon.
pub(crate) fn file(value: &str) -> Option<String> {
    Some(format!("IconsFilled/{}.svg", name(value)?))
}

/// The names that contain `text`, all without one.
pub fn search(text: &str) -> Vec<&'static str> {
    let text = text.to_ascii_lowercase();
    let names = ICONS.iter().map(|(_, n)| *n);
    names.filter(|n| n.contains(&text)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_and_its_number_match() {
        let pin = "0000015c-00ff-0000-0000000000000000";
        assert_eq!(value("location-pin").as_deref(), Some(pin));
        assert_eq!(name(pin), Some("location-pin"));
        assert_eq!(file(pin).as_deref(), Some("IconsFilled/location-pin.svg"));
        for (_, n) in ICONS {
            assert_eq!(name(&value(n).unwrap()), Some(*n));
        }
        // The two icons Loxone Config gives a new room and category.
        use crate::logic::taxonomy::{CATEGORY_ICON, ROOM_ICON};
        assert_eq!(name(ROOM_ICON), Some("location-pin"));
        assert_eq!(name(CATEGORY_ICON), Some("binders"));
    }

    #[test]
    fn another_value_has_no_name() {
        // A symbol of the project, a number that is no icon, one without a
        // picture, nothing.
        for v in [
            "00000000-0000-001a-2000000000000000",
            "00000999-00ff-0000-0000000000000000",
            "0000001d-00ff-0000-0000000000000000",
            "",
        ] {
            assert_eq!(name(v), None, "{v}");
        }
        assert_eq!(value("lightbulb-99"), None);
        assert_eq!(value(NONE).as_deref(), Some(""));
        assert!(!ICONS.iter().any(|(_, n)| *n == NONE));
    }

    #[test]
    fn search_finds_part_of_a_name() {
        assert!(search("Bulb").contains(&"lightbulb-3"));
        assert_eq!(search("").len(), ICONS.len());
        assert!(search("no such icon").is_empty());
    }
}
