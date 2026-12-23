//! The trees of the energy flow monitor (`EFM`) and the wallbox manager
//! (`WBEM`): `<root>` with a `<nd>` per meter, wallbox or group.
//!
//! [`read`] turns one into a [`Tree`], [`write`] writes a changed one the way
//! the dialog of Loxone Config does: a node that stays keeps its element and
//! its UUIDs. The facts are in docs/loxone-format.md (*Energy flow monitor and
//! wallbox manager*).

use crate::uuid::LoxUuid;
use crate::xml::{Attr, Element, Node as XmlNode, escape};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// The two blocks with a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TreeKind {
    /// The meters and wallboxes of an energy flow monitor
    Meters,
    /// The wallboxes of a wallbox manager
    Wallboxes,
}

impl TreeKind {
    /// The kind of tree a block type has.
    pub fn of(block_type: &str) -> Option<TreeKind> {
        match block_type {
            "EFM" => Some(TreeKind::Meters),
            "WBEM" => Some(TreeKind::Wallboxes),
            _ => None,
        }
    }

    /// The kind `<block>.<word> = (…)` states.
    pub fn parse(word: &str) -> Option<TreeKind> {
        match word {
            "meters" => Some(TreeKind::Meters),
            "wallboxes" => Some(TreeKind::Wallboxes),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            TreeKind::Meters => "meters",
            TreeKind::Wallboxes => "wallboxes",
        }
    }

    pub fn block_type(self) -> &'static str {
        match self {
            TreeKind::Meters => "EFM",
            TreeKind::Wallboxes => "WBEM",
        }
    }

    /// Whether a block of this type can be in the tree.
    pub fn takes(self, block_type: &str) -> bool {
        match self {
            TreeKind::Meters => block_type == "Wallbox" || is_meter(block_type),
            TreeKind::Wallboxes => block_type == "Wallbox",
        }
    }

    /// What [`TreeKind::takes`], for a message.
    pub(crate) fn members(self) -> &'static str {
        match self {
            TreeKind::Meters => "meters and wallboxes",
            TreeKind::Wallboxes => "wallboxes",
        }
    }
}

fn is_meter(block_type: &str) -> bool {
    is_storage(block_type)
        || matches!(
            block_type,
            "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterPUni" | "MeterPBi"
        )
}

/// A storage meter: its node is always the storage kind.
pub(crate) fn is_storage(block_type: &str) -> bool {
    matches!(block_type, "MeterAbsSt" | "MeterPSt")
}

/// What a meter measures in the energy flow. A storage meter and a wallbox
/// have a kind of their own, and so does a node with others below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flow {
    #[default]
    Consumer,
    Grid,
    Producer,
}

impl Flow {
    /// The word before the name, none for the default.
    pub fn word(self) -> Option<&'static str> {
        match self {
            Flow::Consumer => None,
            Flow::Grid => Some("grid"),
            Flow::Producer => Some("producer"),
        }
    }

    pub fn parse(word: &str) -> Option<Flow> {
        match word {
            "consumer" => Some(Flow::Consumer),
            "grid" => Some(Flow::Grid),
            "producer" => Some(Flow::Producer),
            _ => None,
        }
    }
}

/// What a node stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A block: its name in source, its UUID in a config
    Block(String, Flow),
    /// A group with its title
    Group(String),
}

/// A node with what is below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub what: What,
    pub below: Tree,
}

/// The nodes below the root or a node, and its settings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tree {
    pub nodes: Vec<TreeNode>,
    /// The consumption no meter measures gets a meter of its own. The text is
    /// its name, empty for the default.
    pub rest: Option<String>,
    /// What a group of wallboxes or the whole installation may draw, in kW.
    pub fuse: Option<String>,
    /// A group's icon: its name in source, the value of `ico=` in a config
    pub icon: Option<String>,
}

/// The fuse Loxone Config gives a new manager and a new group, in kW.
pub const DEFAULT_FUSE: &str = "11";

impl Tree {
    /// Every block in the tree, a node before those below it.
    pub fn blocks(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect<'a>(&'a self, out: &mut Vec<&'a str>) {
        for n in &self.nodes {
            if let What::Block(name, _) = &n.what {
                out.push(name);
            }
            n.below.collect(out);
        }
    }

    /// Changes every block's name, [`Tree::blocks`] order.
    pub fn visit_blocks<E>(
        &mut self,
        f: &mut impl FnMut(&mut String) -> Result<(), E>,
    ) -> Result<(), E> {
        for n in &mut self.nodes {
            if let What::Block(name, _) = &mut n.what {
                f(name)?;
            }
            n.below.visit_blocks(f)?;
        }
        Ok(())
    }

    /// Takes blocks out. What was below one moves up into its place, and a
    /// node with nothing left below shows no rest.
    pub(crate) fn drop_blocks(&mut self, gone: &dyn Fn(&str) -> bool) {
        for mut n in std::mem::take(&mut self.nodes) {
            n.below.drop_blocks(gone);
            if n.below.nodes.is_empty() {
                n.below.rest = None;
            }
            match &n.what {
                What::Block(name, _) if gone(name) => self.nodes.append(&mut n.below.nodes),
                _ => self.nodes.push(n),
            }
        }
    }

