//! The trees of the energy flow monitor (`EFM`) and the wallbox manager
//! (`WBEM`): `<root>` with a `<nd>` per meter, wallbox or group. A node on
//! the top level has states of its own.

use super::super::{member, stat_format};
use super::Cx;
use super::{float, json_str, view};
use crate::trees::nodes;
use crate::uuid::LoxUuid;
use crate::xml::Element;
use sha2::{Digest, Sha256};

/// The UUID in the entry of the node for a rest. The program does not hold
/// it, and every save of Loxone Config makes a new one; this one follows from
/// the meter's.
fn rest_node(meter: &str) -> Option<String> {
    let hash = Sha256::digest(format!("rest {}", meter.to_ascii_lowercase()).as_bytes());
    let mut u = LoxUuid::parse(meter).ok()?;
    u.mid = 0x100 + u16::from_be_bytes([hash[0], hash[1]]) % 0x2e8;
    u.seq = u16::from_be_bytes([hash[2], hash[3]]);
    u.tail = [0xff; 8];
    u.tail[2..].copy_from_slice(&hash[4..10]);
    Some(u.to_string())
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

impl Cx<'_, '_> {
    /// The block's `<root>`.
    fn root(&self) -> Option<&Element> {
        match self.rows("root")[..] {
            [root] => Some(root),
            _ => None,
        }
    }

    /// How many nodes have states of their own, the one for the rest
    /// included.
    pub(super) fn top_nodes(&self) -> usize {
        self.root().map_or(0, |r| {
            nodes(r).count() + usize::from(self.rest_meter(r).is_some())
        })
    }

    /// The meter for the rest below a node or the root: a block inside the
    /// monitor with the node's UUID.
    fn rest_meter(&self, node: &Element) -> Option<&Element> {
        if self.el.attr("Type") != Some("EFM") || node.attr("rst") != Some("true") {
            return None;
        }
        let u = node.attr("u")?;
        self.rows("C").into_iter().find(|c| c.attr("U") == Some(u))
    }

    /// `subControls` of the energy flow monitor: its meters for the rests.
    pub(super) fn rest_controls(&self) -> Option<String> {
        let meters = self
            .rows("C")
            .into_iter()
            .map(|c| {
                Some(format!(
                    "{}:{}",
                    json_str(&format!("U:{}", c.attr("U")?)),
                    super::super::entry(c, self.objs)?
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(format!("{{{}}}", meters.join(",")))
    }

    /// `details` of the energy flow monitor.
    pub(super) fn energy_flow(&self) -> Option<String> {
        let root = self.root()?;
        let mut nodes = nodes(root)
            .zip(&self.special)
            .map(|(n, state)| self.flow_node(n, Some(state)))
            .collect::<Option<Vec<_>>>()?;
        nodes.extend(self.flow_rest(root, self.special.last().copied())?);
        Some(format!(
            r#","actualFormat":{},"totalFormat":{},"storageFormat":{}{},"nodes":[{}]"#,
            json_str(&self.unit("Un1")?),
            json_str(&self.unit("Un2")?),
            json_str(&self.unit("UnSt")?),
            self.rest(root)?,
            nodes.join(",")
        ))
    }

    fn flow_node(&self, node: &Element, state: Option<&str>) -> Option<String> {
        let mut below = nodes(node)
            .map(|n| self.flow_node(n, None))
            .collect::<Option<Vec<_>>>()?;
        below.extend(self.flow_rest(node, None)?);
        // A node Loxone Config moved below another one may keep the state it
        // had at the top.
        let own = node.attr("liveState").or(node.attr("efmState"));
        let state = own.filter(|s| !s.is_empty()).or(state);
        Some(format!(
            r#"{{"uuid":{},{}{},"nodeType":"{}"{}{}{}}}"#,
            json_str(node.attr("u")?),
            self.label(node)?,
            member("ctrlUuid", node.attr("ctrlUuid")),
            node_type(node)?,
            member("actualEfmState", state),
            self.rest(node)?,
            children(&below)
        ))
    }

    /// The node of the meter for the rest, the last one below `node`. The
    /// outer `None` is for an icon: no save has shown where it goes.
    fn flow_rest(&self, node: &Element, state: Option<&str>) -> Option<Option<String>> {
        let Some(meter) = self.rest_meter(node) else {
            return Some(None);
        };
        let icon = crate::app_entry::read(meter, crate::app_entry::ICON);
        if icon.is_some() || node.attr("rstIco").is_some_and(|i| !i.is_empty()) {
            return None;
        }
        let uuid = meter.attr("U")?;
        Some(Some(format!(
            r#"{{"uuid":{},"title":{},"icon":"","ctrlUuid":{},"nodeType":"Load"{},"isRest":true}}"#,
            json_str(&rest_node(uuid)?),
            json_str(&view(meter).name),
            json_str(uuid),
            member("actualEfmState", state),
        )))
    }

    /// What a node or the root says about a rest without a meter: its icon
    /// (`rstIco=`) and its name (`rstName=`). With one, that is a node.
    fn rest(&self, node: &Element) -> Option<String> {
        if node.attr("rst") != Some("true") || self.rest_meter(node).is_some() {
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
