//! Following wires from a block to what people know: a control of the app, or
//! an input or output of a device.

use crate::logic::Logic;
use std::collections::{BTreeSet, HashMap, VecDeque};

pub type Wires = BTreeSet<[String; 4]>;
/// The controls of the app: UUID and name
pub type Names = HashMap<String, String>;

/// Blocks that only make a button of a switch.
#[cfg(feature = "web")]
pub const PASSES: &str = "Switch2Button";
const FAR: usize = 6;

/// All connections but those for the display of a panel.
pub fn wires(logic: &Logic) -> Wires {
    let mut all = logic.connections();
    all.retain(|[_, out, to, input]| {
        let panel = logic.blocks.get(to).is_some_and(|b| b.typ == "ApiActor");
        !panel && out != "OutputAPI" && input != "OutputAPI"
    });
    all
}

/// Where wires from a block lead: through logic, up to what is in the app or
/// in a device, or where they end.
pub fn reach(logic: &Logic, wires: &Wires, names: &Names, uuid: &str, up: bool) -> Vec<String> {
    let (here, there) = if up { (2, 0) } else { (0, 2) };
    let mut out = Vec::new();
    let mut seen = BTreeSet::from([uuid]);
    let mut todo = VecDeque::from([(uuid, 0)]);
    while let Some((at, far)) = todo.pop_front() {
        for next in wires.iter().filter(|w| w[here] == at).map(|w| &w[there]) {
            if !seen.insert(next) {
                continue;
            }
            let Some(b) = logic.blocks.get(next) else {
                continue;
            };
            let ends = names.contains_key(next)
                || b.device.is_some()
                || far + 1 >= FAR
                || !wires.iter().any(|w| w[here] == *next);
            if ends {
                out.push(next.clone());
            } else {
                todo.push_back((next, far + 1));
            }
        }
    }
    out
}