    /// Whether nothing is in it and nothing is set.
    pub fn is_empty(&self) -> bool {
        let fuse = self.fuse.as_deref().unwrap_or(DEFAULT_FUSE);
        self.nodes.is_empty() && self.rest.is_none() && fuse == DEFAULT_FUSE
    }

    /// The settings as written after the nodes.
    pub(crate) fn settings(&self) -> Vec<String> {
        let mut out = Vec::new();
        match self.rest.as_deref() {
            Some("") => out.push("Rest: on".to_string()),
            Some(name) => out.push(format!("Rest: {}", quoted(name))),
            None => {}
        }
        if let Some(kw) = &self.fuse {
            out.push(format!("Fuse: {kw}"));
        }
        if let Some(icon) = &self.icon {
            out.push(format!("Icon: {}", quoted(icon)));
        }
        out
    }
}

/// A text in quotes, as the source writes it.
fn quoted(s: &str) -> String {
    crate::logic::quote(s)
}

impl TreeNode {
    /// The node without what is below it, as written.
    pub(crate) fn head(&self) -> String {
        match &self.what {
            What::Block(name, flow) => match flow.word() {
                Some(word) => format!("{word} {name}"),
                None => name.clone(),
            },
            What::Group(title) => format!("group {}", quoted(title)),
        }
    }

    /// Whether it is written with parentheses.
    pub(crate) fn opens(&self) -> bool {
        matches!(self.what, What::Group(_)) || self.below != Tree::default()
    }
}

/// The tree on one line, without its parentheses.
impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let nodes = self.nodes.iter().map(TreeNode::to_string);
        let parts: Vec<String> = nodes.chain(self.settings()).collect();
        f.write_str(&parts.join(", "))
    }
}

impl fmt::Display for TreeNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.head())?;
        if self.opens() {
            write!(f, " ({})", self.below)?;
        }
        Ok(())
    }
}

/// A number of kW as Loxone Config writes it: no zeros at the end.
pub(crate) fn kw(text: &str) -> Option<String> {
    let v: f64 = text.trim().parse().ok()?;
    (v.is_finite() && v >= 0.0).then(|| v.to_string())
}

/// The `<nd>` right below a `<root>` or a `<nd>`.
pub(crate) fn nodes(of: &Element) -> impl Iterator<Item = &Element> {
    of.child_elements().filter(|c| c.name == "nd")
}

fn root_of(el: &Element) -> Option<&Element> {
    el.child_elements().find(|c| c.name == "root")
}

/// Every block a monitor or a manager names, whether or not [`read`] can
/// tell the rest of its tree.
pub(crate) fn named(el: &Element) -> BTreeSet<String> {
    fn walk(of: &Element, out: &mut BTreeSet<String>) {
        for n in nodes(of) {
            out.extend(n.attr("ctrlUuid").map(str::to_string));
            walk(n, out);
        }
    }
    let mut out = BTreeSet::new();
    if let Some(root) = root_of(el) {
        walk(root, &mut out);
    }
    out
}

/// Reads the tree of a monitor or a manager. The blocks are their UUIDs, an
/// icon the value of `ico=`. The error says what the source has no words
/// for.
pub(crate) fn read<'a>(
    el: &Element,
    type_of: &impl Fn(&str) -> Option<&'a str>,
) -> Result<Tree, String> {
    let kind = TreeKind::of(el.attr("Type").unwrap_or("")).ok_or("the block has no tree")?;
    let mut seen = BTreeSet::new();
    match root_of(el) {
        Some(root) => {
            if el.child_elements().filter(|c| c.name == "root").count() > 1 {
                return Err("it has more than one tree".into());
            }
            branch(root, kind, true, type_of, &mut seen)
        }
        None => Ok(Tree {
            fuse: (kind == TreeKind::Wallboxes).then(|| DEFAULT_FUSE.to_string()),
            ..Tree::default()
        }),
    }
}

fn branch<'a>(
    of: &Element,
    kind: TreeKind,
    limits: bool,
    type_of: &impl Fn(&str) -> Option<&'a str>,
    seen: &mut BTreeSet<String>,
) -> Result<Tree, String> {
    let mut out = Tree::default();
    if let Some(other) = of.child_elements().find(|c| c.name != "nd") {
        return Err(format!("a node holds a <{}>", other.name));
    }
    for n in nodes(of) {
        let title = || n.attr_decoded("tit").unwrap_or_default().into_owned();
        let Some(uuid) = n.attr("ctrlUuid") else {
            if n.attr("t").unwrap_or("0") != "0" {
                return Err(format!("the node \"{}\" names no block", title()));
            }
            let mut below = branch(n, kind, true, type_of, seen)?;
            if below.rest.is_some() {
                return Err(format!("the group \"{}\" shows a rest", title()));
            }
            below.icon = n.attr("ico").filter(|i| !i.is_empty()).map(str::to_string);
            out.nodes.push(TreeNode {
                what: What::Group(title()),
                below,
            });
            continue;
        };
        let ty = type_of(uuid).ok_or_else(|| format!("{uuid} is not in the config"))?;
        if !kind.takes(ty) {
            return Err(format!(
                "{uuid} is a {ty}, not one of its {}",
                kind.members()
            ));
        }
        if !seen.insert(uuid.to_string()) {
            return Err(format!("{uuid} is in it twice"));
        }
        let below = branch(n, kind, false, type_of, seen)?;
        let t = n.attr("t").unwrap_or("0");
        let flow = match (kind, t) {
            (TreeKind::Wallboxes, "1") if below == Tree::default() => Flow::Consumer,
            (TreeKind::Meters, "5") => Flow::Consumer,
            (TreeKind::Meters, "3") if is_storage(ty) && below.nodes.is_empty() => Flow::Consumer,
            (TreeKind::Meters, "6") if ty == "Wallbox" && below.nodes.is_empty() => Flow::Consumer,
            (TreeKind::Meters, "1" | "2" | "4")
                if is_meter(ty) && !is_storage(ty) && below.nodes.is_empty() =>
            {
                match t {
                    "2" => Flow::Grid,
                    "4" => Flow::Producer,
                    _ => Flow::Consumer,
                }
            }
            _ => {
                return Err(format!(
                    "{uuid} is a node of kind {t}, which a {ty} never is"
                ));
            }
        };
        if below.nodes.is_empty() && below.rest.is_some() {
            return Err(format!("{uuid} shows a rest without a meter below it"));
        }
        out.nodes.push(TreeNode {
            what: What::Block(uuid.to_string(), flow),
            below,
        });
    }
    if kind == TreeKind::Meters && of.attr("rst") == Some("true") {
        out.rest = Some(of.attr_decoded("rstName").unwrap_or_default().into_owned());
    }
    if kind == TreeKind::Wallboxes && limits {
        let fuse = of.attr("fuse").unwrap_or("0");
        out.fuse = Some(kw(fuse).ok_or_else(|| format!("its fuse is \"{fuse}\""))?);
    }
    Ok(out)
}

