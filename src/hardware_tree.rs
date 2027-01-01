//! All the hardware of the house as a tree: interface, device, input or
//! output, with the room, the status and what uses it. The same devices can
//! be grouped by room or by function instead.
//!
//! Shared by `loxli hw tree`, the web UI and the MCP server; it returns data.

use crate::hardware::{self, HwEntry, HwStatus, LiveDevice};
use crate::logic::{BlockRef, Logic};
use crate::reach::{Names, Wires, reach, wires};
use anyhow::Result;
use loxone_config::LoxoneDoc;
use loxone_config::doc::ObjectSummary;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

// ── What it is ────────────────────────────────────────────────────────────────

/// What a device or an input or output is for.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
    clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
#[schemars(inline)]
pub enum Function {
    Relay,
    Light,
    Input,
    Key,
    AnalogInput,
    AnalogOutput,
    Presence,
    Climate,
    Contact,
    Safety,
    Access,
    Shading,
    Heating,
    Energy,
    Weather,
    Network,
    Virtual,
    Infrastructure,
    Other,
}

impl Function {
    /// Every one with its heading, for the web UI.
    #[cfg(feature = "web")]
    pub fn labels() -> BTreeMap<Function, &'static str> {
        use clap::ValueEnum;
        let all = Function::value_variants().iter();
        all.map(|f| (*f, f.label())).collect()
    }

    /// The heading over many of them.
    pub fn label(self) -> &'static str {
        match self {
            Function::Relay => "Relays",
            Function::Light => "Lights and dimmers",
            Function::Input => "Digital inputs",
            Function::Key => "Keys and touch",
            Function::AnalogInput => "Analog inputs",
            Function::AnalogOutput => "Analog outputs",
            Function::Presence => "Motion and presence",
            Function::Climate => "Temperature and air",
            Function::Contact => "Doors and windows",
            Function::Safety => "Smoke, water and alarm",
            Function::Access => "Access and intercom",
            Function::Shading => "Shading",
            Function::Heating => "Heating and cooling",
            Function::Energy => "Energy",
            Function::Weather => "Weather",
            Function::Network => "Modbus, plugins and network",
            Function::Virtual => "Virtual inputs and outputs",
            Function::Infrastructure => "Miniserver, extensions and bridges",
            Function::Other => "Other",
        }
    }

    /// Something is meant to be wired to it, so a free one is worth knowing.
    fn is_connector(self, output: bool) -> bool {
        use Function::*;
        match self {
            Relay | Light | AnalogOutput => output,
            Input | Key | AnalogInput => !output,
            _ => false,
        }
    }
}

/// Tree and Air devices by their `SubType=`. The names are the ones Loxone
/// Config gives their online status.
fn model(sub_type: u32) -> Option<(&'static str, Function)> {
    use Function::*;
    Some(match sub_type {
        2 => ("Multi Extension Air", Relay),
        5 => ("Smart Socket Air", Relay),
        6 => ("Temperature and Humidity Sensor Air", Climate),
        7 => ("Nano IO Air", Relay),
        8 => ("Motion Sensor Air", Presence),
        17 => ("IR Control Air", Other),
        19 => ("Smoke Detector Air", Safety),
        22 => ("Touch Air", Key),
        25 => ("GEIGER SOLIDline Air", Shading),
        30 => ("Window Handle Air", Contact),
        31 => ("Door and Window Contact Air", Contact),
        32 => ("Water Sensor Air", Safety),
        37 => ("LED Ceiling Light RGBW Air", Light),
        40 => ("Weather Station Air", Weather),
        48 => ("Room Climate Sensor Air", Climate),
        49 | 64 => ("NFC Code Touch Air", Access),
        51 => ("Shading Actuator Air", Shading),
        61 => ("Presence Sensor Air", Presence),
        62 => ("Button Air", Key),
        68 => ("Wrist Button Air", Key),
        70 => ("AC Control Air", Heating),
        74 => ("Touch Flex Air", Key),
        76 => ("Table Lamp Air", Light),
        32769 => ("Valve Actuator Tree", Heating),
        32770 => ("Motion Sensor Tree", Presence),
        32771 | 32773 => ("Touch Tree", Key),
        32774 => ("LED Ceiling Light RGBW Tree", Light),
        32778 => ("Weather Station Tree", Weather),
        32780 => ("RGBW 24V Dimmer Tree", Light),
        32784 => ("Room Climate Sensor Tree", Climate),
        32786 => ("Alarm Siren Tree", Safety),
        32793 => ("Nano 2 Relay Tree", Relay),
        32794 => ("Presence Sensor Tree", Presence),
        32796 => ("NFC Code Touch Tree", Access),
        32797 => ("Air Bridge", Infrastructure),
        32799 => ("Touch Pure Flex Tree", Key),
        32801 => ("Power Supply & Backup", Energy),
        32803 => ("Wallbox Tree", Energy),
        32804 => ("Energy Meter Tree", Energy),
        _ => return None,
    })
}

