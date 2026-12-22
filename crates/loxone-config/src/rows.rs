//! Settings Loxone Config keeps in rows below a block: the loads of a load
//! manager or an energy manager, the states of a status monitor.
//!
//! A row belongs to a terminal of the block, which its index names. In
//! source each cell is a setting of the block with the terminal's number at
//! the end (`Load3: "Sauna"`, `Power3: 9`). Inside the compiler such a
//! setting is named by its slot, `Load[3].nm`: the row's element, its
//! terminal and the attribute. No XML attribute has that form, so a slot
//! travels through the same tables as an element attribute.
//!
//! The rows are the ones Loxone Config 17.3 writes (oracle session 105).
//! Their order is the priority. A rebuild keeps the rows of the base, in
//! their order, and writes only the cells the source states.

use crate::xml::{Attr, Element, Node};
use std::borrow::Cow;

/// The rows of one block type.
pub(crate) struct Rows {
    /// The row's element name.
    pub child: &'static str,
    /// The attribute with the terminal's index, counted from 0.
    index: &'static str,
    /// Whether the first terminal's row has the index, `0`.
    first_indexed: bool,
    /// How many rows there are: always all of them.
    pub count: usize,
    /// Whether each row has a UUID of its own (`Id=`).
    pub ids: bool,
    /// What a new row has besides its id and index.
    mint: &'static [(&'static str, &'static str)],
    /// The order a save writes the attributes in.
    order: &'static [&'static str],
    /// The attribute that marks a cell as set by hand. Without it Loxone
    /// Config fills the cell from the connected object.
    by_hand: &'static [(&'static str, &'static str)],
    /// The cells: (setting, slot).
    cells: &'static [&'static [(&'static str, &'static str)]],
}

/// The settings of one column with their slots.
macro_rules! cells {
    ($param:literal, $child:literal, $attr:literal, $($n:literal)+) => {
        &[$((concat!($param, $n), concat!($child, "[", $n, "].", $attr))),+]
    };
}
macro_rules! cells11 {
    ($p:literal, $c:literal, $a:literal) => { cells!($p, $c, $a, 1 2 3 4 5 6 7 8 9 10 11) };
}
macro_rules! cells12 {
    ($p:literal, $c:literal, $a:literal) => { cells!($p, $c, $a, 1 2 3 4 5 6 7 8 9 10 11 12) };
}

const STATUS_MONITOR: Rows = Rows {
    child: "State",
    index: "OIdx",
    first_indexed: true,
    count: 11,
    ids: true,
    mint: &[("Cl", "141,255,112")],
    order: &["Id", "Na", "OIdx", "Val", "Cl"],
    by_hand: &[],
    cells: &[
        cells11!("State", "State", "Na"),
        cells11!("Value", "State", "Val"),
        cells11!("Color", "State", "Cl"),
    ],
};

const LOAD_SHED: Rows = Rows {
    child: "Load",
    index: "ioIdx",
    first_indexed: false,
    count: 12,
    ids: false,
    mint: &[("pwr", "0")],
    order: &["ioIdx", "nm", "pwr", "minP", "maxOff", "minOn", "an", "anc"],
    by_hand: &[("an", "anc")],
    cells: &[
        cells12!("Load", "Load", "nm"),
        cells12!("Power", "Load", "pwr"),
        cells12!("Analog", "Load", "an"),
        cells12!("MinPower", "Load", "minP"),
        cells12!("MaxOff", "Load", "maxOff"),
        cells12!("MinOn", "Load", "minOn"),
    ],
};

const ENERGY_MANAGER2: Rows = Rows {
    child: "Load",
    index: "OIdx",
    first_indexed: true,
    count: 12,
    ids: true,
    mint: &[("RT", "60")],
    order: &[
        "Id", "U", "Na", "Ncu", "An", "Anc", "OIdx", "MDay", "MinRt", "SwPwr", "MaxPwr", "RT",
        "tpR", "ico",
    ],
    by_hand: &[("Na", "Ncu"), ("An", "Anc")],
    cells: &[
        cells12!("Load", "Load", "Na"),
        cells12!("Analog", "Load", "An"),
        cells12!("Power", "Load", "MaxPwr"),
        cells12!("SwitchOnPower", "Load", "SwPwr"),
        cells12!("PrepTime", "Load", "RT"),
        cells12!("MinRun", "Load", "MinRt"),
        cells12!("DailyRun", "Load", "MDay"),
        cells12!("Until", "Load", "tpR"),
    ],
};