/// The tree of a block for the fingerprint: every node with its depth, what
/// it stands for and its settings. Empty for a block without one.
pub(crate) fn outline(el: &Element) -> Vec<String> {
    fn walk(of: &Element, depth: usize, out: &mut Vec<String>) {
        let mut line = format!("{depth}");
        let title = of.attr("ctrlUuid").is_none().then_some("tit");
        let icon = title.map(|_| "ico");
        let names = ["t", "ctrlUuid", "rst", "rstName", "fuse"];
        for name in title.into_iter().chain(icon).chain(names) {
            if let Some(v) = of.attr(name).filter(|v| !v.is_empty()) {
                line.push_str(&format!(" {name}={v}"));
            }
        }
        out.push(line);
        nodes(of).for_each(|n| walk(n, depth + 1, out));
    }
    let mut out = Vec::new();
    if TreeKind::of(el.attr("Type").unwrap_or("")).is_some()
        && let Some(root) = root_of(el)
        && (nodes(root).next().is_some() || root.attr("rst").is_some())
    {
        walk(root, 0, &mut out);
    }
    out
}

/// A changed thing of a tree, with its value before and after.
pub(crate) type Change = (String, Option<String>, Option<String>);

/// What differs between two trees of one block: each node that came, went or
/// is another kind or elsewhere, the settings, and the order of a level whose
/// nodes are the same.
pub(crate) fn changes(from: &Element, to: &Element) -> Vec<Change> {
    /// What a tree says of each node, by a key that survives a move.
    struct Side {
        of: BTreeMap<String, (String, String)>,
        order: BTreeMap<String, (String, Vec<(String, String)>)>,
    }
    fn walk(of: &Element, key: &str, name: &str, side: &mut Side) {
        let mut settings = Vec::new();
        if of.attr("rst") == Some("true") {
            settings.push(match of.attr_decoded("rstName").as_deref() {
                Some("") | None => "Rest: on".to_string(),
                Some(n) => format!("Rest: {}", quoted(n)),
            });
        }
        if let Some(kw) = of.attr("fuse") {
            settings.push(format!("Fuse: {kw}"));
        }
        if !settings.is_empty() {
            let label = if key.is_empty() { "settings" } else { name };
            let at = format!("{label}{}", if key.is_empty() { "" } else { " settings" });
            side.of
                .insert(format!("{key} settings"), (at, settings.join(", ")));
        }
        let mut level = Vec::new();
        let mut groups: BTreeMap<String, usize> = BTreeMap::new();
        for n in nodes(of) {
            let title = n.attr_decoded("tit").unwrap_or_default();
            let (key, label) = match n.attr("ctrlUuid") {
                Some(u) => (u.to_string(), quoted(&title)),
                None => {
                    let nth = groups.entry(title.to_string()).or_default();
                    *nth += 1;
                    let label = format!("group {}", quoted(&title));
                    (format!("{label} {nth}"), label)
                }
            };
            let kind = match n.attr("t").unwrap_or("0") {
                _ if n.attr("fuse").is_some() || n.attr("ctrlUuid").is_none() => "group",
                "1" if n.attr("Pmax").is_some() => "wallbox",
                "1" => "consumer",
                "2" => "grid",
                "3" => "storage",
                "4" => "producer",
                "5" => "distributor",
                "6" => "wallbox",
                other => other,
            };
            let place = if name.is_empty() {
                kind.to_string()
            } else {
                format!("{kind} below {name}")
            };
            side.of.insert(key.clone(), (label.clone(), place));
            level.push((key.clone(), label.clone()));
            walk(n, &key, &label, side);
        }
        side.order
            .insert(key.to_string(), (name.to_string(), level));
    }
    let word = match TreeKind::of(to.attr("Type").unwrap_or("")) {
        Some(kind) => kind.word(),
        None => return Vec::new(),
    };
    let side = |el: &Element| {
        let mut side = Side {
            of: BTreeMap::new(),
            order: BTreeMap::new(),
        };
        if let Some(root) = root_of(el) {
            walk(root, "", "", &mut side);
        }
        side
    };
    let (a, b) = (side(from), side(to));
    let mut out = Vec::new();
    for key in a.of.keys().chain(b.of.keys()).collect::<BTreeSet<_>>() {
        let (was, is) = (a.of.get(key), b.of.get(key));
        if was.map(|w| &w.1) != is.map(|i| &i.1) {
            let label = &is.or(was).expect("one side has it").0;
            out.push((
                format!("{word} {label}"),
                was.map(|w| w.1.clone()),
                is.map(|i| i.1.clone()),
            ));
        }
    }
    for (key, (name, now)) in &b.order {
        let Some((_, was)) = a.order.get(key) else {
            continue;
        };
        let common = |of: &[(String, String)], other: &[(String, String)]| -> Vec<String> {
            let kept = of.iter().filter(|(k, _)| other.iter().any(|(o, _)| o == k));
            kept.map(|(k, _)| k.clone()).collect()
        };
        if common(was, now) != common(now, was) {
            let names = |of: &[(String, String)]| {
                let all: Vec<&str> = of.iter().map(|(_, l)| l.as_str()).collect();
                all.join(", ")
            };
            let below = if name.is_empty() {
                String::new()
            } else {
                format!(" below {name}")
            };
            out.push((
                format!("{word} order{below}"),
                Some(names(was)),
                Some(names(now)),
            ));
        }
    }
    out
}

