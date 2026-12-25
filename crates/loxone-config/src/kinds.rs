//! What the source can create, and what a new object needs.

use crate::connectors::{BUILTIN_TYPES, adopt_only, container_type};
use crate::periphery::{Home, PERIPHERY, periphery};

/// Where a new object goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// On a page: that of its file (`page "…"`)
    Page,
    /// Into the program's one folder of this type
    Folder(&'static str),
    /// Into an object of one of these types, named with `device:`
    In(&'static [&'static str]),
}

/// A type the source can create.
#[derive(Debug, Clone, Copy)]
pub struct Kind {
    pub block_type: &'static str,
    pub place: Place,
    /// The settings a new one cannot do without
    pub required: &'static [&'static str],
}

/// Every type the source can create, other than hardware and rules.
pub fn kinds() -> Vec<Kind> {
    let blocks = (BUILTIN_TYPES.iter())
        .filter(|t| !adopt_only(t) && periphery(t).is_none())
        .map(|t| Kind {
            block_type: t,
            place: container_type(t).map_or(Place::Page, Place::Folder),
            required: &[],
        });
    let tree = PERIPHERY.iter().map(|p| Kind {
        block_type: p.block_type,
        place: match p.home {
            Home::Folder(f) => Place::Folder(f),
            Home::Device(d) => Place::In(d),
        },
        required: p.required,
    });
    blocks.chain(tree).collect()
}

/// The kind of this type, if the source can create one.
pub fn kind(block_type: &str) -> Option<Kind> {
    kinds().into_iter().find(|k| k.block_type == block_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_is_there_once() {
        let mut all: Vec<&str> = kinds().iter().map(|k| k.block_type).collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
        assert_eq!(kind("Monoflop").unwrap().place, Place::Page);
        assert_eq!(
            kind("VirtualIn").unwrap().place,
            Place::Folder("VirtualInCaption")
        );
        let command = kind("VirtualHttpInCmd").unwrap();
        assert_eq!(command.place, Place::In(&["VirtualHttpIn"]));
        assert_eq!(command.required, ["Check"]);
        assert!(kind("Intercom").is_none());
        assert!(kind("TreeDevice").is_none());
    }
}