/// Everything else that holds inputs and outputs, by its `Type=`.
fn holder(block_type: &str) -> Option<(&'static str, Function)> {
    use Function::*;
    Some(match block_type {
        "LoxLIVE" => ("Miniserver", Infrastructure),
        "LoxTree" => ("Tree", Infrastructure),
        "LoxAIR" => ("Air Base", Infrastructure),
        "LoxREL" => ("Relay Extension", Infrastructure),
        "LoxDigin" => ("DI Extension", Infrastructure),
        "LoxMORE" => ("Extension", Infrastructure),
        "LoxOCEAN" => ("EnOcean Extension", Infrastructure),
        "Comm1wire" => ("1-Wire Extension", Infrastructure),
        "Comm485" => ("RS485 or Modbus Extension", Infrastructure),
        "CommDMX" => ("DMX Extension", Infrastructure),
        "EIBline" => ("KNX line", Network),
        "Lox1wireDevice" => ("1-Wire device", Climate),
        "LoxDMXdevice" => ("DMX device", Light),
        "ModbusServer" => ("Modbus server", Network),
        "ModbusDev" => ("Modbus device", Network),
        "BACnetDevice" => ("BACnet", Network),
        "Plugin" => ("Plugin", Network),
        "GenDev" => ("Plugin device", Network),
        "LanInt" => ("Intercommunication", Network),
        "HItcDev" => ("Other Miniserver", Network),
        "NetworkDevice" => ("Network device", Network),
        "VirtualHttpIn" => ("Virtual HTTP input", Virtual),
        "VirtualUdpIn" => ("Virtual UDP input", Virtual),
        "VirtualIn" => ("Virtual input", Virtual),
        "VirtualOut" => ("Virtual output", Virtual),
        _ => return None,
    })
}

/// No hardware: programs, messages, and what belongs to users.
const NOT_HARDWARE: &[&str] = &[
    "Program",
    "TaskCaption",
    "LoggerOutCaption",
    "KeycodeCaption",
    "NFCIDCaption",
    "LightGroup",
    // for the display of a panel
    "ApiActor",
];

/// What a device tells about itself.
const ABOUT_ITSELF: &[&str] = &["Online", "SysTemp", "OvertempShutdown"];

fn is_output(block_type: &str) -> bool {
    block_type.ends_with("ctor")
        || matches!(
            block_type,
            "VoltageOut" | "VirtualOutCmd" | "HItcOut" | "GenTActor"
        )
}

/// What an input or output is for: by itself, else what its device is for.
/// `part` is true for one in the touch part of a Nano.
fn function_of(block_type: &str, sub_type: Option<u32>, device: &Of, part: bool) -> Function {
    use Function::*;
    let of = device.function;
    match (block_type, sub_type) {
        ("Actor", _) => Relay,
        // on a touch panel these numbers are its display
        ("TreeActor" | "LoxAIRactor", Some(8..=15)) if matches!(of, Relay | Shading) => Relay,
        // colors, white, and the four channels of a dimmer
        ("TreeAactor" | "LoxAIRAactor", Some(158 | 160 | 192 | 193 | 35..=38))
        | ("LoxDMXactor", _) => Light,
        ("DigitalIn", _) if of != Access => Input,
        ("VoltageIn", _) if of != Access => AnalogInput,
        ("VoltageOut", _) => AnalogOutput,
        ("VirtualIn" | "VirtualTextIn", _) => Virtual,
        _ if part => Key,
        ("TreeSensor" | "LoxAIRsensor", _) if of == Relay => Input,
        // a ceiling light sees who is there
        ("TreeSensor" | "LoxAIRsensor" | "TreeAsensor" | "LoxAIRAsensor", _) if device.ceiling => {
            Presence
        }
        // the rest of a relay or a lamp, such as its power or its battery
        _ if matches!(of, Relay | Light) => Other,
        _ => of,
    }
}

// ── The tree ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// An interface, a room or a function
    Group,
    Device,
    /// An input or output
    Port,
}

#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub level: Level,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    /// The model of a device, or the block type of an input or output
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<Function>,
    /// None for the room "not assigned"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// None when the Miniserver does not report such a device, or was not asked
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<HwStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    /// Another device of its model has a newer firmware
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub older_firmware: bool,
    /// It did not match a filter, something in it did
    #[serde(skip)]
    around: bool,
    /// Loxone Config has it as a device, which has a page in the web UI
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub listed: bool,
    /// The generation of its hardware; each has its own firmware
    #[serde(skip)]
    generation: Option<String>,
    /// What it is connected to, where the tree does not show it
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
    /// The short name of an input or output (`Q1`)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector: Option<String>,
    /// It does something, rather than report something
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub output: bool,
    /// The device tells about itself: online, temperature
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub system: bool,
    /// The app shows it
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub in_app: bool,
    /// Something is meant to be wired to it, and nothing is
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unused: bool,
    /// What switches it, or what it switches
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<BlockRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