/// The kind of a node (`t=`).
fn node_kind(kind: TreeKind, block_type: &str, node: &TreeNode, flow: Flow) -> &'static str {
    match kind {
        TreeKind::Wallboxes => "1",
        TreeKind::Meters if !node.below.nodes.is_empty() => "5",
        TreeKind::Meters if is_storage(block_type) => "3",
        TreeKind::Meters if block_type == "Wallbox" => "6",
        TreeKind::Meters => match flow {
            Flow::Consumer => "1",
            Flow::Grid => "2",
            Flow::Producer => "4",
        },
    }
}

/// What [`write`] needs besides the block.
pub(crate) struct Around<'a> {
    /// The type and the title of a block in the tree
    pub block: &'a dyn Fn(&str) -> (String, String),
    /// The serial in the UUIDs of the states
    pub machine: [u8; 6],
    /// Whether the project is an English one
    pub english: bool,
}

/// UUIDs for new nodes and states, derived from the block and what they are
/// for: the same source gives the same ones, and the lockfile holds none.
struct Derived<'a> {
    of: LoxUuid,
    name: &'a str,
    machine: [u8; 6],
    taken: BTreeSet<String>,
}

impl Derived<'_> {
    fn hash(&self, what: &str, key: &str, salt: u32) -> [u8; 32] {
        Sha256::digest(format!("{} {what} {key} {salt}", self.name).as_bytes()).into()
    }

    /// The parts Loxone Config fills with the time, in its range. What a
    /// compile mints has a 0 or another small number in the middle.
    fn uuid(&self, h: &[u8; 32], tail: [u8; 6]) -> LoxUuid {
        let mut t = [0xff; 8];
        t[2..].copy_from_slice(&tail);
        LoxUuid {
            time: self.of.time,
            mid: 0x100 + u16::from_be_bytes([h[0], h[1]]) % 0x2e8,
            seq: u16::from_be_bytes([h[2], h[3]]),
            tail: t,
        }
    }

    fn free(&mut self, make: impl Fn(&Self, u32) -> LoxUuid) -> String {
        let mut salt = 0;
        loop {
            let u = make(self, salt).to_string();
            if self.taken.insert(u.clone()) {
                return u;
            }
            salt += 1;
        }
    }

    /// The UUID of a node, whose end belongs to no Miniserver.
    fn node(&mut self, key: &str) -> String {
        self.free(|s, salt| {
            let h = s.hash("node", key, salt);
            s.uuid(&h, h[4..10].try_into().expect("6 bytes"))
        })
    }

    /// The UUID of a state.
    fn state(&mut self, key: &str) -> String {
        self.free(|s, salt| s.uuid(&s.hash("state", key, salt), s.machine))
    }
}

/// Gives `el` the attributes of `want` in this order; what else it has goes
/// behind them. A value of `None` takes an attribute away.
fn set_ordered(el: &mut Element, want: &[(&str, Option<String>)]) {
    let mut old = std::mem::take(&mut el.attrs);
    for (name, value) in want {
        let was = old.iter().position(|a| a.name == *name);
        if let Some(i) = was {
            old.remove(i);
        }
        if let Some(v) = value {
            el.attrs.push(Attr {
                name: (*name).to_string(),
                value: v.clone(),
            });
        }
    }
    el.attrs.append(&mut old);
}

/// The nodes of the old tree, without what was below them.
#[derive(Default)]
struct Old {
    blocks: BTreeMap<String, Element>,
    groups: BTreeMap<String, VecDeque<Element>>,
    /// The states of each node on the top level, by its `u=`.
    states: BTreeMap<String, Vec<String>>,
    rest_state: Option<String>,
    /// The nodes and the root with a meter for the rest.
    rests: BTreeMap<String, String>,
}