/// The rows of a block type, if it has any.
pub(crate) fn of(block_type: &str) -> Option<&'static Rows> {
    match block_type {
        "StatusMonitor" => Some(&STATUS_MONITOR),
        "LoadShed" => Some(&LOAD_SHED),
        "EnergyManager2" => Some(&ENERGY_MANAGER2),
        _ => None,
    }
}

/// The row settings of a block type, column by column.
pub(crate) fn params(block_type: &str) -> impl Iterator<Item = &'static str> {
    pairs(block_type).map(|(param, _)| param)
}

fn pairs(block_type: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    of(block_type)
        .into_iter()
        .flat_map(|r| r.cells.iter().flat_map(|c| c.iter().copied()))
}

/// The slot a row setting is stored in.
pub(crate) fn slot(block_type: &str, param: &str) -> Option<&'static str> {
    pairs(block_type)
        .find(|(p, _)| *p == param)
        .map(|(_, slot)| slot)
}

/// Whether a name is a slot and not an element attribute.
pub(crate) fn is_slot(name: &str) -> bool {
    name.contains('[')
}

/// Row element, terminal (from 1) and attribute of a slot.
fn parse(slot: &str) -> Option<(&str, usize, &str)> {
    let (child, rest) = slot.split_once('[')?;
    let (n, attr) = rest.split_once("].")?;
    Some((child, n.parse().ok()?, attr))
}

/// The attribute a slot is in: `nm` for `Load[3].nm`.
pub(crate) fn cell_attr(slot: &str) -> Option<&str> {
    parse(slot).map(|(_, _, attr)| attr)
}

/// What a cell holds in a new row, so there is nothing to state.
pub(crate) fn save_default(block_type: &str, slot: &str) -> Option<&'static str> {
    let (rows, attr) = (of(block_type)?, cell_attr(slot)?);
    match attr {
        "Na" => Some(""),
        _ => rows.mint.iter().find(|(k, _)| *k == attr).map(|(_, v)| *v),
    }
}

/// Whether a save leaves out a cell with this value: a number that is 0,
/// except the power of a load manager's load and the value of a state.
pub(crate) fn omitted(block_type: &str, slot: &str, value: &str) -> bool {
    of(block_type).is_some()
        && matches!(
            cell_attr(slot),
            Some(
                "minP" | "maxOff" | "minOn" | "MDay" | "MinRt" | "SwPwr" | "MaxPwr" | "RT" | "tpR"
            )
        )
        && crate::connectors::is_zero(value)
}

/// The value of an element attribute or of a slot of `el`. A cell Loxone
/// Config filled from the connected object has none: it is not a setting.
pub(crate) fn read<'a>(el: &'a Element, name: &str) -> Option<Cow<'a, str>> {
    if name == crate::constant::SLOT {
        return crate::constant::read(el);
    }
    let Some((child, n, attr)) = parse(name) else {
        return el.attr_decoded(name);
    };
    let rows = of(el.attr("Type")?).filter(|r| r.child == child)?;
    let row = el.child_elements().find(|c| rows.is_row(c, n))?;
    if let Some((_, flag)) = rows.by_hand.iter().find(|(a, _)| *a == attr) {
        if row.attr(flag) != Some("true") {
            return None;
        }
        // An unticked box has no attribute.
        if attr.eq_ignore_ascii_case("an") && row.attr(attr).is_none() {
            return Some(Cow::Borrowed("false"));
        }
    }
    row.attr_decoded(attr)
}

/// Writes the claimed value of a slot into its row, or removes the
/// attribute where a save leaves it out (`value` is `None`). `false` when the
/// block does not have the row.
pub(crate) fn write(el: &mut Element, slot: &str, value: Option<&str>) -> bool {
    let Some((_, n, attr)) = parse(slot) else {
        return false;
    };
    let Some(rows) = el.attr("Type").and_then(of) else {
        return false;
    };
    let row = el.children.iter_mut().find_map(|c| match c {
        Node::Element(e) if rows.is_row(e, n) => Some(e),
        _ => None,
    });
    let Some(row) = row else { return false };
    match value {
        Some(v) => rows.set(row, attr, v),
        None => {
            row.remove_attr(attr);
        }
    }
    if let Some((_, flag)) = rows.by_hand.iter().find(|(a, _)| *a == attr) {
        rows.set(row, flag, "true");
    }
    true
}