impl Node {
    fn new(level: Level, title: impl Into<String>) -> Node {
        Node {
            level,
            title: title.into(),
            uuid: None,
            kind: None,
            function: None,
            room: None,
            status: None,
            serial: None,
            firmware: None,
            older_firmware: false,
            through: None,
            connector: None,
            output: false,
            system: false,
            in_app: false,
            generation: None,
            around: false,
            listed: false,
            unused: false,
            uses: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn has_problem(&self) -> bool {
        self.status.is_some_and(|s| s != HwStatus::Ok)
    }

    /// This node and all below.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }
}

/// The device an input or output belongs to.
#[derive(Clone, Copy)]
struct Of {
    function: Function,
    /// A lamp with a motion sensor
    ceiling: bool,
    /// Directly in a Miniserver, where captions are interfaces
    top: bool,
}

struct Build<'a> {
    logic: &'a Logic,
    doc: &'a LoxoneDoc,
    objects: &'a [ObjectSummary],
    children: HashMap<usize, Vec<usize>>,
    status: HashMap<String, HwEntry>,
    serials: HashMap<String, Option<String>>,
    wires: Wires,
    names: &'a Names,
    /// The Automatic Designer's rules and their text
    rules: Vec<(String, String)>,
    /// The title of the room "not assigned"
    no_room: Option<String>,
}

/// The hardware of the program, in the order of Loxone Config. `live` is what
/// the Miniserver reports, `names` the controls of its app.
pub fn tree(doc: &LoxoneDoc, live: Option<&[LiveDevice]>, names: &Names) -> Result<Vec<Node>> {
    let logic = Logic::parse(&doc.to_bytes())?;
    let objects = doc.objects();
    let at: HashMap<&[usize], usize> = (objects.iter().enumerate())
        .map(|(i, o)| (o.path.as_slice(), i))
        .collect();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, o) in objects.iter().enumerate() {
        let parent = (0..o.path.len())
            .rev()
            .find_map(|n| at.get(&o.path[..n]).copied());
        if let Some(p) = parent {
            children.entry(p).or_default().push(i);
        }
    }
    let attr = |o: &ObjectSummary, name: &str| {
        let value = doc.element_at(&o.path)?.attr_decoded(name)?;
        Some(value.into_owned())
    };
    let program = hardware::program_devices(doc);
    let entries = live.map(|l| hardware::compare(l, &program));
    let mut status = HashMap::new();
    let mut strangers = Vec::new();
    for e in entries.into_iter().flatten() {
        match e.uuid.clone() {
            Some(u) => {
                status.insert(u, e);
            }
            None => strangers.push(e),
        }
    }
    let b = Build {
        wires: wires(&logic),
        serials: program.into_iter().map(|d| (d.uuid, d.serial)).collect(),
        rules: (objects.iter().filter(|o| o.block_type == "AutopilotRule"))
            .filter_map(|o| Some((o.uuid.clone(), attr(o, "APC")?)))
            .collect(),
        no_room: (objects.iter())
            .find(|o| o.block_type == "Place" && attr(o, "First").as_deref() == Some("true"))
            .and_then(|o| o.title.clone()),
        logic: &logic,
        doc,
        objects: &objects,
        children,
        status,
        names,
    };
    let root = Of {
        function: Function::Other,
        ceiling: false,
        top: false,
    };
    let mut out: Vec<Node> = (0..objects.len())
        .filter(|i| objects[*i].block_type == "LoxLIVE")
        .flat_map(|i| b.nodes(i, root, None))
        .collect();
    if !strangers.is_empty() {
        let mut group = Node::new(Level::Group, "Not in the program");
        group.children = strangers
            .into_iter()
            .map(|e| {
                let mut n = Node::new(Level::Device, e.name.clone());
                n.kind = Some(e.kind.clone());
                n.function = Some(Function::Other);
                n.room = e.place.clone();
                n.report(&e);
                n
            })
            .collect();
        out.push(group);
    }
    mark_older_firmware(&mut out);
    Ok(out)
}

impl Node {
    fn report(&mut self, e: &HwEntry) {
        self.status = Some(e.status);
        self.firmware = e.firmware.clone();
        self.serial = e.serial.clone().or(e.program_serial.clone());
    }
}