impl Old {
    fn of(el: &Element, kind: TreeKind) -> Old {
        let mut old = Old::default();
        let Some(root) = root_of(el) else { return old };
        old.take(root);
        let special: Vec<String> = special(el);
        let top: Vec<&Element> = nodes(root).collect();
        let keys = top.iter().map(|n| n.attr("u").unwrap_or("").to_string());
        match kind {
            TreeKind::Meters => {
                let rest = usize::from(root.attr("rst") == Some("true"));
                if special.len() == top.len() + rest {
                    old.states = keys.zip(special.iter().map(|s| vec![s.clone()])).collect();
                    old.rest_state = (rest == 1).then(|| special[top.len()].clone());
                }
            }
            TreeKind::Wallboxes => {
                if special.len() == 1 + 2 * top.len() {
                    old.states = keys
                        .zip(special[1..].chunks(2).map(<[String]>::to_vec))
                        .collect();
                }
            }
        }
        old
    }

    fn take(&mut self, of: &Element) {
        if of.attr("rst") == Some("true")
            && let Some(u) = of.attr("u")
        {
            let name = of.attr_decoded("rstName").unwrap_or_default();
            self.rests.insert(u.to_string(), name.into_owned());
        }
        for n in nodes(of) {
            self.take(n);
            let mut own = Element::new("nd");
            own.attrs = n.attrs.clone();
            match n.attr("ctrlUuid") {
                Some(u) => {
                    self.blocks.insert(u.to_string(), own);
                }
                None => {
                    let title = n.attr_decoded("tit").unwrap_or_default().into_owned();
                    self.groups.entry(title).or_default().push_back(own);
                }
            }
        }
    }
}

