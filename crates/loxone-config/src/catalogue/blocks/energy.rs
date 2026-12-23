//! The trees of the energy flow monitor (`EFM`) and the wallbox manager
//! (`WBEM`): `<root>` with a `<nd>` per meter, wallbox or group. A node on
//! the top level has states of its own.

use super::super::stat_format;
use super::Cx;
use super::{float, json_str, view};
use crate::xml::Element;

/// The nodes right below a `<root>` or a `<nd>`.
fn nodes(of: &Element) -> impl Iterator<Item = &Element> {
    of.child_elements().filter(|c| c.name == "nd")
}

/// A node of the energy flow monitor by its kind (`t=`). The dialog of
/// Loxone Config 17.3 writes 1 to 6, 7 and 8 are read as a load.
fn node_type(node: &Element) -> Option<&'static str> {
    Some(match node.attr("t").unwrap_or("0") {
        "0" => "Group",
        "1" | "5" | "7" | "8" => "Load",
        "2" => "Grid",
        "3" => "Storage",
        "4" => "Production",
        "6" => "Wallbox",
        _ => return None,
    })
}

/// A member with a string value, nothing without one.
fn member(key: &str, value: Option<&str>) -> String {
    match value.filter(|v| !v.is_empty()) {
        Some(v) => format!(r#","{key}":{}"#, json_str(v)),
        None => String::new(),
    }
}

impl Cx<'_, '_> {
    /// The block's `<root>`.
    fn root(&self) -> Option<&Element> {
        match self.rows("root")[..] {
            [root] => Some(root),
            _ => None,
        }
    }

    /// How many nodes have states of their own.
    pub(super) fn top_nodes(&self) -> usize {
        self.root().map_or(0, |r| nodes(r).count())
    }

    /// `details` of the energy flow monitor.
    ///
    /// `None` for one with a meter of its own for the rest (`<C
    /// Type="MeterAbsBi">` inside the block). Its entry has a node for that
    /// meter with a UUID the program does not hold: every save makes a new
    /// one.
    pub(super) fn energy_flow(&self) -> Option<String> {
        let root = self.root()?;
        if self.el.child_elements().any(|c| c.name == "C") {
            return None;
        }
        let nodes = nodes(root)
            .zip(&self.special)
            .map(|(n, state)| self.flow_node(n, Some(state)))
            .collect::<Option<Vec<_>>>()?;
        Some(format!(
            r#","actualFormat":{},"totalFormat":{},"storageFormat":{}{},"nodes":[{}]"#,
            json_str(&self.unit("Un1")?),
            json_str(&self.unit("Un2")?),
            json_str(&self.unit("UnSt")?),
            rest(root)?,
            nodes.join(",")
        ))
    }

    fn flow_node(&self, node: &Element, state: Option<&str>) -> Option<String> {
        let below = nodes(node)
            .map(|n| self.flow_node(n, None))
            .collect::<Option<Vec<_>>>()?;
        Some(format!(
            r#"{{"uuid":{},{}{},"nodeType":"{}"{}{}{}}}"#,
            json_str(node.attr("u")?),
            self.label(node)?,
            member("ctrlUuid", node.attr("ctrlUuid")),
            node_type(node)?,
            member("actualEfmState", state),
            rest(node)?,
            children(&below)
        ))
    }

    /// The groups the energy flow monitor records into (`<statGrp id m
    /// acc>`).
    pub(super) fn flow_groups(&self) -> Option<String> {
        let format = |attr: &str| stat_format(&self.plain_unit(attr)?);
        let groups = self
            .rows("statGrp")
            .into_iter()
            .map(|g| {
                let id = g.attr("id")?;
                let mode: u32 = g.attr("m")?.parse().ok()?;
                let accumulated = match g.attr("acc") {
                    None => "",
                    Some("true") => r#","accumulated":true"#,
                    Some(_) => return None,
                };
                let (title, format, outputs): (_, _, &[&str]) = match id {
                    "1" => ("Zählerstand", format("Un2")?, &["totalSelfConsumption"]),
                    "2" => (
                        "Ertrag gesamt",
                        format!("0.00{}", self.objs.currency?),
                        &["OYt"],
                    ),
                    "3" => (
                        "Leistung oder Durchfluss",
                        format("Un1")?,
                        &["selfConsumption", "storageChargeFromProduction"],
                    ),
                    "4" => (
                        "Zählerstand",
                        format("Un2")?,
                        &["totalStorageChargeFromProduction"],
                    ),
                    _ => return None,
                };
                let title = self.text(title)?;
                let points: Vec<String> = outputs
                    .iter()
                    .map(|output| {
                        format!(
                            r#"{{"title":"{title}","format":{},"output":"{output}"}}"#,
                            json_str(&format)
                        )
                    })
                    .collect();
                Some(format!(
                    r#"{{"id":{},"mode":{mode}{accumulated},"dataPoints":[{}]}}"#,
                    json_str(id),
                    points.join(",")
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(groups.join(","))
    }

    /// `details` of the wallbox manager.
    pub(super) fn wallbox_manager(&self) -> Option<String> {
        let nodes = match self.root() {
            Some(root) => nodes(root)
                .zip(self.special.get(1..)?.chunks(2))
                .map(|(n, states)| self.manager_node(n, states))
                .collect::<Option<Vec<_>>>()?,
            None if self.rows("root").is_empty() => Vec::new(),
            None => return None,
        };
        Some(format!(
            r#","actualFormat":"%.3fkW","nodes":[{}]"#,
            nodes.join(",")
        ))
    }

    /// A group with its fuse, or a wallbox (`t="1"`). `states` are those of
    /// a node on the top level: its power and what limits it.
    fn manager_node(&self, node: &Element, states: &[&str]) -> Option<String> {
        let (uuid, label) = (json_str(node.attr("u")?), self.label(node)?);
        let states = match states {
            [] => String::new(),
            [actual, limited] => {
                member("actualState", Some(actual)) + &member("limitedByState", Some(limited))
            }
            _ => return None,
        };
        let below = nodes(node)
            .map(|n| self.manager_node(n, &[]))
            .collect::<Option<Vec<_>>>()?;
        Some(match node.attr("t").unwrap_or("0") {
            "0" => format!(
                r#"{{"uuid":{uuid},"nodeType":"Group",{label},"fuse":{}{states}{}}}"#,
                float(node.attr("fuse").unwrap_or("0"))?,
                children(&below)
            ),
            "1" if below.is_empty() => format!(
                r#"{{"uuid":{uuid},"nodeType":"Wallbox",{label}{}{states}}}"#,
                member("ctrlUuid", node.attr("ctrlUuid"))
            ),
            _ => return None,
        })
    }

    /// `title` and `icon` of a node: those of the control it stands for
    /// (`ctrlUuid=`). An icon of the node's own (`ico=`) comes first, its
    /// title (`tit=`) only counts without a control.
    fn label(&self, node: &Element) -> Option<String> {
        let control = node
            .attr("ctrlUuid")
            .and_then(|u| self.objs.by_uuid.get(&u.to_ascii_lowercase()))
            .copied();
        let title = match control {
            Some(c) => view(c).name,
            None => node.attr_decoded("tit").unwrap_or_default().into_owned(),
        };
        let own = control.and_then(|c| crate::app_entry::read(c, crate::app_entry::ICON));
        let icon = match node.attr("ico").filter(|i| !i.is_empty()) {
            Some(i) => Some(i.to_string()),
            None => own,
        };
        let icon = match icon {
            Some(i) => crate::icons::file(&i)?,
            None => String::new(),
        };
        Some(format!(
            r#""title":{},"icon":{}"#,
            json_str(&title),
            json_str(&icon)
        ))
    }
}

/// The `nodes` of a node, which one without any does not have.
fn children(nodes: &[String]) -> String {
    match nodes {
        [] => String::new(),
        _ => format!(r#","nodes":[{}]"#, nodes.join(",")),
    }
}

/// What a node or the root says about the consumption no meter measures
/// (`rst="true"`): its icon (`rstIco=`) and its name (`rstName=`).
fn rest(node: &Element) -> Option<String> {
    if node.attr("rst") != Some("true") {
        return Some(String::new());
    }
    let icon = match node.attr("rstIco").filter(|i| !i.is_empty()) {
        Some(i) => Some(crate::icons::file(i)?),
        None => None,
    };
    Some(format!(
        r#","rest":true{}{}{}"#,
        member("restMeter", Some(node.attr("u")?)),
        member("restIcon", icon.as_deref()),
        member("restName", node.attr_decoded("rstName").as_deref())
    ))
}