impl Build<'_> {
    fn attr(&self, i: usize, name: &str) -> Option<String> {
        let el = self.doc.element_at(&self.objects[i].path)?;
        Some(el.attr_decoded(name)?.into_owned())
    }

    fn room(&self, uuid: &str) -> Option<String> {
        let room = self.logic.blocks.get(uuid)?.room.clone()?;
        (Some(&room) != self.no_room.as_ref()).then_some(room)
    }

    fn below(&self, i: usize, of: Of, part: Option<&str>) -> Vec<Node> {
        let all = self.children.get(&i).into_iter().flatten();
        all.flat_map(|c| self.nodes(*c, of, part)).collect()
    }

    /// What an object is in the tree. A caption that says nothing gives way
    /// to what is in it.
    fn nodes(&self, i: usize, of: Of, part: Option<&str>) -> Vec<Node> {
        let o = &self.objects[i];
        let typ = o.block_type.as_str();
        if NOT_HARDWARE.contains(&typ) {
            return Vec::new();
        }
        let title = (o.title.clone().filter(|t| !t.is_empty()))
            .or(o.iname.clone())
            .unwrap_or_else(|| typ.to_string());
        let has_children = self.children.contains_key(&i);
        if typ.ends_with("Caption") {
            let part = (typ == "LoxDeviceCaption").then_some(title.as_str());
            let inside = Of { top: false, ..of };
            let nodes = self.below(i, inside, part);
            if !of.top || nodes.is_empty() {
                return nodes;
            }
            let mut group = Node::new(Level::Group, title);
            group.children = nodes;
            return vec![group];
        }
        let known = self.serials.contains_key(&o.uuid);
        let is_port = self.logic.blocks.get(&o.uuid).is_some_and(|b| b.has_ports);
        if !known && is_port && !has_children {
            return vec![self.port(i, title, of, part)];
        }
        if !known && !has_children && typ != "Plugin" {
            return Vec::new();
        }

        let sub_type: Option<u32> = self.attr(i, "SubType").and_then(|s| s.parse().ok());
        let by_number = matches!(typ, "TreeDevice" | "LoxAIRDevice" | "LoxAIR");
        let intercom = typ == "NetworkDevice" && sub_type == Some(2);
        let what = match sub_type.filter(|_| by_number).and_then(model) {
            _ if intercom => Some(("Intercom", Function::Access)),
            Some(m) => Some(m),
            None => holder(typ),
        };
        let mut n = Node::new(Level::Device, title);
        let inside = Of {
            function: what.map_or(Function::Other, |w| w.1),
            ceiling: by_number && matches!(sub_type, Some(37 | 32774)),
            top: typ == "LoxLIVE",
        };
        n.uuid = Some(o.uuid.clone());
        n.function = Some(inside.function);
        n.room = self.room(&o.uuid);
        n.listed = known;
        n.generation = self.attr(i, "Hw");
        n.serial = self.serials.get(&o.uuid).cloned().flatten();
        let live = self.status.get(&o.uuid);
        if let Some(e) = live {
            n.report(e);
            n.room = n.room.or(e.place.clone());
        }
        n.kind = (what.map(|w| w.0.to_string()))
            .or(live.map(|e| e.kind.clone()))
            .or(Some(typ.to_string()));
        n.children = self.below(i, inside, None);
        // an interface with nothing on it
        let empty = n.children.is_empty() && matches!(typ, "LoxTree" | "BACnetDevice" | "LanInt");
        if empty && !n.has_problem() {
            return Vec::new();
        }
        vec![n]
    }

    fn port(&self, i: usize, title: String, of: Of, part: Option<&str>) -> Node {
        let o = &self.objects[i];
        let typ = o.block_type.as_str();
        // the touch part of a Nano has an I1 of its own
        let title = part.map_or(title.clone(), |p| format!("{p} {title}"));
        let sub_type = self.attr(i, "SubType").and_then(|s| s.parse().ok());
        let mut n = Node::new(Level::Port, title);
        let function = function_of(typ, sub_type, &of, part.is_some());
        n.uuid = Some(o.uuid.clone());
        n.kind = Some(typ.to_string());
        n.connector = o.iname.clone();
        n.room = self.room(&o.uuid);
        n.output = is_output(typ);
        n.system = ABOUT_ITSELF.contains(&typ);
        let (logic, wires) = (self.logic, &self.wires);
        n.uses = reach(logic, wires, self.names, &o.uuid, n.output)
            .iter()
            .chain(
                (self.rules.iter())
                    .filter_map(|(rule, text)| text.contains(&o.uuid).then_some(rule)),
            )
            .map(|u| logic.block_ref(u, None))
            .collect();
        n.in_app = self.names.contains_key(&o.uuid);
        n.unused = !n.system && function.is_connector(n.output) && n.uses.is_empty() && !n.in_app;
        n.function = (!n.system).then_some(function);
        n
    }
}