fn special(el: &Element) -> Vec<String> {
    el.attr("SpStates")
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Replaces the tree of a monitor or a manager. Returns the connectors of
/// the rest meters it took away, which nothing may read any more.
pub(crate) fn write(el: &mut Element, tree: &Tree, around: &Around) -> Result<Vec<String>, String> {
    let kind = TreeKind::of(el.attr("Type").unwrap_or("")).ok_or("the block has no tree")?;
    let monitor = el.attr("U").unwrap_or("").to_string();
    let of = LoxUuid::parse(&monitor).map_err(|e| e.to_string())?;
    let mut old = Old::of(el, kind);
    // Only the block's own UUIDs have its time and could be the same.
    let mut taken: BTreeSet<String> = special(el).into_iter().collect();
    let elements = old.blocks.values().chain(old.groups.values().flatten());
    taken.extend(elements.filter_map(|e| e.attr("u")).map(str::to_string));
    let mut derived = Derived {
        of,
        name: &monitor,
        machine: around.machine,
        taken,
    };

    let mut root = Element::new("root");
    if let Some(r) = root_of(el) {
        root.attrs = r.attrs.clone();
    }
    let attr = |el: &Element, name: &str| el.attr(name).map(str::to_string);
    let u = attr(&root, "u").unwrap_or_else(|| derived.node("root"));
    let mut want = vec![("u", Some(u))];
    if kind == TreeKind::Meters {
        want.push(("t", Some("5".to_string())));
    }
    want.push(("ico", attr(&root, "ico")));
    want.push(("ctrlUuid", Some(monitor.clone())));
    match kind {
        TreeKind::Meters => want.extend(rest_attrs(&root, tree.rest.as_deref())),
        TreeKind::Wallboxes => {
            let fuse = tree.fuse.clone().unwrap_or(DEFAULT_FUSE.to_string());
            want.push(("fuse", Some(fuse)));
        }
    }
    set_ordered(&mut root, &want);

    let mut states = match kind {
        TreeKind::Meters => Vec::new(),
        TreeKind::Wallboxes => vec![match special(el).into_iter().next() {
            Some(s) => s,
            None => derived.state("limited"),
        }],
    };
    let mut build = Build {
        kind,
        // Before the liveState= of Loxone Config 17.3.
        live: el.attr("V").and_then(|v| v.parse::<u32>().ok()) >= Some(179),
        old: &mut old,
        derived: &mut derived,
        around,
        states: &mut states,
    };
    build.nodes(&mut root, &tree.nodes, true);
    if tree.rest.is_some() {
        let rest = old.rest_state.take();
        states.push(rest.unwrap_or_else(|| derived.state("rest")));
    }

    match el
        .children
        .iter()
        .position(|c| matches!(c, XmlNode::Element(e) if e.name == "root"))
    {
        Some(i) => el.children[i] = XmlNode::Element(root),
        None => {
            let after = el
                .children
                .iter()
                .rposition(
                    |c| matches!(c, XmlNode::Element(e) if matches!(e.name.as_str(), "Co" | "IoData")),
                )
                .map_or(0, |i| i + 1);
            el.children.insert(after, XmlNode::Element(root));
            el.self_closing = false;
        }
    }
    insert_after(
        el,
        "SpStates",
        &states.join(","),
        &["Cl", "Nio", "LtE", "WF"],
    );
    Ok(if kind == TreeKind::Meters {
        rest_meters(el, &old.rests, around)
    } else {
        Vec::new()
    })
}

/// `rst=`, `rstIco=` and `rstName=` of a node or the root.
fn rest_attrs(node: &Element, rest: Option<&str>) -> [(&'static str, Option<String>); 3] {
    [
        ("rst", rest.map(|_| "true".to_string())),
        ("rstIco", rest.and(node.attr("rstIco")).map(str::to_string)),
        ("rstName", rest.map(|n| escape(n).into_owned())),
    ]
}

struct Build<'a, 'b> {
    kind: TreeKind,
    live: bool,
    old: &'a mut Old,
    derived: &'a mut Derived<'b>,
    around: &'a Around<'a>,
    states: &'a mut Vec<String>,
}

impl Build<'_, '_> {
    fn nodes(&mut self, into: &mut Element, nodes: &[TreeNode], top: bool) {
        for n in nodes {
            let mut e = self.node(n, top);
            self.nodes(&mut e, &n.below.nodes, false);
            into.push_child(e);
        }
    }

    fn node(&mut self, n: &TreeNode, top: bool) -> Element {
        let (known, key) = match &n.what {
            What::Block(uuid, _) => (self.old.blocks.remove(uuid), uuid.clone()),
            What::Group(title) => (
                self.old.groups.get_mut(title).and_then(VecDeque::pop_front),
                format!("group {title}"),
            ),
        };
        let mut e = known.unwrap_or_else(|| Element::new("nd"));
        let attr = |name: &str| e.attr(name).map(str::to_string);
        let u = match attr("u") {
            Some(u) => u,
            None => self.derived.node(&key),
        };
        let states = self.states_of(&u, top);
        let state = |i: usize| states.get(i).cloned();
        let mut want = vec![("u", Some(u))];
        match (&n.what, self.kind) {
            (What::Group(title), kind) => {
                want.push(("t", attr("t")));
                want.push(("tit", Some(escape(title).into_owned())));
                want.push(("ico", n.below.icon.clone()));
                match kind {
                    // The states of a group on the top level are its sum.
                    TreeKind::Meters => {
                        want.push(("liveState", state(0).filter(|_| self.live)));
                        want.push(("efmState", state(0)));
                    }
                    TreeKind::Wallboxes => {
                        want.push(("state", state(0)));
                        want.push(("state2", state(1)));
                        let fuse = n.below.fuse.clone().unwrap_or(DEFAULT_FUSE.to_string());
                        want.push(("fuse", Some(fuse)));
                    }
                }
            }
            (What::Block(uuid, flow), kind) => {
                let (ty, title) = (self.around.block)(uuid);
                want.push(("t", Some(node_kind(kind, &ty, n, *flow).to_string())));
                let title = || escape(&title).into_owned();
                want.push(("tit", Some(attr("tit").unwrap_or_else(title))));
                want.push(("ico", attr("ico")));
                match kind {
                    TreeKind::Meters if self.live => {
                        want.push(("liveState", state(0)));
                        want.push(("ctrlUuid", Some(uuid.clone())));
                        let [rst, icon, name] = rest_attrs(&e, n.below.rest.as_deref());
                        want.extend([rst, icon, ("efmState", state(0)), name]);
                    }
                    TreeKind::Meters => {
                        want.push(("liveState", None));
                        want.push(("efmState", state(0)));
                        want.push(("ctrlUuid", Some(uuid.clone())));
                        want.extend(rest_attrs(&e, n.below.rest.as_deref()));
                    }
                    TreeKind::Wallboxes => {
                        want.push(("ctrlUuid", Some(uuid.clone())));
                        want.push(("state", state(0)));
                        want.push(("state2", state(1)));
                        for (name, new) in [("Pmax", "0"), ("Pmin", "0"), ("HPwr", "false")] {
                            want.push((name, Some(attr(name).unwrap_or(new.to_string()))));
                        }
                    }
                }
            }
        }
        set_ordered(&mut e, &want);
        e
    }

    /// The states of a node, none below the top level.
    fn states_of(&mut self, u: &str, top: bool) -> Vec<String> {
        if !top {
            return Vec::new();
        }
        let own = match self.old.states.remove(u) {
            Some(s) => s,
            None => match self.kind {
                TreeKind::Meters => vec![self.derived.state(u)],
                TreeKind::Wallboxes => vec![
                    self.derived.state(u),
                    self.derived.state(&format!("{u} limited")),
                ],
            },
        };
        self.states.extend(own.iter().cloned());
        own
    }
}

/// Sets an attribute; a new one goes behind the last of `after`.
pub(crate) fn insert_after(el: &mut Element, name: &str, value: &str, after: &[&str]) {
    if el.attr(name).is_some() {
        el.set_attr(name, value);
        return;
    }
    let at = el
        .attrs
        .iter()
        .rposition(|a| after.contains(&a.name.as_str()))
        .map_or(el.attrs.len(), |i| i + 1);
    el.attrs.insert(
        at,
        Attr {
            name: name.to_string(),
            value: escape(value).into_owned(),
        },
    );
}

/// Makes a new energy flow monitor record like one Loxone Config inserts.
pub(crate) fn record_flow(el: &mut Element) {
    insert_after(
        el,
        "StatsType",
        "8",
        &["Cl", "Nio", "LtE", "WF", "SpStates", "UnSt", "Un1", "Un2"],
    );
    if el.child_elements().any(|c| c.name == "statGrp") {
        return;
    }
    let live = el.attr("V").and_then(|v| v.parse::<u32>().ok()) >= Some(179);
    for (id, mode, sum) in [
        ("3", "10", false),
        ("1", "11", true),
        ("4", "11", true),
        ("2", "11", true),
    ] {
        // The fourth came with Loxone Config 17.3.
        if id == "4" && !live {
            continue;
        }
        let mut g = Element::new("statGrp");
        g.set_attr("id", id);
        g.set_attr("m", mode);
        if sum {
            g.set_attr("acc", "true");
        }
        el.push_child(g);
    }
}

/// The name Loxone Config gives a meter for the rest without one.
fn rest_title(english: bool) -> &'static str {
    if english { "Other" } else { "Rest" }
}

/// Gives the monitor a meter for each rest that is new and takes away those
/// of a rest it no longer shows. One Loxone Config left behind earlier
/// stays. Returns the connectors of the meters that are gone.
fn rest_meters(
    el: &mut Element,
    before: &BTreeMap<String, String>,
    around: &Around,
) -> Vec<String> {
    fn rests(of: &Element, out: &mut Vec<(String, String, Option<String>)>) {
        if of.attr("rst") == Some("true") {
            out.push((
                of.attr("u").unwrap_or("").to_string(),
                of.attr_decoded("rstName").unwrap_or_default().into_owned(),
                of.attr("rstIco").map(str::to_string),
            ));
        }
        nodes(of).for_each(|n| rests(n, out));
    }
    let mut now = Vec::new();
    if let Some(root) = root_of(el) {
        rests(root, &mut now);
    }
    let mut gone = Vec::new();
    let is_gone = |e: &Element| {
        let u = e.attr("U").unwrap_or("");
        e.name == "C" && before.contains_key(u) && !now.iter().any(|(n, ..)| n == u)
    };
    el.children.retain(|c| match c {
        XmlNode::Element(e) if is_gone(e) => {
            let ports = e.child_elements().filter(|c| c.name == "Co");
            gone.extend(ports.filter_map(|c| c.attr("U")).map(str::to_string));
            false
        }
        _ => true,
    });
    let default = rest_title(around.english);
    for (u, name, icon) in &now {
        let title = if name.is_empty() { default } else { name };
        let known = el
            .child_elements_mut()
            .find(|c| c.name == "C" && c.attr("U") == Some(u));
        match known {
            // A new name in the dialog is the title of the meter.
            Some(meter) if before.get(u) != Some(name) => meter.set_attr("Title", title),
            Some(_) => {}
            None => {
                let meter = rest_meter(el, u, title, icon.as_deref(), around.english);
                el.push_child(meter);
            }
        }
    }
    gone
}

/// The meter for the rest below a node or the root. Its UUID is the node's.
/// Colour, units, statistics, room and category are the monitor's.
fn rest_meter(
    monitor: &Element,
    uuid: &str,
    title: &str,
    icon: Option<&str>,
    english: bool,
) -> Element {
    const TYPE: &str = "MeterAbsBi";
    let version = monitor.attr("V").unwrap_or("");
    let keys: Vec<&str> = crate::connectors::builtin_at(TYPE, version)
        .or_else(|| crate::connectors::builtin(TYPE).map(<[_]>::to_vec))
        .unwrap_or_default()
        .iter()
        .map(|p| p.key)
        .collect();
    let mut c = Element::new("C");
    let raw = |c: &mut Element, name: &str| {
        if let Some(v) = monitor.attr(name) {
            c.set_attr_raw(name, v);
        }
    };
    c.set_attr("Type", TYPE);
    c.set_attr("IName", uuid);
    raw(&mut c, "V");
    c.set_attr("U", uuid);
    c.set_attr("Title", title);
    raw(&mut c, "Cl");
    c.set_attr("Nio", &keys.len().to_string());
    // Whether the drawing shows the connectors follows the monitor.
    let shown = monitor
        .attr("WF")
        .and_then(|w| w.parse::<u32>().ok())
        .map_or(0, |w| w & 0x4000);
    c.set_attr("WF", &(0x1000 | shown).to_string());
    c.set_attr("PwrN", if english { "Power" } else { "Leistung" });
    raw(&mut c, "Un1");
    raw(&mut c, "Un2");
    c.set_attr("Rec", "");
    c.set_attr("NOEFM", "true");

    let entity: [u8; 6] = Sha256::digest(uuid.as_bytes())[..6]
        .try_into()
        .expect("6 bytes");
    if let Ok(u) = LoxUuid::parse(uuid) {
        for (i, key) in keys.iter().enumerate() {
            let mut tail = [0xff; 8];
            tail[0] = i as u8;
            tail[2..].copy_from_slice(&entity);
            let port = LoxUuid {
                seq: u.seq.wrapping_add(1 + i as u16),
                tail,
                ..u
            };
            let mut co = Element::new("Co");
            co.set_attr("K", key);
            co.set_attr("U", &port.to_string());
            c.push_child(co);
        }
    }
    let mut io = Element::new("IoData");
    io.set_attr("Visu", "true");
    io.set_attr("St", "4");
    if let Some(icon) = icon.filter(|i| !i.is_empty()) {
        io.set_attr_raw("IconV", icon);
    }
    c.push_child(io);
    Shared::of(monitor).give(&mut c);
    c
}

/// What the meters for the rests have from their monitor: units, statistics,
/// room and category.
#[derive(PartialEq, Eq)]
pub(crate) struct Shared {
    attrs: [(&'static str, Option<String>); 3],
    place: [(&'static str, Option<String>); 2],
    /// The modes of the monitor's groups 3 (power) and 1 (energy)
    groups: [Option<String>; 2],
}

impl Shared {
    pub(crate) fn of(monitor: &Element) -> Shared {
        let attr = |el: Option<&Element>, name: &'static str| {
            (name, el.and_then(|e| e.attr(name)).map(str::to_string))
        };
        let io = monitor.child_elements().find(|c| c.name == "IoData");
        let mode = |id: &str| {
            let mut groups = monitor.child_elements().filter(|g| g.name == "statGrp");
            let group = groups.find(|g| g.attr("id") == Some(id))?;
            group.attr("m").map(str::to_string)
        };
        Shared {
            attrs: ["Un1", "Un2", "StatsType"].map(|n| attr(Some(monitor), n)),
            place: ["Cr", "Pr"].map(|n| attr(io, n)),
            groups: [mode("3"), mode("1")],
        }
    }

    fn give(&self, meter: &mut Element) {
        fn set(el: &mut Element, name: &str, value: Option<&String>, before: &str) {
            let at = el.attrs.iter().position(|a| a.name == name);
            match (at, value) {
                (Some(i), Some(v)) => el.attrs[i].value.clone_from(v),
                (Some(i), None) => drop(el.attrs.remove(i)),
                (None, Some(v)) => {
                    let end = el.attrs.len();
                    let at = el.attrs.iter().position(|a| a.name == before);
                    let new = Attr {
                        name: name.to_string(),
                        value: v.clone(),
                    };
                    el.attrs.insert(at.unwrap_or(end), new);
                }
                (None, None) => {}
            }
        }
        for (name, value) in &self.attrs {
            let before = if *name == "StatsType" { "" } else { "Rec" };
            set(meter, name, value.as_ref(), before);
        }
        if let Some(io) = meter.child_elements_mut().find(|c| c.name == "IoData") {
            for (name, value) in &self.place {
                set(io, name, value.as_ref(), "St");
            }
        }
        let is_group = |c: &XmlNode| matches!(c, XmlNode::Element(e) if e.name == "statGrp");
        meter.children.retain(|c| !is_group(c));
        for (id, mode) in ["1", "2"].iter().zip(&self.groups) {
            let Some(mode) = mode else { continue };
            let mut g = Element::new("statGrp");
            g.set_attr("id", id);
            g.set_attr_raw("m", mode);
            if *id == "2" {
                g.set_attr("acc", "true");
            }
            meter.push_child(g);
        }
    }

    /// Gives it to the monitor's meters.
    pub(crate) fn give_all(&self, monitor: &mut Element) {
        let meters = monitor.child_elements_mut().filter(|c| c.name == "C");
        meters.for_each(|m| self.give(m));
    }
}

/// Renames the nodes of the blocks `title` has a new title for.
pub(crate) fn retitle(el: &mut Element, title: &dyn Fn(&str) -> Option<String>) {
    fn walk(of: &mut Element, title: &dyn Fn(&str) -> Option<String>) {
        for n in of.child_elements_mut().filter(|c| c.name == "nd") {
            if let Some(t) = n.attr("ctrlUuid").and_then(title) {
                n.set_attr("tit", &t);
            }
            walk(n, title);
        }
    }
    if let Some(root) = el.child_elements_mut().find(|c| c.name == "root") {
        walk(root, title);
    }
}

/// The bit of `WF=` a meter in a monitor or a manager has.
const IN_A_TREE: u32 = 0x4000_0000;

/// What comes before `Rec=` in a meter or a wallbox.
const BEFORE_REC: &[&str] = &[
    "Cl", "Nio", "LtE", "WF", "MaxLvl", "UnSt", "PwrN", "Un1", "Un2",
];

/// Adds the monitor or manager to those that name a meter (`Rec=`), in the
/// order of the config, which `place` gives.
pub(crate) fn join(
    meter: &mut Element,
    owner: &str,
    place: &impl Fn(&str) -> usize,
    manager: bool,
) {
    let mut list = owners(meter);
    if !list.iter().any(|u| u == owner) {
        let at = list
            .iter()
            .position(|u| place(u) > place(owner))
            .unwrap_or(list.len());
        list.insert(at, owner.to_string());
    }
    set_owners(meter, &list);
    if manager {
        insert_after(meter, "WBEM", owner, &["Rec"]);
    }
}

/// Takes the monitor or manager off a meter's list.
pub(crate) fn leave(meter: &mut Element, owner: &str) {
    let mut list = owners(meter);
    list.retain(|u| u != owner);
    set_owners(meter, &list);
    if meter.attr("WBEM") == Some(owner) {
        meter.remove_attr("WBEM");
    }
}

/// The monitors and managers that name a meter.
pub(crate) fn owners(meter: &Element) -> Vec<String> {
    meter
        .attr("Rec")
        .unwrap_or("")
        .split(',')
        .filter(|u| !u.is_empty())
        .map(str::to_string)
        .collect()
}

fn set_owners(meter: &mut Element, list: &[String]) {
    insert_after(meter, "Rec", &list.join(","), BEFORE_REC);
    if let Some(wf) = meter.attr("WF").and_then(|w| w.parse::<u32>().ok()) {
        let wf = if list.is_empty() {
            wf & !IN_A_TREE
        } else {
            wf | IN_A_TREE
        };
        meter.set_attr("WF", &wf.to_string());
    }
}