impl Rows {
    fn is_row(&self, el: &Element, n: usize) -> bool {
        el.name == self.child
            && match el.attr(self.index) {
                Some(i) => i.parse() == Ok(n - 1),
                None => n == 1 && !self.first_indexed,
            }
    }

    /// Sets an attribute at the place a save writes it.
    fn set(&self, row: &mut Element, name: &str, value: &str) {
        let rank = |a: &str| self.order.iter().position(|o| *o == a);
        if row.attr(name).is_none() {
            let at = row
                .attrs
                .iter()
                .position(|a| rank(&a.name) > rank(name))
                .unwrap_or(row.attrs.len());
            row.attrs.insert(
                at,
                Attr {
                    name: name.to_string(),
                    value: String::new(),
                },
            );
        }
        row.set_attr(name, value);
    }

    /// The rows a new block gets, one per terminal, with the given ids.
    pub fn mint(&self, ids: &[String]) -> Vec<Element> {
        (0..self.count)
            .map(|i| {
                let mut row = Element::new(self.child);
                if self.ids {
                    if let Some(id) = ids.get(i) {
                        row.set_attr("Id", id);
                    }
                    row.set_attr("Na", "");
                }
                if i > 0 || self.first_indexed {
                    row.set_attr(self.index, &i.to_string());
                }
                for (k, v) in self.mint {
                    row.set_attr(k, v);
                }
                row
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPES: [&str; 3] = ["StatusMonitor", "LoadShed", "EnergyManager2"];

    #[test]
    fn every_setting_has_its_own_slot() {
        for t in TYPES {
            let rows = of(t).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            for (param, name) in pairs(t) {
                let (child, n, attr) = parse(name).unwrap();
                assert_eq!(child, rows.child, "{t}.{param}");
                assert!((1..=rows.count).contains(&n), "{t}.{param}");
                assert!(param.ends_with(&n.to_string()), "{t}.{param} is {name}");
                assert!(rows.order.contains(&attr), "{t}.{param} is {name}");
                assert!(seen.insert(param) && seen.insert(name), "{t}.{param}");
                assert_eq!(slot(t, param), Some(name));
            }
            assert_eq!(params(t).count(), rows.cells.len() * rows.count, "{t}");
        }
    }

    #[test]
    fn a_new_row_is_written_in_the_order_of_a_save() {
        for t in TYPES {
            let rows = of(t).unwrap();
            let mut row = rows.mint(&vec!["id".to_string(); rows.count]).remove(1);
            for a in rows.order.iter().rev() {
                rows.set(&mut row, a, "1");
            }
            let names: Vec<&str> = row.attrs.iter().map(|a| a.name.as_str()).collect();
            assert_eq!(names, rows.order, "{t}");
        }
    }

    #[test]
    fn a_cell_is_found_by_its_terminal_not_by_its_place() {
        let mut el = Element::new("C");
        el.set_attr("Type", "LoadShed");
        // The second load was moved up in the dialog.
        for (i, name) in [(Some("1"), "Car"), (None, "Stove"), (Some("2"), "Sauna")] {
            let mut row = Element::new("Load");
            if let Some(i) = i {
                row.set_attr("ioIdx", i);
            }
            row.set_attr("nm", name);
            el.push_child(row);
        }
        assert_eq!(read(&el, "Load[1].nm").as_deref(), Some("Stove"));
        assert_eq!(read(&el, "Load[2].nm").as_deref(), Some("Car"));
        write(&mut el, "Load[1].nm", Some("Oven"));
        write(&mut el, "Load[3].an", Some("true"));
        write(&mut el, "Load[2].nm", None);
        assert_eq!(read(&el, "Load[1].nm").as_deref(), Some("Oven"));
        assert_eq!(read(&el, "Load[2].nm"), None);
        assert_eq!(read(&el, "Load[3].anc").as_deref(), Some("true"));
        // Loxone Config's own guess is not a setting, an unticked box is.
        assert_eq!(read(&el, "Load[1].an"), None);
        write(&mut el, "Load[1].an", None);
        assert_eq!(read(&el, "Load[1].an").as_deref(), Some("false"));
        assert_eq!(read(&el, "Load[9].nm"), None);
        assert_eq!(read(&el, "Type").as_deref(), Some("LoadShed"));
    }
}