fn version(firmware: &str) -> Vec<u32> {
    firmware
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

type Model = (String, Option<String>);

fn mark_older_firmware(nodes: &mut [Node]) {
    fn model_of(n: &Node) -> Option<(Model, Vec<u32>)> {
        // the Tree of an Intercom is another one than that of a Miniserver
        n.uuid
            .as_ref()
            .filter(|_| n.kind.as_deref() != Some("Tree"))?;
        let model = (n.kind.clone()?, n.generation.clone());
        Some((model, version(n.firmware.as_deref()?)))
    }
    fn mark(nodes: &mut [Node], newest: &HashMap<Model, Vec<u32>>) {
        for n in nodes {
            n.older_firmware =
                model_of(n).is_some_and(|(m, v)| newest.get(&m).is_some_and(|best| v < *best));
            mark(&mut n.children, newest);
        }
    }
    let mut newest: HashMap<Model, Vec<u32>> = HashMap::new();
    for n in nodes.iter() {
        n.walk(&mut |n| {
            if let Some((model, v)) = model_of(n) {
                let best = newest.entry(model).or_default();
                *best = v.max(std::mem::take(best));
            }
        });
    }
    mark(nodes, &newest);
}

// ── Other ways to look at it ──────────────────────────────────────────────────

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, clap::ValueEnum, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum By {
    /// How it is wired, as in Loxone Config
    #[default]
    Connection,
    Room,
    Function,
}

/// The heading for what has no room.
pub const NO_ROOM: &str = "No room";

/// The tree, or its devices by room or function. A device whose inputs and
/// outputs belong to several rooms or functions is in each of them.
pub fn grouped(tree: Vec<Node>, by: By) -> Vec<Node> {
    if by == By::Connection {
        return tree;
    }
    let mut devices = Vec::new();
    flatten(tree, &mut Vec::new(), &mut devices);
    // sorted: functions in their order, rooms by name, what has none last
    let mut groups: BTreeMap<(usize, String), Vec<Node>> = BTreeMap::new();
    for mut d in devices {
        let own = d.clone_bare();
        let key = |n: &Node| match by {
            By::Function => {
                let f = n.function.or(own.function).unwrap_or(Function::Other);
                (f as usize, f.label().to_string())
            }
            _ => match n.room.as_ref().or(own.room.as_ref()) {
                Some(r) => (0, r.clone()),
                None => (1, NO_ROOM.to_string()),
            },
        };
        if by == By::Function {
            d.children.retain(|p| !p.system);
        }
        let mut parts: BTreeMap<_, Node> = BTreeMap::from([(key(&own), own.clone_bare())]);
        for port in std::mem::take(&mut d.children) {
            let part = parts.entry(key(&port)).or_insert_with(|| own.clone_bare());
            part.children.push(port);
        }
        // a relay module that is only relays and inputs is no third thing
        let by_itself = own.function == Some(Function::Infrastructure);
        if by == By::Function && parts.len() > 1 && !by_itself {
            parts.retain(|_, n| !n.children.is_empty());
        }
        for (k, n) in parts {
            groups.entry(k).or_default().push(n);
        }
    }
    groups
        .into_iter()
        .map(|((_, title), mut children)| {
            children.sort_by_key(|n| n.title.to_lowercase());
            let mut g = Node::new(Level::Group, title);
            g.children = children;
            g
        })
        .collect()
}

impl Node {
    fn clone_bare(&self) -> Node {
        Node {
            children: Vec::new(),
            uses: self.uses.clone(),
            title: self.title.clone(),
            uuid: self.uuid.clone(),
            kind: self.kind.clone(),
            room: self.room.clone(),
            serial: self.serial.clone(),
            firmware: self.firmware.clone(),
            through: self.through.clone(),
            generation: self.generation.clone(),
            connector: self.connector.clone(),
            ..*self
        }
    }
}

/// Every device by itself, with its own inputs and outputs. Those right in a
/// group belong to the device around it, or to the group if there is none.
fn flatten(nodes: Vec<Node>, path: &mut Vec<String>, out: &mut Vec<Node>) {
    fn ports(nodes: &mut Vec<Node>, own: &mut Vec<Node>) {
        for mut n in std::mem::take(nodes) {
            match n.level {
                Level::Port => own.push(n),
                Level::Group => {
                    ports(&mut n.children, own);
                    if !n.children.is_empty() {
                        nodes.push(n);
                    }
                }
                Level::Device => nodes.push(n),
            }
        }
    }
    for mut n in nodes {
        let mut rest = std::mem::take(&mut n.children);
        let title = n.title.clone();
        if n.level == Level::Device {
            ports(&mut rest, &mut n.children);
            n.through = (!path.is_empty()).then(|| path.join(" › "));
            out.push(n);
        }
        // everything is in the Miniserver
        let named = !(path.is_empty() && out.len() == 1);
        if named {
            path.push(title);
        }
        flatten(rest, path, out);
        if named {
            path.pop();
        }
    }
}

// ── Filtering ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Words that all have to match a name, room, type, serial or function.
    /// What is in a match matches too.
    pub words: Vec<String>,
    pub functions: Vec<Function>,
    pub problems: bool,
    pub unused: bool,
    pub older_firmware: bool,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && !self.by_port() && !self.problems && !self.older_firmware
    }

    /// It picks inputs and outputs rather than devices
    pub fn by_port(&self) -> bool {
        self.unused || !self.functions.is_empty()
    }

    pub fn apply(&self, nodes: Vec<Node>) -> Vec<Node> {
        if self.is_empty() {
            return nodes;
        }
        self.keep(nodes, "", !self.problems && !self.older_firmware)
    }

    fn keep(&self, nodes: Vec<Node>, around: &str, in_problem: bool) -> Vec<Node> {
        nodes
            .into_iter()
            .filter_map(|mut n| {
                let text = format!("{around} {}", text_of(&n).to_lowercase());
                // the inputs and outputs of a device that matches
                let good = match n.level {
                    Level::Group => in_problem,
                    Level::Device => {
                        (!self.problems || n.has_problem())
                            && (!self.older_firmware || n.older_firmware)
                    }
                    Level::Port => in_problem,
                };
                n.children = self.keep(std::mem::take(&mut n.children), &text, good);
                let function = n.function.is_some_and(|f| self.functions.contains(&f));
                let port = n.level == Level::Port;
                let matches = good
                    && n.level != Level::Group
                    && self.words.iter().all(|w| text.contains(&w.to_lowercase()))
                    && (self.functions.is_empty() || function)
                    && (!self.unused || n.unused)
                    // a device is not one of the relays it has
                    && (port || !self.by_port() || (!self.unused && n.children.is_empty()));
                n.around = !matches;
                (matches || !n.children.is_empty()).then_some(n)
            })
            .collect()
    }
}

fn text_of(n: &Node) -> String {
    [
        Some(n.title.as_str()),
        n.kind.as_deref(),
        n.room.as_deref(),
        n.serial.as_deref(),
        n.connector.as_deref(),
        n.through.as_deref(),
        n.function.map(Function::label),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// Leave out what devices tell about themselves, unless it is used.
pub fn without_system(nodes: Vec<Node>) -> Vec<Node> {
    nodes
        .into_iter()
        .filter(|n| !n.system || !n.uses.is_empty())
        .map(|mut n| {
            n.children = without_system(n.children);
            n
        })
        .collect()
}

// ── Rows ──────────────────────────────────────────────────────────────────────

/// The device of a row, where its input or output can say something else.
#[derive(Debug, Clone, Default)]
pub struct Owner {
    pub uuid: Option<String>,
    pub function: Option<Function>,
    pub room: Option<String>,
}

/// A device, or an input or output, as a line of a table.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Row {
    pub device: String,
    /// The model
    pub model: String,
    /// What the device is connected to
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
    /// The input or output. None: the device itself, which has none to show
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    /// Its short name, `Q1`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<Function>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<HwStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    /// Something is meant to be wired to it, and nothing is
    pub unused: bool,
    #[serde(skip)]
    pub uses: Vec<BlockRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(skip)]
    pub owner: Owner,
}

/// The tree as a table: one row per input or output, and one for each device
/// without any. A filter leaves out devices that only hold others.
pub fn rows(tree: Vec<Node>) -> Vec<Row> {
    let mut devices = Vec::new();
    flatten(tree, &mut Vec::new(), &mut devices);
    let mut out = Vec::new();
    for d in devices {
        let row = Row {
            owner: Owner {
                uuid: d.uuid.clone(),
                function: d.function,
                room: d.room.clone(),
            },
            device: d.title,
            model: d.kind.unwrap_or_default(),
            through: d.through,
            port: None,
            connector: None,
            function: d.function,
            room: d.room,
            status: d.status,
            serial: d.serial,
            firmware: d.firmware,
            unused: false,
            uses: Vec::new(),
            uuid: d.uuid,
        };
        if d.children.is_empty() {
            if !d.around {
                out.push(row);
            }
            continue;
        }
        out.extend(d.children.into_iter().map(|p| Row {
            port: Some(p.title),
            connector: p.connector,
            function: p.function,
            room: p.room.or(row.room.clone()),
            unused: p.unused,
            uses: p.uses,
            uuid: p.uuid,
            ..row.clone()
        }));
    }
    out
}

/// How many devices and how many inputs and outputs of each function.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Totals {
    pub devices: usize,
    pub problems: usize,
    pub ports: BTreeMap<Function, usize>,
    pub unused: usize,
}

pub fn totals(nodes: &[Node]) -> Totals {
    let mut t = Totals::default();
    // in a room view one device can be there twice
    let mut seen = HashSet::new();
    for n in nodes {
        n.walk(&mut |n| match n.level {
            Level::Group => {}
            Level::Device => {
                let has_port = n.children.iter().any(|c| c.level != Level::Device);
                if n.around && !has_port {
                    return;
                }
                if n.uuid.as_ref().is_none_or(|u| seen.insert(u)) {
                    t.devices += 1;
                    t.problems += usize::from(n.has_problem());
                }
            }
            Level::Port => {
                if let Some(f) = n.function.filter(|_| !n.system) {
                    *t.ports.entry(f).or_default() += 1;
                }
                t.unused += usize::from(n.unused);
            }
        });
    }
    t
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A made-up house: a relay and an input in the Miniserver, a bridge with
    /// two Nano modules and two smoke detectors, and a touch panel.
    pub const PROGRAM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<ControlList Version="1">
<C Type="Document" V="175" U="doc" Title="T">
<C Type="Place" V="175" U="p0" Title="Not assigned" First="true"/>
<C Type="Place" V="175" U="p1" Title="Kitchen"/>
<C Type="Place" V="175" U="p2" Title="Hall"/>
<C Type="LoxLIVE" V="175" U="ms" Title="Home" Serial="504F94000001">
<C Type="ActorCaption" V="175" U="g1" Title="Digital outputs">
<C Type="Actor" V="175" U="q1" IName="Q1" Title="Door opener"><Co K="I" U="q1i"><In Input="orq"/></Co><IoData Pr="p2"/></C>
</C>
<C Type="DigitalInCaption" V="175" U="g2" Title="Digital inputs">
<C Type="DigitalIn" V="175" U="i1" IName="I1" Title="Bell"><Co K="Q" U="i1q"/></C>
</C>
<C Type="LoxTree" V="175" U="tree" Title="Tree" Serial="B0000001">
<C Type="LoxAIR" V="175" U="bridge" Title="Bridge" Serial="B0000003" SubType="32797">
<C Type="LoxAIRDevice" V="175" U="nano" Title="Nano A" SubType="7" Hw="2" IP="FE80000000000000524F94FFFE000001"><IoData Pr="p1"/>
<C Type="LoxAIRactor" V="175" U="r1" IName="AQ1" Title="Relay 1" SubType="8"><Co K="I" U="r1i"><In Input="orq"/></Co></C>
<C Type="LoxAIRactor" V="175" U="r2" IName="AQ2" Title="Relay 2" SubType="9"><Co K="I" U="r2i"/></C>
<C Type="LoxAIRsensor" V="175" U="s1" IName="I1" Title="Input 1" SubType="1"><Co K="Q" U="s1q"/></C>
<C Type="Online" V="175" U="on" Title="Online Nano"><Co K="Q" U="onq"/></C>
<C Type="LoxDeviceCaption" V="175" U="cap" Title="Touch">
<C Type="LoxAIRsensor" V="175" U="t1" IName="I1" Title="T1" SubType="1"><Co K="Q" U="t1q"/></C>
</C>
</C>
<C Type="LoxAIRDevice" V="175" U="nano2" Title="Nano B" SubType="7" Hw="2" IP="FE80000000000000524F94FFFE000002"/>
<C Type="LoxAIRDevice" V="175" U="smoke1" Title="Smoke 1" SubType="19" IP="FE80000000000000524F94FFFE000003"/>
<C Type="LoxAIRDevice" V="175" U="smoke2" Title="Smoke 2" SubType="19" Hw="2" IP="FE80000000000000524F94FFFE000004"/>
</C>
<C Type="TreeDevice" V="175" U="touch" Title="Panel" SubType="32799" Serial="B0000002"><IoData Pr="p0"/>
<C Type="TreeActor" V="175" U="disp" IName="Q1" Title="Display" SubType="9"><Co K="I" U="dispi"/></C>
</C>
</C>
<C Type="Program" V="175" U="prog" Title="Program"><C Type="Page" V="175" U="page" Title="Page">
<C Type="Or" V="175" U="or" Title="Open"><Co K="Q" U="orq"/></C>
</C></C>
</C>
</C>
</ControlList>
"#;

    const STATUS: &str = r#"<Status><Miniserver Name="Home" MAC="504F94000001" Version="17.3.12.11" Offline="false">
<TreeBranch Name="Tree" Serial="B0000001"><TreeDevice Name="Bridge" Serial="B0000003" Version="17.3.9.11" Online="true">
<AirDevice Type="Nano IO Air" Name="Nano A" Serial="50:4F:94:FF:FE:00:00:01" Version="16.1.10.17" Online="false"/>
<AirDevice Type="Nano IO Air" Name="Nano B" Serial="50:4F:94:FF:FE:00:00:02" Version="17.1.5.7" Online="true"/>
<AirDevice Type="Smoke" Name="Smoke 1" Serial="50:4F:94:FF:FE:00:00:03" Version="10.0.0.1" Online="true"/>
<AirDevice Type="Smoke" Name="Smoke 2" Serial="50:4F:94:FF:FE:00:00:04" Version="17.0.0.1" Online="true"/>
</TreeDevice><TreeDevice Name="Panel" Serial="B0000002" Version="17.1.1.1" Online="true"/>
<TreeDevice Name="Extra" Place="Hall" Serial="B0000009" Online="true"/></TreeBranch></Miniserver></Status>"#;

    pub fn house() -> Vec<Node> {
        let doc = LoxoneDoc::parse(PROGRAM.as_bytes()).unwrap();
        let live = hardware::parse_status(STATUS);
        tree(&doc, Some(&live), &Names::new()).unwrap()
    }

    fn find<'a>(nodes: &'a [Node], title: &str) -> &'a Node {
        let mut found = None;
        for n in nodes {
            n.walk(&mut |n| {
                if n.title == title {
                    found = found.or(Some(n));
                }
            });
        }
        found.unwrap_or_else(|| panic!("no {title}"))
    }

    fn titles(nodes: &[Node]) -> Vec<&str> {
        nodes.iter().map(|n| n.title.as_str()).collect()
    }

    #[test]
    fn devices_are_in_what_they_are_connected_to() {
        let t = house();
        assert_eq!(titles(&t), ["Home", "Not in the program"]);
        assert_eq!(
            titles(&t[0].children),
            ["Digital outputs", "Digital inputs", "Tree"]
        );
        let bridge = find(&t, "Bridge");
        assert_eq!(bridge.kind.as_deref(), Some("Air Bridge"));
        assert_eq!(
            titles(&bridge.children),
            ["Nano A", "Nano B", "Smoke 1", "Smoke 2"]
        );
        assert_eq!(titles(&t[1].children), ["Extra"]);
    }

    #[test]
    fn an_output_is_a_relay_only_where_there_are_relays() {
        let t = house();
        let function = |title| find(&t, title).function;
        assert_eq!(function("Door opener"), Some(Function::Relay));
        assert_eq!(function("Relay 1"), Some(Function::Relay));
        assert_eq!(function("Input 1"), Some(Function::Input));
        assert_eq!(function("Touch T1"), Some(Function::Key));
        assert_eq!(function("Display"), Some(Function::Key));
        assert_eq!(function("Online Nano"), None);
    }

    #[test]
    fn knows_what_is_wired() {
        let t = house();
        let used = find(&t, "Relay 1");
        assert_eq!(used.uses[0].title, "Open");
        assert!(!used.unused);
        assert!(find(&t, "Relay 2").unused);
        assert!(find(&t, "Bell").unused);
        assert!(!find(&t, "Display").unused, "a display is no connector");
        assert!(!find(&t, "Online Nano").unused);
    }

    #[test]
    fn what_the_app_shows_is_in_use() {
        let doc = LoxoneDoc::parse(PROGRAM.as_bytes()).unwrap();
        let names = Names::from([("r2".to_string(), "Lamp".to_string())]);
        let t = tree(&doc, None, &names).unwrap();
        let relay = find(&t, "Relay 2");
        assert!(relay.in_app && !relay.unused);
    }

    #[test]
    fn compares_firmware_within_a_generation() {
        let t = house();
        assert!(find(&t, "Nano A").older_firmware);
        assert!(!find(&t, "Nano B").older_firmware);
        assert!(!find(&t, "Smoke 1").older_firmware, "another hardware");
    }

    #[test]
    fn works_without_the_miniserver() {
        let doc = LoxoneDoc::parse(PROGRAM.as_bytes()).unwrap();
        let t = tree(&doc, None, &Names::new()).unwrap();
        assert_eq!(titles(&t), ["Home"]);
        assert_eq!(find(&t, "Nano A").status, None);
        assert_eq!(totals(&t).problems, 0);
    }

    #[test]
    fn groups_by_room_with_the_rest_last() {
        let t = grouped(house(), By::Room);
        assert_eq!(titles(&t), ["Hall", "Kitchen", NO_ROOM]);
        // the door opener is in the hall, the Miniserver in no room
        assert_eq!(titles(&t[0].children), ["Extra", "Home"]);
        assert_eq!(titles(&t[0].children[1].children), ["Door opener"]);
        assert_eq!(t[1].children[0].through.as_deref(), Some("Tree › Bridge"));
        assert!(titles(&t[2].children).contains(&"Panel"));
    }

    #[test]
    fn groups_by_function_without_what_devices_tell_about_themselves() {
        let t = grouped(house(), By::Function);
        assert_eq!(t[0].title, Function::Relay.label());
        assert_eq!(titles(&t[0].children), ["Home", "Nano A", "Nano B"]);
        assert_eq!(titles(&t[0].children[1].children), ["Relay 1", "Relay 2"]);
    }

    #[test]
    fn every_grouping_has_the_same_relays() {
        let relays = Filter {
            functions: vec![Function::Relay],
            ..Filter::default()
        };
        for by in [By::Connection, By::Room, By::Function] {
            let t = relays.apply(grouped(house(), by));
            let n = totals(&t);
            assert_eq!(n.ports.values().sum::<usize>(), 3, "{by:?}");
            assert_eq!(n.unused, 1, "{by:?}");
        }
    }

    #[test]
    fn filters() {
        let only = |f: Filter| rows(f.apply(without_system(house())));
        let words = |w: &str| Filter {
            words: w.split(' ').map(String::from).collect(),
            ..Filter::default()
        };
        let ports = |r: Vec<Row>| -> Vec<String> {
            r.into_iter().map(|r| r.port.unwrap_or(r.device)).collect()
        };
        assert_eq!(ports(only(words("kitchen relay 2"))), ["Relay 2"]);
        assert!(only(words("nothing")).is_empty());
        let unused = Filter {
            unused: true,
            ..Filter::default()
        };
        assert_eq!(
            ports(only(unused)),
            ["Bell", "Relay 2", "Input 1", "Touch T1"]
        );
        let problems = Filter {
            problems: true,
            ..Filter::default()
        };
        let devices: std::collections::BTreeSet<String> =
            only(problems).into_iter().map(|r| r.device).collect();
        assert_eq!(devices.into_iter().collect::<Vec<_>>(), ["Extra", "Nano A"]);
    }
}
