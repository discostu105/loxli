//! Port-direction knowledge.
//!
//! Two sources, kept deliberately separate:
//!
//! 1. A small **builtin table** of block types the Lox Logic compiler may mint.
//!    Every entry has been verified against real Miniserver configs and/or
//!    agrees across the existing connector databases (lox-cli's map and
//!    lox-sim's signatures — which contradict each other for many other
//!    types; that is exactly why this table only contains verified entries).
//!    The list order is the connector-index order used in port UUIDs.
//!
//! 2. **Evidence-based inference** ([`observe`]) over real configs: which
//!    keys occur per type, at which connector index, whether they carry
//!    incoming wires (input), are referenced as a wire source (output), or
//!    hold `Def=` values (parameter). This is the seed for a consolidated
//!    connector database — every imported real config is a test case.

use crate::doc::{LoxoneDoc, ports};
use crate::uuid::LoxUuid;
use crate::xml::Element;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PortDir {
    Input,
    Output,
    Param,
    /// A bidirectional API connector: accepts wires in *and* serves as a
    /// wire source. Direct evidence on `AutoJalousie.OutputAPI`: one large
    /// real config wires into it on 4 instances and from it on 12, and the
    /// other real configs show 12 sink and 36 source uses. Never carries `Def=`.
    Api,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortSpec {
    /// The connector key, as the config stores it (`K="InputTrigger"`).
    pub key: &'static str,
    /// The name source writes (`Trigger`): [`crate::port_names`].
    pub name: &'static str,
    pub dir: PortDir,
    /// The block version (`V=`) that brought the connector, 0 for one every
    /// verified version has. Loxone Config 17.3 (179) gave the `Intercom`
    /// its `Vol` and the `EFM` three connectors.
    pub since: u16,
}

impl PortSpec {
    /// A connector that block version `version` brought.
    const fn since(self, version: u16) -> PortSpec {
        PortSpec {
            since: version,
            ..self
        }
    }

    /// Whether a block at `version` (`V=`) has the connector. A version
    /// that is no number has only the connectors every version has.
    pub fn in_version(&self, version: &str) -> bool {
        self.since == 0 || version.parse::<u16>().is_ok_and(|v| v >= self.since)
    }
}

const fn p(key: &'static str, dir: PortDir) -> PortSpec {
    PortSpec {
        key,
        name: key,
        dir,
        since: 0,
    }
}

use PortDir::{Api, Input, Output, Param};

// Verified live: Or{I1,I2,Q} at indexes 0,1,2 (And shares the shape).
const GATE: &[PortSpec] = &[p("I1", Input), p("I2", Input), p("Q", Output)];
// Verified live: Not{I,Q}.
const NOT: &[PortSpec] = &[p("I", Input), p("Q", Output)];
// Verified live: Equal{Input1,Input2,Q}; the whole comparator family
// (NotEqual, Greater, GreaterEqual, Less, LessEqual) shares the shape in
// both legacy connector databases.
const CMP: &[PortSpec] = &[p("Input1", Input), p("Input2", Input), p("Q", Output)];

// The entries below were admitted by the 2026-08-24 corpus consolidation
// run (6 real configs, evidence + legacy-db agreement — see
// docs/connector-db.md for the per-port rationale, including the inert-flag
// rule that classifies never-wired `Remanence` as Input).
const FORMULA: &[PortSpec] = &[
    p("Input1", Input),
    p("Input2", Input),
    p("Input3", Input),
    p("Input4", Input),
    p("AQ", Output),
    p("TQ", Output),
];
const MONOFLOP: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("Time", Param),
    p("Q", Output),
];
const PULSE_GEN: &[PortSpec] = &[
    p("InputEnable", Input),
    p("InputInvert", Input),
    p("Remanence", Input),
    p("TimeHigh", Param),
    p("TimeLow", Param),
    p("Q", Output),
];
const THRESHOLD: &[PortSpec] = &[
    p("Input", Input),
    p("Remanence", Input),
    p("On", Param),
    p("Off", Param),
    p("PulseTime", Param),
    p("Q", Output),
    p("RisingEdge", Output),
    p("FallingEdge", Output),
];

// Admitted 2026-08-25 after the mint-oracle run (docs/oracle-sessions.md):
// real-instance evidence (7×/5×/8× in one config, zero index conflicts),
// legacy-db agreement on every overlapping port, and a minted minimal
// instance of each surviving a Loxone Config open+save. These blocks
// carry visualization children (`<IoData>`; PushButton also `<PSD>`,
// Memory also `<Display>` and `Tp=`) that the GUI adds on save — the
// compiler never authors them, but carries them forward verbatim on
// rebuilds and adoption accepts them (GUI-owned residue).
const MEMORY: &[PortSpec] = &[p("Input", Input), p("AQ", Output), p("Q", Output)];
const PUSH_BUTTON: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("On", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Q", Output),
    p("Qon", Output),
    p("Qoff", Output),
    // Bidirectionally evidenced by the 2026-08-25 web corpus (2 sink /
    // 2 source wires) — the counterexample that evicted the original
    // Output classification.
    p("OutputAPI", Api),
];
const PBUTTON_T: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Time", Param),
    p("Q", Output),
    // Inert across the whole corpus (20 occurrences, no wire, no Def,
    // absent from both legacy dbs) → Input by the inert-flag rule. The name
    // alone does not make it an Output (docs/connector-db.md).
    p("OutputAPI", Input),
];

// Admitted 2026-08-25 from the strongest evidence base yet: 78 corpus
// occurrences (16 in the house config with an identical 49-key element
// order — the corpus-wide index conflicts come from older-generation
// configs and from connectors added later by schema migration, whose
// UUIDs reuse index bytes). Directions: EndUp/EndDown corpus-sink ×70;
// the 18 params carry Def= on every instance and both legacy dbs agree;
// the 9 Output*/TargetPos outputs agree across both legacy dbs with zero
// corpus contradiction; OutputAPI is bidirectionally evidenced (see
// [`PortDir::Api`]); the remaining never-touched keys classify Input by
// the inert-flag rule (docs/connector-db.md).
const AUTO_JALOUSIE: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("InputTriggerUp", Input),
    p("InputTriggerDown", Input),
    p("EndUp", Input),
    p("EndDown", Input),
    p("Shade", Input),
    p("AutoShade", Input),
    p("EnAutoShade", Input),
    p("ReactAutoShade", Input),
    p("Safety", Input),
    p("Window", Input),
    p("Stop", Input),
    p("ManualPosition", Input),
    p("ManualLamelle", Input),
    p("Gesture", Input),
    p("InputDisable", Input),
    p("Type", Input),
    p("Dir", Param),
    p("TimeEnd", Param),
    p("TimeEndDown", Param),
    p("SO", Input),
    p("WP", Input),
    p("AutoShadeEnd", Param),
    p("AutMode", Param),
    p("MinPulse", Param),
    p("DblClk", Param),
    p("DirTol", Param),
    p("DirTol2", Param),
    p("AutoShadeTime", Param),
    p("SRoff", Param),
    p("SSoff", Param),
    p("Width", Param),
    p("Space", Param),
    p("Rdd", Input),
    p("TimeBlock", Param),
    p("TurnOffset", Param),
    p("Deadtime", Input),
    p("MinMove", Param),
    p("Back", Param),
    p("OutputUp", Output),
    p("OutputDown", Output),
    p("OutputPos", Output),
    p("OutputLPos", Output),
    p("OutputAutoShade", Output),
    p("OutputSafety", Output),
    p("OutputLock", Output),
    p("OutputCombined", Output),
    p("TargetPos", Output),
    p("OutputAPI", Api),
];

// Admitted 2026-08-25 from the web-grown corpus (149 configs — official
// Loxone samples, LoxWiki attachments, GitHub projects; see
// docs/connector-db.md). PulseAt: 16 modern instances (V254–V273,
// including the house) share this exact element order; Q corpus-source
// ×23, Time carries Def on every instance with connector-map agreeing
// P, the rest are inert-flag Inputs.
const PULSE_AT: &[PortSpec] = &[
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Time", Param),
    p("Q", Output),
    p("OutputAPI", Input),
];
// DayTimer: 13 modern instances. The element order is the V259+ one —
// the V259 schema migration MOVED `PulseTime` from position 6 to 3
// while keeping its port UUID (index byte 06 at element position 3 in
// the house), the strongest confirmation yet that element order, not
// the UUID index byte, is canonical. Directions: InputTrigger/Reset
// corpus-sink; AQ/Qon/Qoff corpus-source; AQm/AQmt both legacy dbs
// Output with zero corpus contradiction; Manual/Mode/PulseTime
// connector-map Param (sim agrees input-like); RtD/Remanence/OutputAPI
// inert-flag Inputs. GUI-authored schedule entries (`<Entry>`) are
// GUI-owned residue, carried forward verbatim.
const DAY_TIMER: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("RtD", Input),
    p("PulseTime", Param),
    p("Remanence", Input),
    p("Manual", Param),
    p("Mode", Param),
    p("AQ", Output),
    p("Qon", Output),
    p("Qoff", Output),
    p("AQm", Output),
    p("AQmt", Output),
    p("OutputAPI", Input),
];

// The 2026-08-25 admission batch (analysis rerun over the 145-file corpus
// plus the post-push house download; per-type rationale in
// docs/connector-db.md). Shared pattern: the house's Config-17 (V273)
// element order is canonical and uniform across every house instance;
// corpus variants are older generations whose divergence is explained by
// schema migration (appended/inserted keys, one param reorder), exactly
// the AutoJalousie/DayTimer story. Zero direction conflicts anywhere.

// LightController2: the largest admitted type — 75 connectors, 23 house
// instances with an identical element order (V259's 71-key order plus
// I5–I8 inserted; V227–254 additionally reordered params). 86 corpus
// occurrences. Directions: 17 corpus-sink inputs (Sel1 ×47, Brightness
// ×19, Move ×15 …); 16 Def=-on-every-instance params plus 5 more agreed
// P by connector-map with zero corpus contradiction; AQ1–AQ20 and
// Scene/OutputReset/OutputResetAll connector-map O (AQ1–AQ5 also
// corpus-source, ×131 on AQ1); `MoveOn` carries Def everywhere but has a
// sink wire — wire evidence precedes, and Input still admits the Def.
// `OutputAPI` is Api: six V161 instances in one config are API-linked. Each
// has a wire from `OutputAPI` into an "API Connector" OutputRef's `AI`,
// plus the GUI's hidden reverse wire into `OutputAPI` (as on PushButton).
const LIGHT_CONTROLLER2: &[PortSpec] = &[
    p("I1", Input),
    p("I2", Input),
    p("I3", Input),
    p("I4", Input),
    p("I5", Input),
    p("I6", Input),
    p("I7", Input),
    p("I8", Input),
    p("InputTriggerUp", Input),
    p("InputTriggerDown", Input),
    p("Select", Input),
    p("Reset", Input),
    p("Sel1", Input),
    p("Sel2", Input),
    p("Sel3", Input),
    p("Sel4", Input),
    p("Sel5", Input),
    p("Sel6", Input),
    p("Sel7", Input),
    p("Sel8", Input),
    p("EnMove", Input),
    p("Move", Input),
    p("On", Input),
    p("Alarm", Input),
    p("AlarmClock", Input),
    p("Brightness", Input),
    p("InputDisable", Input),
    p("Presence", Input),
    p("RtD", Input),
    p("MasterBr", Input),
    p("BrightnessLimit", Param),
    p("Remanence", Input),
    p("MoveOn", Input),
    p("MoveIgnore", Param),
    p("Step", Param),
    p("Steptime", Param),
    p("Min", Param),
    p("Max", Param),
    p("Wrap", Param),
    p("NoLast", Param),
    p("MoveScene", Param),
    p("MaxP", Param),
    p("MoveTimeout", Param),
    p("RGBalt", Param),
    p("SceneMixTime", Param),
    p("FadingTime", Param),
    p("AlarmClockPeriod", Param),
    p("DayMinTemp", Param),
    p("DayMaxTemp", Param),
    p("AlarmPeriod", Param),
    p("AlarmBrightness", Param),
    p("AQ1", Output),
    p("AQ2", Output),
    p("AQ3", Output),
    p("AQ4", Output),
    p("AQ5", Output),
    p("AQ6", Output),
    p("AQ7", Output),
    p("AQ8", Output),
    p("AQ9", Output),
    p("AQ10", Output),
    p("AQ11", Output),
    p("AQ12", Output),
    p("AQ13", Output),
    p("AQ14", Output),
    p("AQ15", Output),
    p("AQ16", Output),
    p("AQ17", Output),
    p("AQ18", Output),
    p("AQ19", Output),
    p("AQ20", Output),
    p("Scene", Output),
    p("OutputReset", Output),
    p("OutputResetAll", Output),
    p("OutputAPI", Api),
];

// Switch2Button: 49 corpus occurrences; the modern (V273 house, ×5 per
// generation) order appends OutputAPI to the V74–162 shape and swaps
// On/Reset relative to it. InputTrigger corpus-sink on every instance;
// Time carries Def everywhere; Q/Qon/Qoff corpus-source (×16/×33/×15);
// On/Reset/InputDisable/OutputAPI inert-flag Inputs.
const SWITCH2_BUTTON: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("On", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Time", Param),
    p("Q", Output),
    p("Qon", Output),
    p("Qoff", Output),
    p("OutputAPI", Input),
];

// CentralShade: 11 occurrences (3 modern house instances; the V254 corpus
// pair lacks the appended OutOpen/OutClose). EndUp/EndDown/AutoShade/
// Safety/Gesture corpus-sink; every other classic input agreed I by
// connector-map with zero contradiction; OutputAPI connector-map O, zero
// contradiction. OutOpen/OutClose had no wire evidence and were admitted
// as inert-flag Input; Loxone's documentation lists them as outputs, and
// oracle session 17 confirmed it: wires drawn *from* both survive a
// Loxone Config 17.2 save unchanged → Output (2026-10-29).
const CENTRAL_SHADE: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("InputTriggerUp", Input),
    p("InputTriggerDown", Input),
    p("EndUp", Input),
    p("EndDown", Input),
    p("Shade", Input),
    p("AutoShade", Input),
    p("EnAutoShade", Input),
    p("ReactAutoShade", Input),
    p("Safety", Input),
    p("Stop", Input),
    p("ManualPosition", Input),
    p("ManualLamelle", Input),
    p("Gesture", Input),
    p("InputDisable", Input),
    p("OutOpen", Output),
    p("OutClose", Output),
    p("OutputAPI", Output),
];

// CentralLight: 9 occurrences (2 modern house instances; V254–259 corpus
// trio lacks the appended OutActive). Reset/On/Alarm corpus-sink; the
// rest connector-map I with zero contradiction; OutputAPI connector-map
// O. OutActive: inert-flag Input at admission; documented as output, and
// a wire drawn from it survives the save (oracle session 17) → Output.
const CENTRAL_LIGHT: &[PortSpec] = &[
    p("I1", Input),
    p("I2", Input),
    p("I3", Input),
    p("I4", Input),
    p("InputTriggerUp", Input),
    p("InputTriggerDown", Input),
    p("Select", Input),
    p("Reset", Input),
    p("Sel1", Input),
    p("Sel2", Input),
    p("Sel3", Input),
    p("Sel4", Input),
    p("Sel5", Input),
    p("Sel6", Input),
    p("Sel7", Input),
    p("Sel8", Input),
    p("EnMove", Input),
    p("On", Input),
    p("Alarm", Input),
    p("AlarmClock", Input),
    p("InputDisable", Input),
    p("RtD", Input),
    p("OutActive", Output),
    p("OutputAPI", Output),
];

// Code16: the most stable shape in the whole corpus — ONE identical
// 34-key element order across V99–V273 (12 instances, 8 files, house
// included). AI1–AI13 corpus-sink; TQ1/AQ1–AQ13/TeQ connector-map O
// (most also corpus-source); TI1–TI3 connector-map I; Remanence
// inert-flag Input.
const CODE16: &[PortSpec] = &[
    p("TI1", Input),
    p("TI2", Input),
    p("TI3", Input),
    p("AI1", Input),
    p("AI2", Input),
    p("AI3", Input),
    p("AI4", Input),
    p("AI5", Input),
    p("AI6", Input),
    p("AI7", Input),
    p("AI8", Input),
    p("AI9", Input),
    p("AI10", Input),
    p("AI11", Input),
    p("AI12", Input),
    p("AI13", Input),
    p("Remanence", Input),
    p("TQ1", Output),
    p("TQ2", Output),
    p("TQ3", Output),
    p("AQ1", Output),
    p("AQ2", Output),
    p("AQ3", Output),
    p("AQ4", Output),
    p("AQ5", Output),
    p("AQ6", Output),
    p("AQ7", Output),
    p("AQ8", Output),
    p("AQ9", Output),
    p("AQ10", Output),
    p("AQ11", Output),
    p("AQ12", Output),
    p("AQ13", Output),
    p("TeQ", Output),
];

// The timer/edge/state batch (2026-10-29), prioritized by demand: the
// block types an agent most often needs for everyday automations
// (lox-cli's 473-case eval set, counted by required block type) that the
// table could not mint yet. Shapes and directions from the 145-file web
// corpus plus the house config; per-type rationale in
// docs/connector-db.md. The corpus holds no Config-17 instance of most of
// them, so the save oracle (sessions 16/17, Loxone Config 17.2) decided
// each descriptor: every set below saves with identical connector keys,
// order and UUIDs. StairwayLS is the one the GUI rewrote from the corpus
// order (V151: Reset before On, no OutputAPI) — its table is the order
// the save writes, OutputAPI included (a wire drawn from it survives).
// Directions by corpus wires (sink/source counts), else inert-flag Input;
// Def-only ports without wire evidence are Param.
const ON_PULSE_DELAY: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("Delay", Input),
    p("Time", Input),
    p("Q", Output),
];
const OFF_DELAY: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("Time", Param),
    p("Q", Output),
];
const STAIRWAY_LS: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("On", Param),
    p("Reset", Input),
    p("InputDisable", Input),
    p("TimeHigh", Input),
    p("TimeWarn", Param),
    p("Remanence", Param),
    p("WarnTime", Param),
    p("Q", Output),
    p("OutputAPI", Output),
];
const EDGE_DETECTION: &[PortSpec] = &[
    p("Input", Input),
    p("PulseTime", Param),
    p("Edge", Output),
    p("RisingEdge", Output),
    p("FallingEdge", Output),
];
const ANALOG_MULTIPLEXER2: &[PortSpec] = &[
    p("Select", Input),
    p("Input1", Input),
    p("Input2", Input),
    p("InputDisable", Input),
    p("AQ", Output),
];
const SR_FLIP_FLOP: &[PortSpec] = &[
    p("InputS", Input),
    p("InputTrigger", Input),
    p("InputR", Input),
    p("Remanence", Input),
    p("Q", Output),
];
const STATE: &[PortSpec] = &[
    p("I1", Input),
    p("I2", Input),
    p("I3", Input),
    p("I4", Input),
    p("I5", Input),
    p("I6", Input),
    p("I7", Input),
    p("I8", Input),
    p("TQ", Output),
    p("AQ", Output),
    p("OutputAPI", Input),
];

// The simple-logic batch (#316): the most frequent page blocks of the
// public corpus that Lox Logic could not create. Shapes from the corpus
// (every instance of a type has one connector order); the corpus holds
// them only in pre-17 generations, so a Loxone Config 17.2 save of a
// minted instance decided each descriptor (oracle-sessions.md, sessions
// 38–39). Directions by corpus wires, else agreement of the legacy dbs
// with zero corpus contradiction, else the inert-flag rule; Def-only
// ports without wire evidence are Param (docs/connector-db.md).
const STATE_V: &[PortSpec] = &[p("I", Input), p("AQ", Output)];
const WIPING_RELAY: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Remanence", Input),
    p("TimeOn", Input),
    p("Q", Output),
];
const ARITH2: &[PortSpec] = &[p("Input1", Input), p("Input2", Input), p("AQ", Output)];
const AVG: &[PortSpec] = &[
    p("Input", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("Time", Param),
    p("Max", Input),
    p("AQ", Output),
];
const INT: &[PortSpec] = &[p("Input", Input), p("Mode", Input), p("AQ", Output)];
const UP_DOWN_COUNTER: &[PortSpec] = &[
    p("Trigger", Input),
    p("InputDir", Input),
    p("Reset", Input),
    p("OnValue", Input),
    p("OffValue", Input),
    p("Remanence", Param),
    p("StartValue", Input),
    p("Q", Output),
    p("AQ", Output),
];
const HOUR_COUNTER: &[PortSpec] = &[
    p("InputEnable", Input),
    p("Reset", Input),
    p("InputResetAll", Input),
    p("Unit", Param),
    p("Maintenance", Input),
    p("Q", Output),
    p("AQ", Output),
    p("AQl", Output),
    p("AQr", Output),
    p("AQs", Input),
    p("OutputAPI", Input),
];
const COUNTER: &[PortSpec] = &[
    p("Trigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("EndValue", Input),
    p("Mode", Input),
    p("Q", Output),
    p("AQ", Output),
];
const PULSE_BY: &[PortSpec] = &[p("Text", Input), p("Time", Param), p("Pulse", Output)];
const A_MEMORY: &[PortSpec] = &[
    p("Input", Input),
    p("Trigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("AQ", Output),
];

// The remaining simple logic blocks. Shapes are Loxone Config 17.3 saves of
// blocks placed without connectors (oracle session 101). Directions by corpus
// wires, else agreement of the legacy dbs without a corpus contradiction,
// else the inert-flag rule; the canvas shows every one of them on the side
// its direction gives (docs/connector-db.md).
const ARITH4: &[PortSpec] = &[
    p("Input1", Input),
    p("Input2", Input),
    p("Input3", Input),
    p("Input4", Input),
    p("AQ", Output),
];
const MINMAX: &[PortSpec] = &[
    p("Reset", Input),
    p("Input1", Input),
    p("Input2", Input),
    p("Input3", Input),
    p("Input4", Input),
    p("AQmin", Output),
    p("AQmax", Output),
];
const TIME_MINMAX: &[PortSpec] = &[
    p("Input", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("AQmin", Output),
    p("AQmax", Output),
];
const ON_OFF_DELAY: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("TimeOn", Param),
    p("TimeOff", Param),
    p("Q", Output),
];
const ANALOG_SCALER: &[PortSpec] = &[
    p("Input", Input),
    p("Src1", Param),
    p("Dst1", Param),
    p("Src2", Param),
    p("Dst2", Param),
    p("AQ", Output),
];
const ANALOG_STEPPER: &[PortSpec] = &[
    p("Trigger", Input),
    p("Reset", Input),
    p("Dir", Param),
    p("Step", Param),
    p("Max", Param),
    p("Remanence", Input),
    p("AQ", Output),
];
const LONG_CLICK: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("Max", Input),
    p("Remanence", Input),
    p("Time", Input),
    p("V1", Param),
    p("V2", Param),
    p("V3", Param),
    p("V4", Param),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("AQ", Output),
];
const MULTI_CLICK: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("Max", Param),
    p("Time", Input),
    p("V1", Param),
    p("V2", Param),
    p("V3", Param),
    p("V4", Param),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("AQ", Output),
];
const HEATCURVE: &[PortSpec] = &[
    p("Input", Input),
    p("Outer", Input),
    p("InputDisable", Input),
    p("Min", Param),
    p("Max", Param),
    p("Transconductance", Param),
    p("Translate", Param),
    p("AQ", Output),
    p("Qe", Output),
];
const RADIO: &[PortSpec] = &[
    p("InputTrigger 1", Input),
    p("InputTrigger 2", Input),
    p("InputTrigger 3", Input),
    p("InputTrigger 4", Input),
    p("InputTrigger 5", Input),
    p("InputTrigger 6", Input),
    p("InputTrigger 7", Input),
    p("InputTrigger 8", Input),
    p("InputTriggerP", Input),
    p("InputTriggerM", Input),
    p("InputSel", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Max", Param),
    p("Mode", Param),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("Q7", Output),
    p("Q8", Output),
    p("AQ", Output),
    p("OutputAPI", Input),
];
const RADIO2: &[PortSpec] = &[
    p("InputTrigger 1", Input),
    p("InputTrigger 2", Input),
    p("InputTrigger 3", Input),
    p("InputTrigger 4", Input),
    p("InputTrigger 5", Input),
    p("InputTrigger 6", Input),
    p("InputTrigger 7", Input),
    p("InputTrigger 8", Input),
    p("InputTrigger 9", Input),
    p("InputTrigger 10", Input),
    p("InputTrigger 11", Input),
    p("InputTrigger 12", Input),
    p("InputTrigger 13", Input),
    p("InputTrigger 14", Input),
    p("InputTrigger 15", Input),
    p("InputTrigger 16", Input),
    p("InputTriggerP", Input),
    p("InputTriggerM", Input),
    p("InputSel", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Max", Param),
    p("Mode", Param),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("Q7", Output),
    p("Q8", Output),
    p("Q9", Output),
    p("Q10", Output),
    p("Q11", Output),
    p("Q12", Output),
    p("Q13", Output),
    p("Q14", Output),
    p("Q15", Output),
    p("Q16", Output),
    p("AQ", Output),
    p("OutputAPI", Input),
];
const PUSH_DIMMER: &[PortSpec] = &[
    p("InputTrigger 1", Input),
    p("InputTriggerP", Input),
    p("InputTriggerM", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Pos", Input),
    p("Min", Param),
    p("Max", Param),
    p("Remanence", Input),
    p("Switchtime", Param),
    p("Step", Param),
    p("Steptime", Param),
    p("Wrap", Param),
    p("NoLast", Param),
    p("AQ", Output),
    p("Q", Output),
    p("OutputAPI", Input),
];

// The house-control batch: eight logic types a large real config used
// but Lox Logic could only reference. Connector set and order are
// the Config 17.2 (V178) descriptor as the house's GUI-saved instances
// carry it — Loxone Config writes every descriptor connector, and
// the corpus holds them in older generations only. Directions, per key
// (docs/connector-db.md, "The house-control batch"): corpus wires where
// they exist, else agreement of lox-cli's connector map with Loxone's
// documentation (zero corpus contradiction), else the inert-flag rule —
// a key that is never wired and never carries Def= anywhere is an Input
// (wiring *from* it is refused until evidence says otherwise). The save
// oracle cannot decide a direction: Config 17.2 keeps a wire sourced
// from an input and a wire into an output alike (session 25).
const HEAT_I_ROOM_CONTROLLER2: &[PortSpec] = &[
    p("AMode", Input),
    p("Input", Input),
    p("Temp", Input),
    p("Window", Input),
    p("Comfort", Input),
    p("Save", Input),
    p("Save2", Input),
    p("Move", Input),
    p("Reset", Input),
    p("DisMv", Input),
    p("RtD", Input),
    p("TempO", Input),
    p("InCo2", Input),
    p("InHumid", Input),
    p("inFan", Input),
    p("inAirDir", Input),
    p("TComfort", Param),
    p("TComfortC", Param),
    p("TComfortHC", Param),
    p("TDiff", Param),
    p("TShadeHeat", Param),
    p("TShadeCool", Param),
    p("TSaveL", Param),
    p("TSaveU", Param),
    p("TSave", Param),
    p("TDeepSleep", Param),
    p("TMax", Param),
    p("TimeMove", Param),
    p("TimeC", Param),
    p("TimeS", Param),
    p("TimeMv", Param),
    p("THCelvin", Param),
    p("TCCelvin", Param),
    p("TPWM", Param),
    p("TWin", Param),
    p("TExcess", Param),
    p("AQh", Output),
    p("AQc", Output),
    p("AQhc", Output),
    p("AQh1", Output),
    p("AQc1", Output),
    p("AQhc1", Output),
    p("AQh2", Output),
    p("AQc2", Output),
    p("AQhc2", Output),
    p("AQh3", Output),
    p("AQc3", Output),
    p("AQhc3", Output),
    p("Qs", Output),
    p("AQs", Output),
    p("Qe", Output),
    p("Qa", Output),
    p("AQt", Output),
    p("AQhm", Output),
    p("AQtm", Output),
    p("Qb", Output),
    p("OutputAPI", Input),
];
const IRRIGATION: &[PortSpec] = &[
    p("A", Input),
    p("AIv", Input),
    p("Rf", Input),
    p("Ra", Input),
    p("Reset", Input),
    p("MaxP", Param),
    p("MaxR", Param),
    p("Tv1", Param),
    p("Tv2", Param),
    p("Tv3", Param),
    p("Tv4", Param),
    p("Tv5", Param),
    p("Tv6", Param),
    p("Tv7", Param),
    p("Tv8", Param),
    p("Qp", Output),
    p("Qv1", Output),
    p("Qv2", Output),
    p("Qv3", Output),
    p("Qv4", Output),
    p("Qv5", Output),
    p("Qv6", Output),
    p("Qv7", Output),
    p("Qv8", Output),
    p("AQv", Output),
    p("OutputAPI", Output),
];
const ALARM: &[PortSpec] = &[
    p("I1", Input),
    p("I2", Input),
    p("I3", Input),
    p("I4", Input),
    p("I5", Input),
    p("ActiveOO", Input),
    p("ActiveOOP", Input),
    p("Active", Input),
    p("ActiveP", Input),
    p("ActiveDelay", Input),
    p("ActiveDelayP", Input),
    p("Inactive", Input),
    p("Confirm", Input),
    p("InputDisable", Input),
    p("DisMv", Input),
    p("HI1", Input),
    p("HI2", Input),
    p("HI3", Input),
    p("HI4", Input),
    p("Delay", Input),
    p("MaxDurOut", Param),
    p("Remanence", Input),
    p("IInit", Param),
    p("AutoConfirm", Param),
    p("TM", Param),
    p("TQ1", Param),
    p("TQ2", Param),
    p("TQ3", Param),
    p("TQ4", Param),
    p("TQ5", Param),
    p("TQ6", Param),
    p("TI", Param),
    p("WI2", Param),
    p("Q", Output),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("AQ", Output),
    p("QT", Output),
    p("AQr", Output),
    p("TQ", Output),
    p("OutTime", Output),
    p("Qo", Output),
    p("TTS", Output),
    p("OutputAPI", Input),
];
const SMOKE_ALARM: &[PortSpec] = &[
    p("Confirm", Input),
    p("Mute", Input),
    p("InputAlarm", Input),
    p("InputAlarmW", Input),
    p("InputAlarmS", Input),
    p("InputTemp", Input),
    p("InputAirDigitalS", Input),
    p("InputAirDigitalW", Input),
    p("InputAirAnalog", Input),
    p("Reset", Input),
    p("AlarmDelay", Param),
    p("MaxTemp", Param),
    p("MaxDuration", Param),
    p("Remanence", Param),
    p("Autoconfirm", Param),
    p("Servicemode", Param),
    p("OutActive", Output),
    p("OutAlarm1", Output),
    p("OutAlarm2", Output),
    p("OutSilent", Output),
    p("OutHorn", Output),
    p("OutNumAlarms", Output),
    p("OutAlarmTest", Output),
    p("OutText", Output),
    p("OutTime", Output),
    p("OutHornSpd", Input),
    p("OutputAPI", Output),
];
const EFM: &[PortSpec] = &[
    p("R", Input),
    p("Pre", Param),
    p("Pri", Param),
    p("CO2", Param),
    p("OGpwr", Output),
    p("OPpwr", Output),
    p("OCpwr", Input),
    // Block version 179 (Loxone Config 17.3) adds three connectors: a save
    // of both 17.3 releases and the Miniserver's own save write them at
    // these places. Never wired, never given a value: Input by the
    // inert-flag rule, like `OCpwr`.
    p("OScpwr", Input).since(179),
    p("OScfppwr", Input).since(179),
    p("OSpwr", Output),
    p("OEd", Output),
    p("OId", Output),
    p("OPd", Output),
    p("OCd", Output),
    p("OScd", Output),
    p("OCo2d", Output),
    p("OYd", Output),
    p("OSc", Output),
    p("OScfp", Input).since(179),
    p("OYt", Output),
    p("Rest", Output),
    p("OutputAPI", Output),
];
const TPF_CONTROLLER: &[PortSpec] = &[
    p("inpres", Input),
    p("indnd", Input),
    p("inlbt", Input),
    p("inroomlight", Input),
    p("indaylight", Input),
    p("inbrightness", Input),
    p("insetpoint", Input),
    p("inoff", Input),
    p("indis", Input),
    p("indisplay", Input),
    p("inbacklight", Input),
    p("inText", Input),
    p("maxbrightness", Param),
    p("parsetpoint1", Param),
    p("parsetpoint2", Param),
    p("parsetpoint3", Param),
    p("parsetpoint4", Param),
    p("parsetpoint5", Param),
    p("parsetpoint6", Param),
    p("parsetpointFB", Param),
    p("outsetpoint", Output),
    p("outsetpointdisplay", Output),
    p("outlbt", Input),
    p("outdnd", Input),
    p("outpresence", Output),
    p("outroomlight", Output),
    p("outdaylight", Output),
    p("outbrightness", Output),
    p("OutputAPI", Api),
];
const NFC_CODE_TOUCH: &[PortSpec] = &[
    p("Disable", Input),
    p("Lr", Input),
    p("Lg", Input),
    p("Lb", Input),
    p("Lw", Input),
    p("Bfb", Input),
    p("ExA", Input),
    p("ExARem", Input),
    p("Au", Param),
    p("La", Param),
    p("Lon", Input),
    p("Bg", Input),
    p("Lbr", Param),
    p("PulseTime", Input),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("TQ", Output),
    p("TQU", Output),
    p("TQU2", Output),
    p("TQU3", Output),
    p("TQo", Output),
    p("TQt", Output),
    p("Qd", Output),
    p("Qa", Output),
    p("Qn", Output),
    p("Be", Output),
    p("BeSel", Output),
    p("PUDel", Output),
    p("OutputAPI", Api),
];
const INTERCOM: &[PortSpec] = &[
    p("Ib", Input),
    p("Mute", Input),
    p("TTS", Input),
    p("Reset", Input),
    p("Lon", Param),
    p("Timeout", Param),
    p("Lbr", Param),
    p("Tp", Param),
    // From block version 179 (Loxone Config 17.3) on. Loxone Config and
    // the Miniserver add it to an older block with `Def="50"`. The name
    // suggests the volume; no Loxone document read so far says so.
    p("Vol", Param).since(179),
    p("Qb", Output),
    p("Qmute", Output),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("API", Api),
];

// The meters (2026-10-30): the house's 32 statistics meters — digital
// (MeterDig) and absolute uni-/bidirectional/storage (MeterAbsUni,
// MeterAbsBi, MeterAbsSt). Key order: every corpus instance (house V178,
// corpus V172/V178) materializes the full set in this order, matching the
// legacy db. Directions: corpus sinks (`A`, `Pf`, `Slvl`) and `Def` (`Ppwr`)
// where wired; everything else follows the legacy db with zero corpus
// contradiction — the reset and meter-reading inputs (`R`, `Mr*`) by the
// inert-flag rule, the readings `OR*` and `OMr*` as outputs. `OutputAPI` is
// wired both ways where the corpus wires it (Api), otherwise legacy's
// output (docs/connector-db.md, "The meters").
const METER_DIG: &[PortSpec] = &[
    p("A", Input),
    p("R", Input),
    p("Ppwr", Param),
    p("Mro", Param),
    p("OPf", Output),
    p("OMr", Output),
    p("ORd", Output),
    p("ORld", Output),
    p("ORw", Output),
    p("ORlw", Output),
    p("ORm", Output),
    p("ORlm", Output),
    p("ORy", Output),
    p("ORly", Output),
    p("OutputAPI", Output),
];
const METER_ABS_UNI: &[PortSpec] = &[
    p("Pf", Input),
    p("Mr", Input),
    p("R", Input),
    p("Mro", Param),
    p("OPf", Output),
    p("OMr", Output),
    p("ORd", Output),
    p("ORld", Output),
    p("ORw", Output),
    p("ORlw", Output),
    p("ORm", Output),
    p("ORlm", Output),
    p("ORy", Output),
    p("ORly", Output),
    p("OutputAPI", Api),
];
const METER_ABS_BI: &[PortSpec] = &[
    p("Pf", Input),
    p("Mr1", Input),
    p("Mr2", Input),
    p("R", Input),
    p("Mro1", Param),
    p("Mro2", Param),
    p("OPf", Output),
    p("OMr1", Output),
    p("ORd1", Output),
    p("ORld1", Output),
    p("ORw1", Output),
    p("ORlw1", Output),
    p("ORm1", Output),
    p("ORlm1", Output),
    p("ORy1", Output),
    p("ORly1", Output),
    p("OMr2", Output),
    p("ORd2", Output),
    p("ORld2", Output),
    p("ORw2", Output),
    p("ORlw2", Output),
    p("ORm2", Output),
    p("ORlm2", Output),
    p("ORy2", Output),
    p("ORly2", Output),
    p("OutputAPI", Api),
];
const METER_ABS_ST: &[PortSpec] = &[
    p("Pf", Input),
    p("Mr1", Input),
    p("Mr2", Input),
    p("Slvl", Input),
    p("R", Input),
    p("Mro1", Param),
    p("Mro2", Param),
    p("OPf", Output),
    p("OMr1", Output),
    p("ORd1", Output),
    p("ORld1", Output),
    p("ORw1", Output),
    p("ORlw1", Output),
    p("ORm1", Output),
    p("ORlm1", Output),
    p("ORy1", Output),
    p("ORly1", Output),
    p("OMr2", Output),
    p("ORd2", Output),
    p("ORld2", Output),
    p("ORw2", Output),
    p("ORwl2", Output),
    p("ORm2", Output),
    p("ORlm2", Output),
    p("ORy2", Output),
    p("ORly2", Output),
    p("OSlvl", Output),
    // Api since the pinned corpus (2026-10-31): one V172 instance is
    // API-linked (a wire into an "API Connector" OutputRef plus the GUI's
    // hidden reverse wire), as MeterAbsUni/MeterAbsBi already were.
    p("OutputAPI", Api),
];

// Everyday home blocks. Shapes are Loxone Config 17.3 saves of blocks placed
// without connectors (oracle session 101). Directions by corpus wires, else
// agreement of the legacy dbs without a corpus contradiction, else the
// inert-flag rule; the canvas shows every one of them on the side this table
// gives (docs/connector-db.md, "The home batch").
const ALARM_CLOCK: &[PortSpec] = &[
    p("Acknowledge", Input),
    p("Snooze", Input),
    p("Deactivate", Input),
    p("TgMe", Input),
    p("TMe", Input),
    p("VIN1", Input),
    p("RtD", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("AlarmTime", Param),
    p("PrepTime", Param),
    p("SnoozeTime", Param),
    p("BrightInact", Param),
    p("BrightAct", Param),
    p("ParWakeAlarmSound", Param),
    p("ParWakeAlarmVolume", Param),
    p("ParWakeAlarmSloping", Param),
    p("QTa", Output),
    p("QTe", Output),
    p("Qa", Output),
    p("Qat", Output),
    p("QTp", Output),
    p("QMe", Output),
    p("AQs", Output),
    p("QTna", Output),
    p("OutputAPI", Api),
];
const DOOR: &[PortSpec] = &[
    p("Trigger", Input),
    p("Open", Input),
    p("Close", Input),
    p("T5", Input),
    p("IsOpen", Input),
    p("IsClosed", Input),
    p("InputStop", Input),
    p("InputPo", Input),
    p("EndOpen", Input),
    p("EndClose", Input),
    p("InputDisable", Input),
    p("Type", Param),
    p("PulseOpen", Param),
    p("PulseClose", Param),
    p("PoPos", Param),
    p("Remanence", Input),
    p("PulseHigh", Param),
    p("PulseLow", Param),
    p("TimeBlock", Param),
    p("TimeHigh", Param),
    p("TimeLow", Param),
    p("OutputTrigger", Output),
    p("OutputOpen", Output),
    p("OutputClose", Output),
    p("OutputActive", Output),
    p("OutputPos", Output),
    p("Light", Output),
    p("OutputAPI", Input),
];
const WINDOWS_MONITOR: &[PortSpec] = &[
    p("Wh", Input),
    p("W", Input),
    p("Wt", Input),
    p("Wl", Input),
    p("HI1", Input),
    p("HI2", Input),
    p("HI3", Input),
    p("Remanence", Input),
    p("AQo", Output),
    p("AQt", Output),
    p("AQc", Output),
    p("AQof", Output),
    p("AQl", Output),
    p("AQu", Output),
    p("TQ", Output),
    p("TQo", Output),
    p("OutputAPI", Input),
];
const JOIN_WINDOW_SENSOR: &[PortSpec] = &[
    p("W", Input),
    p("Wt", Input),
    p("Wl", Input),
    p("AQ", Output),
    p("Q", Output),
];
const PRESENCE_DETECTOR: &[PortSpec] = &[
    p("InputActivate", Input),
    p("InputExtend", Input),
    p("InputTrigger", Input),
    p("InputReset", Input),
    p("DeviceActivate", Input),
    p("DeviceExtend", Input),
    p("DeviceTrigger", Input),
    p("ControlInput", Input),
    p("ParamTOn", Param),
    p("ParamTWarn", Param),
    p("OutputPresence", Output),
    p("OutputActive", Output),
    p("OutputOn", Output),
    p("OutputOff", Output),
    p("OutputOnTime", Output),
    p("OutputWarn", Output),
    p("OutputDevOnTime", Output),
    p("OutputDevActiveTime", Output),
    p("OutputAPI", Input),
];
const AC_CONTROL: &[PortSpec] = &[
    p("toggle", Input),
    p("on", Input),
    p("off", Input),
    p("inTempTarget", Input),
    p("inTempCurr", Input),
    p("inMode", Input),
    p("inFan", Input),
    p("inAirDir", Input),
    p("inWin", Input),
    p("inPause", Input),
    p("inLoadS", Input),
    p("RtD", Input),
    p("SilentMode", Input),
    p("parHyst", Param),
    p("parOff", Param),
    p("parPause", Param),
    p("minTemp", Param),
    p("maxTemp", Param),
    p("status", Output),
    p("mode", Output),
    p("fan", Output),
    p("airDir", Output),
    p("tempTarget", Output),
    p("tempCurr", Output),
    p("OutputAPI", Api),
];
const VENTILATION: &[PortSpec] = &[
    p("IN_H_I", Input),
    p("IN_H_O", Input),
    p("IN_A_I", Input),
    p("IN_T_I", Input),
    p("IN_T_O", Input),
    p("IN_W_C", Input),
    p("IN_P", Input),
    p("IN_S", Input),
    p("IN_SL", Input),
    p("IN_T", Input),
    p("IN_E", Input),
    p("RtD", Input),
    p("IN_HE_D", Input),
    p("IN_V_P_MAX", Param),
    p("IN_V_P_MIN", Param),
    p("IN_T_T", Param),
    p("IN_H_MAX", Param),
    p("IN_H_MIN", Param),
    p("IN_A_MAX", Param),
    p("IN_P_H", Param),
    p("IN_S_H", Param),
    p("IN_V_MAX", Param),
    p("IN_V_MIN", Param),
    p("IN_T_F", Param),
    p("OUT_V", Output),
    p("OUT_VE", Output),
    p("OUT_VI", Output),
    p("OUT_HE", Output),
    p("OUT_R", Output),
    p("OutputAPI", Input),
];
const PV_PRODUCTION_FORECAST: &[PortSpec] = &[
    p("Off", Input),
    p("Period", Param),
    p("Ppwr", Output),
    p("Pp", Output),
    p("Ptd", Output),
    p("Pnd", Output),
    p("Ready", Output),
    p("OutputAPI", Input),
];
const METER_P_UNI: &[PortSpec] = &[
    p("P", Input),
    p("F", Input),
    p("R", Input),
    p("Np", Param),
    p("Mro", Param),
    p("OPf", Output),
    p("OMr", Output),
    p("ORd", Output),
    p("ORld", Output),
    p("ORw", Output),
    p("ORlw", Output),
    p("ORm", Output),
    p("ORlm", Output),
    p("ORy", Output),
    p("ORly", Output),
    p("OutputAPI", Input),
];
const METER_P_BI: &[PortSpec] = &[
    p("P1", Input),
    p("F1", Input),
    p("P2", Input),
    p("F2", Input),
    p("R", Input),
    p("Np1", Param),
    p("Np2", Param),
    p("Mro1", Param),
    p("Mro2", Param),
    p("OPf", Output),
    p("OMr1", Output),
    p("ORd1", Output),
    p("ORld1", Output),
    p("ORw1", Output),
    p("ORlw1", Output),
    p("ORm1", Output),
    p("ORlm1", Output),
    p("ORy1", Output),
    p("ORly1", Output),
    p("OMr2", Output),
    p("ORd2", Output),
    p("ORld2", Output),
    p("ORw2", Output),
    p("ORlw2", Output),
    p("ORm2", Output),
    p("ORlm2", Output),
    p("ORy2", Output),
    p("ORly2", Output),
    p("OutputAPI", Input),
];
const METER_P_ST: &[PortSpec] = &[
    p("P1", Input),
    p("F1", Input),
    p("P2", Input),
    p("F2", Input),
    p("Slvl", Input),
    p("R", Input),
    p("Np1", Param),
    p("Np2", Param),
    p("Mro1", Param),
    p("Mro2", Param),
    p("OPf", Output),
    p("OMr1", Output),
    p("ORd1", Output),
    p("ORld1", Output),
    p("ORw1", Output),
    p("ORlw1", Output),
    p("ORm1", Output),
    p("ORlm1", Output),
    p("ORy1", Output),
    p("ORly1", Output),
    p("OMr2", Output),
    p("ORd2", Output),
    p("ORld2", Output),
    p("ORw2", Output),
    p("ORlw2", Output),
    p("ORm2", Output),
    p("ORlm2", Output),
    p("ORy2", Output),
    p("ORly2", Output),
    p("OSlvl", Output),
    p("OutputAPI", Input),
];

// Mirror blocks: the on-page visual representation of an object living
// elsewhere (an I/O device, a system object, a block on another page).
// `AI`/`I` are fed by wires from the mirrored object's outputs; the
// page's logic consumes `AQ`/`Q`. Shape verified across a large real
// config: 189 InputRef (all `Nio="4"`, AI always fed, I on 143),
// 154 OutputRef (all `Nio="2"`, AI fed on 151). The mirrored identity
// itself is not a connector — it lives in the `Ref=` element attribute
// (see `ref_link_type`).
// The energy and message batch (oracle session 105).
const STATUS_MONITOR: &[PortSpec] = &[
    p("Stat", Input),
    p("Cs1", Output),
    p("Cs2", Output),
    p("Cs3", Output),
    p("Cs4", Output),
    p("Cs5", Output),
    p("Cs6", Output),
    p("Cs7", Output),
    p("Cs8", Output),
    p("Cs9", Output),
    p("Cs10", Output),
    p("Csr", Output),
    p("Txlc", Output),
    p("API", Api),
];
const LOAD_SHED: &[PortSpec] = &[
    p("cP", Input),
    p("EV", Input),
    p("Tr", Input),
    p("Sl1", Input),
    p("Sl2", Input),
    p("Sl3", Input),
    p("Sl4", Input),
    p("Sl5", Input),
    p("Sl6", Input),
    p("Sl7", Input),
    p("Sl8", Input),
    p("Sl9", Input),
    p("Sl10", Input),
    p("Sl11", Input),
    p("Sl12", Input),
    p("Reset", Input),
    p("maxP", Param),
    p("maxTp", Param),
    p("Hysteresis", Param),
    p("AQl1", Output),
    p("AQl2", Output),
    p("AQl3", Output),
    p("AQl4", Output),
    p("AQl5", Output),
    p("AQl6", Output),
    p("AQl7", Output),
    p("AQl8", Output),
    p("AQl9", Output),
    p("AQl10", Output),
    p("AQl11", Output),
    p("AQl12", Output),
    p("aP", Output),
    p("aPPeak", Output).since(179),
    p("AvgP", Output),
    p("TsU", Output),
    p("maxPe", Output),
    p("OutputAPI", Api),
];
const ENERGY_MANAGER2: &[PortSpec] = &[
    p("Gpwr", Input),
    p("Ppwr", Input),
    p("Spwr", Input),
    p("Soc", Input),
    p("Prio", Input),
    p("Recalc", Input),
    p("IL1", Input),
    p("IL2", Input),
    p("IL3", Input),
    p("IL4", Input),
    p("IL5", Input),
    p("IL6", Input),
    p("IL7", Input),
    p("IL8", Input),
    p("IL9", Input),
    p("IL10", Input),
    p("IL11", Input),
    p("IL12", Input),
    p("Reset", Input),
    p("O", Param),
    p("MinSoc", Param),
    p("MaxSpwr", Param),
    p("OL1", Output),
    p("OL2", Output),
    p("OL3", Output),
    p("OL4", Output),
    p("OL5", Output),
    p("OL6", Output),
    p("OL7", Output),
    p("OL8", Output),
    p("OL9", Output),
    p("OL10", Output),
    p("OL11", Output),
    p("OL12", Output),
    p("ONext", Output),
    p("OMinSoc", Output),
    p("API", Api),
];
const SPOT_OPT: &[PortSpec] = &[
    p("R", Input),
    p("Tr", Input),
    p("U0", Input),
    p("U1", Input),
    p("U2", Input),
    p("U3", Input),
    p("U4", Input),
    p("U5", Input),
    p("U6", Input),
    p("U7", Input),
    p("U8", Input),
    p("U9", Input),
    p("U10", Input),
    p("U11", Input),
    p("U12", Input),
    p("U13", Input),
    p("U14", Input),
    p("U15", Input),
    p("U16", Input),
    p("U17", Input),
    p("U18", Input),
    p("U19", Input),
    p("U20", Input),
    p("U21", Input),
    p("U22", Input),
    p("U23", Input),
    p("Tn", Param),
    p("Ta", Param),
    p("Mrt", Param),
    p("Mvh", Param),
    p("Var1", Param),
    p("Var2", Param),
    p("Act", Output),
    p("Uc", Output),
    p("vHigh", Output),
    p("High", Output),
    p("Low", Output),
    p("vLow", Output),
    p("Max", Output),
    p("Min", Output),
    p("Avg", Output),
    p("Nv", Output),
    p("OutputAPI", Api),
];
const MAIL_GEN: &[PortSpec] = &[
    p("Trigger", Input),
    p("I1", Input),
    p("I2", Input),
    p("I3", Input),
    p("I4", Input),
    p("I5", Input),
    p("I6", Input),
    p("I7", Input),
    p("I8", Input),
    p("UserID", Input),
    p("Td", Param),
    p("Tu", Param),
    p("OutputAPI", Api),
];
const CALL_GEN: &[PortSpec] = &[
    p("Trigger", Input),
    p("I1", Input),
    p("I2", Input),
    p("I3", Input),
    p("I4", Input),
    p("I5", Input),
    p("I6", Input),
    p("I7", Input),
    p("I8", Input),
    p("UserID", Input),
    p("Td", Param),
    p("Tu", Param),
    p("Q0", Output),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("Q7", Output),
    p("Q8", Output),
    p("Q9", Output),
    p("OutputAPI", Api),
];

// The control and value batch (oracle session 106).
const A_MINMAX: &[PortSpec] = &[
    p("Input", Input),
    p("Min", Param),
    p("Max", Param),
    p("AQ", Output),
];
const ANALOG_MULTIPLEXER: &[PortSpec] = &[
    p("Select", Param),
    p("Input1", Input),
    p("Input2", Input),
    p("Input3", Input),
    p("Input4", Input),
    p("InputDisable", Input),
    p("AQ", Output),
];
const ANALOG_COMPARATOR: &[PortSpec] = &[
    p("Input1", Input),
    p("Input2", Input),
    p("On", Param),
    p("Off", Param),
    p("Q", Output),
];
const ANALOG_DIFF_TRIGGER: &[PortSpec] = &[
    p("Input", Input),
    p("Remanence", Input),
    p("On", Param),
    p("Delta", Param),
    p("Q", Output),
    p("Qon", Output),
    p("Qoff", Output),
];
const ANALOG_WATCHDOG: &[PortSpec] = &[
    p("Input", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Threshold", Param),
    p("Threshold2", Param),
    p("Q", Output),
];
const PWM: &[PortSpec] = &[
    p("Input", Input),
    p("InputEnable", Input),
    p("PT", Param),
    p("Q", Output),
];
const VALIDATOR: &[PortSpec] = &[
    p("inval", Input),
    p("enable", Input),
    p("mintime", Param),
    p("minval", Param),
    p("maxval", Param),
    p("delay", Param),
    p("outval", Output),
    p("error", Output),
];
const PUSH_BUTTON2: &[PortSpec] = &[
    p("InputTriggerOn", Input),
    p("InputTriggerOff", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Q", Output),
    p("OutputAPI", Api),
];
const PUSH_BUTTON_SEL: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("InputPos", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Min", Param),
    p("Max", Param),
    p("Step", Param),
    p("Remanence", Input),
    p("Repeat", Param),
    p("Def", Param),
    p("AQ", Output),
    p("OutputAPI", Api),
];
const PUSH_BUTTON2_SEL: &[PortSpec] = &[
    p("InputTrigger 1", Input),
    p("InputTrigger 2", Input),
    p("InputPos", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Min", Param),
    p("Max", Param),
    p("Step", Param),
    p("Remanence", Input),
    p("Repeat", Param),
    p("Def", Param),
    p("AQ", Output),
    p("OutputAPI", Api),
];
const STEP_SEL: &[PortSpec] = &[
    p("InputTrigger 1", Input),
    p("InputTrigger 2", Input),
    p("InputTrigger 3", Input),
    p("InputTrigger 4", Input),
    p("InputTrigger 5", Input),
    p("InputTrigger 6", Input),
    p("InputTrigger 7", Input),
    p("InputTrigger 8", Input),
    p("InputTrigger 9", Input),
    p("InputTrigger 10", Input),
    p("InputTrigger 11", Input),
    p("InputTrigger 12", Input),
    p("InputTrigger 13", Input),
    p("InputTrigger 14", Input),
    p("InputTrigger 15", Input),
    p("InputTrigger 16", Input),
    p("InputTriggerP", Input),
    p("InputTriggerM", Input),
    p("InputSel", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Max", Param),
    p("Mode", Param),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("Q7", Output),
    p("Q8", Output),
    p("Q9", Output),
    p("Q10", Output),
    p("Q11", Output),
    p("Q12", Output),
    p("Q13", Output),
    p("Q14", Output),
    p("Q15", Output),
    p("Q16", Output),
    p("AQ", Output),
    p("OutputAPI", Api),
];
const MULTI_FUNC_SW: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("On", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("TimeHigh", Param),
    p("TimeWarn", Param),
    p("Remanence", Input),
    p("TimeTrigger", Param),
    p("WarnTime", Param),
    p("Q", Output),
    p("OutputAPI", Api),
];
const PI_CONTROLLER: &[PortSpec] = &[
    p("Input", Input),
    p("InputAuto", Input),
    p("InputReset", Input),
    p("Target", Param),
    p("P", Param),
    p("I", Param),
    p("Remanence", Input),
    p("SampleTime", Param),
    p("Trigger", Param),
    p("MV", Param),
    p("Min", Param),
    p("Max", Param),
    p("AQ", Output),
];
const PID_CONTROLLER: &[PortSpec] = &[
    p("Input", Input),
    p("InputAuto", Input),
    p("InputReset", Input),
    p("Target", Param),
    p("P", Param),
    p("I", Param),
    p("D", Param),
    p("Remanence", Input),
    p("SampleTime", Param),
    p("Trigger", Param),
    p("MV", Param),
    p("Min", Param),
    p("Max", Param),
    p("AQ", Output),
];
const RAMP: &[PortSpec] = &[
    p("InputEnable", Input),
    p("InputSelect", Input),
    p("InputStop", Input),
    p("Remanence", Input),
    p("StartValue", Param),
    p("Rate", Param),
    p("Level1", Param),
    p("Level2", Param),
    p("AQ", Output),
];
const DEW_POINT: &[PortSpec] = &[
    p("Temp", Input),
    p("Humid", Input),
    p("Baro", Input),
    p("Off", Param),
    p("DewP", Output),
];
const BIN_DECODER: &[PortSpec] = &[
    p("Input", Input),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("Q7", Output),
    p("Q8", Output),
    p("Q9", Output),
    p("Q10", Output),
    p("Q11", Output),
    p("Q12", Output),
    p("Q13", Output),
    p("Q14", Output),
    p("Q15", Output),
    p("Q16", Output),
    p("Q17", Output),
    p("Q18", Output),
    p("Q19", Output),
    p("Q20", Output),
    p("Q21", Output),
    p("Q22", Output),
    p("Q23", Output),
    p("Q24", Output),
    p("Q25", Output),
    p("Q26", Output),
    p("Q27", Output),
    p("Q28", Output),
    p("Q29", Output),
    p("Q30", Output),
    p("Q31", Output),
    p("Q32", Output),
];
const BIN_ENCODER: &[PortSpec] = &[
    p("Input1", Input),
    p("Input2", Input),
    p("Input3", Input),
    p("Input4", Input),
    p("Input5", Input),
    p("Input6", Input),
    p("Input7", Input),
    p("Input8", Input),
    p("Input9", Input),
    p("Input10", Input),
    p("Input11", Input),
    p("Input12", Input),
    p("Input13", Input),
    p("Input14", Input),
    p("Input15", Input),
    p("Input16", Input),
    p("Input17", Input),
    p("Input18", Input),
    p("Input19", Input),
    p("Input20", Input),
    p("Input21", Input),
    p("Input22", Input),
    p("Input23", Input),
    p("Input24", Input),
    p("Input25", Input),
    p("Input26", Input),
    p("Input27", Input),
    p("Input28", Input),
    p("Input29", Input),
    p("Input30", Input),
    p("Input31", Input),
    p("Input32", Input),
    p("Value", Output),
];
const SHIFT: &[PortSpec] = &[
    p("Trigger", Input),
    p("InputData", Input),
    p("InputDir", Input),
    p("Bit", Param),
    p("Q", Output),
];
const SEQUENCER: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("InputPos", Input),
    p("Reset", Input),
    p("InputDisable", Input),
    p("Remanence", Input),
    p("Max", Param),
    p("Def", Param),
    p("Q1", Output),
    p("Q2", Output),
    p("Q3", Output),
    p("Q4", Output),
    p("Q5", Output),
    p("Q6", Output),
    p("Q7", Output),
    p("Q8", Output),
    p("AQ", Output),
];
const FLIP_FLOP: &[PortSpec] = &[
    p("InputS", Input),
    p("InputR", Input),
    p("Remanence", Input),
    p("Q", Output),
];
const RS_FLIP_FLOP: &[PortSpec] = &[
    p("InputS", Input),
    p("InputTrigger", Input),
    p("InputR", Input),
    p("Remanence", Input),
    p("Q", Output),
];
const MOD: &[PortSpec] = &[
    p("Input1", Param),
    p("Input2", Param),
    p("AQ", Output),
    p("AQ2", Output),
];
const RANDOM_GEN: &[PortSpec] = &[
    p("InputEnable", Input),
    p("Remanence", Input),
    p("TimeOn", Param),
    p("TimeOff", Param),
    p("Q", Output),
];
const RAND: &[PortSpec] = &[
    p("Input", Input),
    p("InputEnable", Input),
    p("Minimum", Param),
    p("Maximum", Param),
    p("Factor", Param),
    p("AQ", Output),
];
const RET_ON_DELAY: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("Remanence", Input),
    p("Time", Param),
    p("Q", Output),
];
const TEXT_GENERATOR: &[PortSpec] = &[
    p("Trigger", Input),
    p("I1", Input),
    p("I2", Input),
    p("I3", Input),
    p("I4", Input),
    p("I5", Input),
    p("I6", Input),
    p("I7", Input),
    p("I8", Input),
    p("UserID", Input),
    p("Td", Param),
    p("Tu", Param),
    p("TQ", Output),
    p("TQ1", Output),
    p("TQ2", Output),
    p("TQ3", Output),
    p("TQ4", Output),
    p("OutputAPI", Api),
];

// The house batch (oracle session 107).
const ROOF_WINDOW: &[PortSpec] = &[
    p("Toggle", Input),
    p("FullOpen", Input),
    p("FullClose", Input),
    p("MoveToPos", Input),
    p("Open", Input),
    p("Close", Input),
    p("So", Input),
    p("Protection", Input),
    p("Reset", Input),
    p("IsOpen", Input),
    p("IsClosed", Input),
    p("CurrentPos", Input),
    p("DurationOpen", Param),
    p("DurationClose", Param),
    p("SoPos", Param),
    p("MinMove", Param),
    p("Block", Param),
    p("OpenOut", Output),
    p("CloseOut", Output),
    p("Position", Output),
    p("TargetPos", Output),
    p("Direction", Output),
    p("ProtectionOut", Output),
    p("OutputAPI", Api),
];
const WALLBOX: &[PortSpec] = &[
    p("allow", Input),
    p("prio", Input),
    p("connected", Input),
    p("power", Input),
    p("energy", Input),
    p("active", Input),
    p("ocppAuth", Input),
    p("sessStop", Input),
    p("rebootDev", Input),
    p("setmode1", Input),
    p("setmode2", Input),
    p("setmode3", Input),
    p("setmode4", Input),
    p("setmode5", Input),
    p("valmode1", Input),
    p("valmode2", Input),
    p("valmode3", Input),
    p("valmode4", Input),
    p("valmode5", Input),
    p("pricemode1", Input),
    p("pricemode2", Input),
    p("pricemode3", Input),
    p("pricemode4", Input),
    p("pricemode5", Input),
    p("pricemode6", Input),
    p("user", Input),
    p("loadshed", Input),
    p("off", Input),
    p("resetM", Input),
    p("hardwareId", Input),
    p("stateOfCharge", Input),
    p("energyDemand", Input),
    p("modeUnplug", Param),
    p("priceHour", Param),
    p("offset", Param),
    p("outAllow", Output),
    p("outConnected", Output),
    p("outActive", Output),
    p("outPower", Output),
    p("outMode", Output),
    p("outLimit", Output),
    p("outLoadshed", Output),
    p("outMeterReading", Output),
    p("outConsCurr", Output),
    p("outConsLast", Output),
    p("outConsDay", Output),
    p("outConsLastDay", Output),
    p("outConsWeek", Output),
    p("outConsLastWeek", Output),
    p("outConsMonth", Output),
    p("outConsLastMonth", Output),
    p("outConsYear", Output),
    p("outConsLastYear", Output),
    p("outLog", Output),
    p("outSesE", Output),
    p("outSesS", Output),
    p("outPrice", Output),
    p("outUserId", Output),
    p("outStateOfCharge", Output),
    p("outEnergyDemand", Output),
    p("outVehicleId", Output),
    p("OutputAPI", Api),
];
const WBEM: &[PortSpec] = &[
    p("Pmax", Input),
    p("Peco", Input),
    p("Off", Input),
    p("PrEco", Param),
    p("PrPrio", Param),
    p("PrHour", Param),
    p("Cp", Output),
    p("Ap", Output),
    p("OutputAPI", Api),
];
const TOILET_FAN: &[PortSpec] = &[
    p("Trigger", Input),
    p("Move", Input),
    p("Reset", Input),
    p("Disable", Input),
    p("AiringDelay", Param),
    p("MaxAiringDuration", Param),
    p("Remanence", Input),
    p("OutputActive", Output),
    p("OutputFan", Output),
    p("OutputAPI", Api),
];
const MAIL_BOX: &[PortSpec] = &[
    p("IDisNot", Input),
    p("ITrp", Input),
    p("ITrm", Input),
    p("ICp", Input),
    p("ICm", Input),
    p("Qp", Output),
    p("Qm", Output),
    p("Qpon", Output),
    p("Qpoff", Output),
    p("Qmon", Output),
    p("Qmoff", Output),
    p("TQ", Output),
    p("OutputAPI", Api),
];
const PING: &[PortSpec] = &[
    p("InputDisable", Input),
    p("PingTime", Param),
    p("TimeoutTime", Param),
    p("Timeouts", Param),
    p("Online", Output),
];
const ALARM_CHAIN: &[PortSpec] = &[
    p("Alarm", Input),
    p("Urgent", Input),
    p("InEmgService", Input),
    p("Text1", Input),
    p("Text2", Input),
    p("Text3", Input),
    p("Confirm", Input),
    p("Reset", Input),
    p("Time", Param),
    p("MaxRuns", Param),
    p("Level1", Output),
    p("Level2", Output),
    p("Level3", Output),
    p("Level4", Output),
    p("Level5", Output),
    p("Level6", Output),
    p("Level7", Output),
    p("Level8", Output),
    p("Level9", Output),
    p("Level10", Output),
    p("OutEmgService", Output),
    p("ActiveLevel", Output),
    p("LastStart", Output),
    p("LastStop", Output),
    p("ConfirmCause", Output),
    p("ConfirmTime", Output),
];
const EDGE_WIPING_RELAY: &[PortSpec] = &[
    p("InputTrigger", Input),
    p("Reset", Input),
    p("TimeHigh", Param),
    p("TimeLow", Param),
    p("Cycles", Param),
    p("Remanence", Input),
    p("Q", Output),
];
const LEAF: &[PortSpec] = &[
    p("IN_H_I", Input),
    p("IN_H_O", Input),
    p("IN_A_I", Input),
    p("IN_T_I", Input),
    p("IN_T_O", Input),
    p("IN_W_C", Input),
    p("IN_P", Input),
    p("IN_S", Input),
    p("IN_SL", Input),
    p("IN_T", Input),
    p("IN_E", Input),
    p("IN_HE_D", Input),
    p("IN_FC_A", Input),
    p("RtD", Input),
    p("IN_H_MAX", Param),
    p("IN_H_MIN", Param),
    p("IN_A_MAX", Param),
    p("IN_P_H", Param),
    p("IN_S_H", Param),
    p("IN_V_MAX", Param),
    p("IN_V_MIN", Param),
    p("IN_V_P_MAX", Param),
    p("IN_V_P_MIN", Param),
    p("IN_T_T", Param),
    p("OUT_V", Output),
    p("OUT_HE", Output),
    p("OUT_R", Output),
    p("OUT_FC", Output),
    p("OUT_E", Output),
    p("OutputAPI", Api),
];
const WIND: &[PortSpec] = &[
    p("In", Input),
    p("Time", Param),
    p("Factor", Param),
    p("Warn", Param),
    p("AQ", Output),
    p("AQg", Output),
    p("AQm", Output),
    p("Q", Output),
];
const HEATMIXER: &[PortSpec] = &[
    p("Input", Input),
    p("Temp", Input),
    p("Stop", Input),
    p("InputDisable", Input),
    p("Time", Param),
    p("Mode", Param),
    p("Inv", Param),
    p("Kp", Param),
    p("Ki", Param),
    p("Sample", Param),
    p("StopMode", Param),
    p("Min", Param),
    p("Max", Param),
    p("TimeMove", Param),
    p("AQ", Output),
    p("Q1", Output),
    p("Q2", Output),
    p("Qe", Output),
    p("OutputAPI", Api),
];
const HEATMIXER2: &[PortSpec] = &[
    p("Outer", Input),
    p("Boost", Input),
    p("Stop", Input),
    p("InBuffer", Input),
    p("PrevInc", Param),
    p("Min", Param),
    p("Max", Param),
    p("BufferInc", Param),
    p("Transconductance", Param),
    p("Translate", Param),
    p("Treshold", Param),
    p("Gain", Param),
    p("TimeActive", Param),
    p("AQt", Output),
    p("TxQr", Output),
    p("AQf", Output),
    p("AQb", Output),
    p("Qp", Output),
    p("AQr", Output),
    p("AQl", Output),
    p("AQi", Output),
    p("Qe", Output),
    p("OutputAPI", Api),
];
const CENTRAL_ALARM: &[PortSpec] = &[
    p("ActiveOO", Input),
    p("ActiveOOP", Input),
    p("Active", Input),
    p("ActiveP", Input),
    p("ActiveDelay", Input),
    p("ActiveDelayP", Input),
    p("Inactive", Input),
    p("Confirm", Input),
    p("InputDisable", Input),
    p("OutActiveAlarm", Output),
    p("OutputAPI", Api),
];
const CENTRAL_GATE: &[PortSpec] = &[
    p("Trigger", Input),
    p("Open", Input),
    p("Close", Input),
    p("T5", Input),
    p("InputStop", Input),
    p("InputPo", Input),
    p("InputDisable", Input),
    p("OutOpenGate", Output),
    p("OutCloseGate", Output),
    p("OutputAPI", Api),
];
const CENTRAL_PRESENCE: &[PortSpec] = &[
    p("InputReset", Input),
    p("ParamTAbsence", Param),
    p("OutputActive", Output),
    p("OutputPOn", Output),
    p("OutputPOff", Output),
    p("OutputOnTime", Output),
    p("OutputPAbsent", Output),
    p("OutputAPI", Api),
];
const CENTRAL_ROOFWINDOW: &[PortSpec] = &[
    p("Toggle", Input),
    p("FullOpen", Input),
    p("FullClose", Input),
    p("MoveToPos", Input),
    p("Open", Input),
    p("Close", Input),
    p("So", Input),
    p("Protection", Input),
    p("Reset", Input),
    p("OutOpenWindow", Output),
    p("OutCloseWindow", Output),
    p("OutputAPI", Api),
];
const HVAC_AC: &[PortSpec] = &[
    p("Temp", Input),
    p("Stop", Input),
    p("CoolAvailable", Input),
    p("HeatAvailable", Input),
    p("Mode", Param),
    p("TOm", Param),
    p("TempLimitC", Param),
    p("TempLimitH", Param),
    p("OutHeat1", Output),
    p("OutCool1", Output),
    p("OutputAPI", Api),
];

const INPUT_REF: &[PortSpec] = &[
    p("AI", Input),
    p("I", Input),
    p("AQ", Output),
    p("Q", Output),
];
const OUTPUT_REF: &[PortSpec] = &[p("AI", Input), p("AQ", Output)];

/// A push notification of the *Messages* tree, the one message target with
/// recipients in the config.
pub const NOTIFICATION: &str = "Notification";

/// The objects of the *Messages* tree a message ref (`OutputRefLM`) may
/// mirror, and the attribute of its `<LoggerMailer>` that names each.
/// Loxone Config draws one on a page as an `OutputRefLM` with the
/// `OutputRef` shape plus a `<LoggerMailer>` child carrying the message; it
/// has no `LinkRefType=` and no value flag (oracle sessions 15 and 129).
pub const MESSAGE_TARGETS: &[(&str, &str)] = &[
    (NOTIFICATION, "RefNotification"),
    ("Mailer", "RefMailer"),
    ("Caller", "RefCaller"),
    ("CSysM", "RefSysM"),
    ("Tracker", "RefTracker"),
    ("Logger", "RefLogger"),
];

/// The message of an object: a child of what is drawn on a page, and in
/// `<IoData>` on an input, an output or a block.
pub(crate) fn message_of(el: &Element) -> Option<&Element> {
    let io = el.child_elements().filter(|c| c.name == "IoData");
    el.child_elements()
        .chain(io.flat_map(Element::child_elements))
        .find(|c| c.name == "LoggerMailer")
}

/// The `<LoggerMailer>` attribute that names a message target of this type,
/// `None` when a message ref cannot mirror the type.
pub fn message_target_attr(block_type: &str) -> Option<&'static str> {
    MESSAGE_TARGETS
        .iter()
        .find(|(t, _)| *t == block_type)
        .map(|(_, attr)| *attr)
}

/// The message targets for error messages: `Notification`, `Mailer` or ….
pub fn message_target_list() -> String {
    let types: Vec<String> = MESSAGE_TARGETS
        .iter()
        .map(|(t, _)| format!("`{t}`"))
        .collect();
    let (last, rest) = types.split_last().expect("not empty");
    format!("{} or {last}", rest.join(", "))
}

/// What a ref says about its mirrored object's value: nothing for a
/// digital one, `Analog="true"` or `Text="true"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefValue {
    Digital,
    Analog,
    Text,
}
use RefValue::{Analog, Digital, Text};

// Virtual input: an object of the "Virtual Inputs" folder, not a
// page block — the value a user sets in the app. `Q` and `Qm` are both
// sources on every one of the 113 corpus instances that carry
// connectors (175 instances overall, Config 3.x through 17).
const VIRTUAL_IN: &[PortSpec] = &[p("Q", Output), p("Qm", Output)];

/// `LinkRefType=` code and value flag a ref carries for a mirrored
/// object of the given XML type — Loxone Config's internal type-registry
/// number, learned from real configs (every code below observed on
/// real refs, deterministic per target type). A type not in this table
/// cannot be mirrored by a minted ref yet: extend the table from
/// corpus evidence rather than guessing the code.
///
/// `Text=` follows the target type as deterministically: every
/// ref of an `ApiActor` (36) and of a `VirtualTextIn` (12) across the
/// corpus carries it, from Loxone Config 12.0 to 17.2.
///
/// `Memory` is the one target the corpus shows with *both* flags
/// (8× digital, 1× analog); minted mirrors of blocks default to digital
/// until evidence for a rule emerges.
pub fn ref_link_type(target_type: &str) -> Option<(u32, RefValue)> {
    REF_LINK_TYPES
        .iter()
        .find(|&&(t, ..)| t == target_type)
        .map(|&(_, code, value)| (code, value))
}

/// The table behind `ref_link_type`: target type, code, value flag.
const REF_LINK_TYPES: &[(&str, u32, RefValue)] = &[
    ("Online", 2, Digital),
    ("DigitalIn", 55, Digital),
    ("Actor", 63, Digital),
    ("VirtualIn", 71, Digital),
    ("VirtualUdpInCmd", 79, Digital),
    ("VirtualTextIn", 83, Text),
    ("VirtualHttpInCmd", 87, Analog),
    ("Lox1wireAsensor", 103, Analog),
    ("OvertempShutdown", 109, Digital),
    ("ApiActor", 136, Text),
    // Dragged to a page and saved (oracle session 136).
    ("ModbusSensor", 152, Digital),
    ("ModbusASensor", 153, Analog),
    ("ModbusAActor", 156, Analog),
    ("LoxAIRsensor", 172, Digital),
    ("LoxAIRAsensor", 173, Analog),
    ("LoxAIRactor", 174, Digital),
    ("LoxAIRAactor", 175, Analog),
    ("TreeSensor", 182, Digital),
    ("TreeAsensor", 183, Analog),
    ("TreeActor", 184, Digital),
    ("TreeAactor", 185, Analog),
    // `Analog="true"` on a ref of an analog constant (77 of 78 refs), none on
    // that of a digital one (oracle session 130).
    ("Constant", 17, Analog),
    ("Daylight", 281, Digital),
    ("Memory", 320, Digital),
];

/// Every *logic* block type `builtin` knows. This is the default managed
/// set for decompile/adopt; `InputRef`/`OutputRef` are mintable too (see
/// `builtin`) but deliberately absent here — as plumbing they are matched
/// by externs or folded, never lifted into managed declarations.
pub const BUILTIN_TYPES: &[&str] = &[
    "And",
    "Or",
    "Not",
    "Equal",
    "NotEqual",
    "Greater",
    "GreaterEqual",
    "Less",
    "LessEqual",
    "Formula",
    "Monoflop",
    "PulseGen",
    "AnalogThresholdTrigger",
    "Memory",
    "PushButton",
    "PButtonT",
    "AutoJalousie",
    "PulseAt",
    "DayTimer",
    "LightController2",
    "Switch2Button",
    "CentralShade",
    "CentralLight",
    "Code16",
    "OnPulseDelay",
    "OffDelay",
    "OnDelay",
    "StairwayLS",
    "EdgeDetection",
    "AnalogMultiplexer2",
    "SRFlipFlop",
    "State",
    "StateV",
    "WipingRelay",
    "Mult",
    "Add",
    "Sub",
    "Div",
    "Avg",
    "Int",
    "UpDownCounter",
    "HourCounter",
    "Counter",
    "PulseBy",
    "AMemory",
    "Xor",
    "Add4",
    "Average",
    "Minmax",
    "TimeMinmax",
    "OnOffDelay",
    "AnalogScaler",
    "AnalogStepper",
    "LongClick",
    "MultiClick",
    "Heatcurve",
    "Radio",
    "Radio2",
    "PushDimmer",
    "AlarmClock",
    "Door",
    "WindowsMonitor",
    "JoinWindowSensor",
    "PresenceDetector",
    "AcControl",
    "Ventilation",
    "PVProductionForecast",
    "MeterPUni",
    "MeterPBi",
    "MeterPSt",
    "StatusMonitor",
    "LoadShed",
    "EnergyManager2",
    "SpotOpt",
    "AMinmax",
    "AnalogMultiplexer",
    "AnalogComparator",
    "AnalogDiffTrigger",
    "AnalogWatchdog",
    "PWM",
    "Validator",
    "PushButton2",
    "PushButtonSel",
    "PushButton2Sel",
    "StepSel",
    "MultiFuncSW",
    "PI",
    "PID",
    "Ramp",
    "DewPoint",
    "BinDecoder",
    "BinEncoder",
    "Shift",
    "Sequencer",
    "FlipFlop",
    "RSFlipFlop",
    "Mod",
    "RandomGen",
    "Rand",
    "RetOnDelay",
    "TextGenerator",
    "MailGen",
    "CallGen",
    "RoofWindow",
    "Wallbox",
    "WBEM",
    "ToiletFan",
    "MailBox",
    "Ping",
    "AlarmChain",
    "EdgeWipingRelay",
    "Leaf",
    "Wind",
    "Heatmixer",
    "Heatmixer2",
    "CentralAlarm",
    "CentralGate",
    "CentralPresence",
    "CentralRoofwindow",
    "HvacAC",
    "VirtualIn",
    "HeatIRoomController2",
    "Irrigation",
    "Alarm",
    "SmokeAlarm",
    "EFM",
    "TpfController",
    "NfcCodeTouch",
    "Intercom",
    "MeterDig",
    "MeterAbsUni",
    "MeterAbsBi",
    "MeterAbsSt",
    // Virtual devices and Modbus: objects of the object tree, see
    // `crate::periphery`.
    "VirtualHttpIn",
    "VirtualHttpInCmd",
    "VirtualUdpIn",
    "VirtualUdpInCmd",
    "VirtualTextIn",
    "VirtualOut",
    "VirtualOutCmd",
    "ModbusServer",
    "ModbusDev",
    "ModbusASensor",
    "ModbusSensor",
    "ModbusAActor",
    // A user-defined operating mode, in the "Betriebsmodi" folder.
    "Mode",
    // A fixed value, in the "Constants" folder.
    "Constant",
    // The message targets of the "Messages" folder.
    "Notification",
    "Tracker",
    "Mailer",
    "Logger",
    "CSysM",
];

/// Block versions (`V=` on `<C>`) the builtin table is verified for,
/// oldest first. Loxone Config writes every object of a document at its
/// release's block version on save (17.0 and 17.1 write 175, 17.2 writes
/// 178, 17.3 writes 179). A connector a version brought names it
/// ([`PortSpec::since`]); every other key and index is the same across
/// these. Compile emits the document's version when it is listed here.
pub const VERIFIED_BLOCK_VERSIONS: &[&str] = &["175", "178", "179"];

/// The value Loxone Config and the Miniserver give a connector they add
/// to an older block, as the exact `Def=` string. A block without a value
/// for it in source gets this one, so a compile leaves it as they made it.
pub fn added_default(block_type: &str, key: &str) -> Option<&'static str> {
    match (block_type, key) {
        ("Intercom", "Vol") => Some("50"),
        _ => None,
    }
}

/// Element-attribute parameters per block type: logic and settings Loxone
/// stores as an attribute on the `<C>` element rather than as `Def=` on a
/// connector. In the source they bind like any parameter (`Formula: "I1+I2"`
/// in the argument list). `Formula=` comes with `Valid=`: the compiler keeps
/// the base's flag while the formula text is unchanged, and writes
/// `Valid="false"` for a new or changed one.
///
/// An attribute parameter that is also GUI-owned (`Code=` on Code16, see
/// [`crate::doc::GUI_OWNED_ATTRS`] and [`carried_attrs`]) is a *claim*:
/// carried verbatim from the base until the source binds it, written from
/// source while it does. Decompile lifts every one but program text.
///
/// The app settings (`Rating`, `UseFav`, `Visu`, `VisuPwd`) come last. They are
/// attributes of the `<IoData>` child, on every type with an app entry.
pub fn attr_params(block_type: &str) -> Vec<&'static str> {
    let own: &[&str] = match block_type {
        "Formula" => &["Formula"],
        "Code16" => &["Code"],
        "PulseAt" => &["At", "Pulse"],
        "VirtualIn" => &["Analog", "MinVal", "MaxVal", "DefVal"],
        "Memory" => &["Type"],
        "AutoJalousie" => &["Sun"],
        "DayTimer" => &["On", "Off"],
        "Door" => &["Connection"],
        "AlarmClock" => &["AckRequired"],
        "Ventilation" => &["Extract", "MaxAirflow"],
        "PVProductionForecast" => &["MaxPower"],
        "JoinWindowSensor" => &["OpenSensor", "TiltSensor"],
        "AcControl" => &["SilentFan", "DefaultFan", "DefaultAirflow"],
        "Radio" => RADIO_NAMES,
        "Radio2" | "StepSel" => RADIO2_NAMES,
        "TextGenerator" => TEXT_NAMES,
        "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterPUni" | "MeterPBi" => {
            &["PwrN", "Un1", "Un2"]
        }
        "MeterAbsSt" | "MeterPSt" => &["PwrN", "Un1", "Un2", "UnSt", "MaxLvl"],
        "EFM" => &["Un1", "Un2", "UnSt"],
        "LoadShed" => &["Mode", "Interval", "ShedDelay"],
        "MailGen" => &["Recipient", "Subject", "Message"],
        "CallGen" => &["Language", "Phone", "Message"],
        "SpotOpt" => &["Prices", "Market", "MarketInterval", "Formula", "Unit"],
        "Wallbox" => &["PwrN", "Un1", "Un2", "MinPower", "MaxPower"],
        "Leaf" => &["Extract"],
        "Ping" => &["Address", "StartDelay"],
        "AlarmChain" => &["AlarmText", "EmergencyText"],
        "Heatmixer2" => &["Controller"],
        "HeatIRoomController2" => &[
            "AllSources",
            "PwmOutputs",
            "SingleComfort",
            "NoMonitoring",
            "Surplus",
        ],
        "Alarm" => &["Messages", "StartDelay", "SuppressOutputs"],
        "SmokeAlarm" => &["Messages"],
        "Irrigation" => &["Messages"],
        t => crate::periphery::periphery(t).map_or(&[], |p| p.settings),
    };
    let mut v = own.to_vec();
    v.extend(crate::rows::params(block_type));
    if DESC_TYPES.contains(&block_type) {
        v.push("Desc");
    }
    if has_hint(block_type) {
        v.push("Hint");
    }
    if crate::app_entry::has_entry(block_type) {
        v.extend(
            crate::app_entry::SETTINGS
                .iter()
                .filter(|s| crate::app_entry::applies(block_type, s)),
        );
    }
    if crate::statistics::has(block_type) {
        v.push(crate::statistics::SETTING);
    }
    v
}

/// Whether the object has a *Hint Text* the source may claim (`Hint:` →
/// `NTXT=`): the app shows it in the object's menu. The panes of Loxone
/// Config 17.3 have the field on every block of the app, except those it
/// never shows (oracle session 128); on a Modbus sensor and actuator real
/// configs carry it.
fn has_hint(block_type: &str) -> bool {
    match block_type {
        "JoinWindowSensor" | "AlarmChain" => false,
        "ModbusASensor" | "ModbusAActor" | "Tracker" => true,
        t => crate::app_entry::has_default(t),
    }
}

/// The longest hint text Loxone Config takes, in characters.
pub const HINT_MAX: usize = 500;

/// The types whose `Desc=` the source may claim (`Desc:`): the name the
/// app shows instead of the title ("Anzeigename" in Loxone Config). The app
/// controls the catalogue lists, and the types real configs or a Loxone
/// Config pane show it on. Plain logic blocks have no such field.
const DESC_TYPES: &[&str] = &[
    "PButtonT",
    "PushButton",
    "VirtualIn",
    "Memory",
    "PulseAt",
    "DayTimer",
    "AutoJalousie",
    "CentralLight",
    "CentralShade",
    "MeterDig",
    "MeterAbsUni",
    "MeterAbsBi",
    "MeterAbsSt",
    "LightController2",
    "Code16",
    "HeatIRoomController2",
    "StairwayLS",
    "State",
    "Radio",
    "Radio2",
    "PushDimmer",
    "AlarmClock",
    "Door",
    "WindowsMonitor",
    "PresenceDetector",
    "Ventilation",
    "MeterPUni",
    "MeterPBi",
    "MeterPSt",
    "StatusMonitor",
    "LoadShed",
    "EnergyManager2",
    "SpotOpt",
    "PushButton2",
    "PushButtonSel",
    "PushButton2Sel",
    "StepSel",
    "MultiFuncSW",
    "RoofWindow",
    "Wallbox",
    "WBEM",
    "MailBox",
    "Ping",
    "AlarmChain",
    "Leaf",
    "Heatmixer",
    "Heatmixer2",
    "CentralAlarm",
    "CentralGate",
    "CentralPresence",
    "CentralRoofwindow",
    "HvacAC",
    "ModbusDev",
    "ModbusASensor",
    "ModbusAActor",
    "VirtualHttpInCmd",
    "VirtualUdpInCmd",
    "VirtualOutCmd",
    // The panes show the field on these as well (oracle session 128).
    "JoinWindowSensor",
    "StateV",
    "HourCounter",
    "PVProductionForecast",
    "Alarm",
    "SmokeAlarm",
    "Irrigation",
    "EFM",
    "AcControl",
    // Message targets (oracle session 129).
    "Notification",
    "Tracker",
    "UserGroup",
];

/// The names of a radio button block's outputs (`Name1:`) and of its
/// "All off" button (`OffName:`), in the order of [`RADIO_ATTRS`]. The app
/// offers the outputs that have a name (kb `radio-buttons`, *Max*).
const RADIO_NAMES: &[&str] = &[
    "Name1", "Name2", "Name3", "Name4", "Name5", "Name6", "Name7", "Name8", "OffName",
];
/// `T1=` to `T8=` name the outputs, `T9=` the "All off" button (the
/// *Edit outputs* dialog of Loxone Config 17.3, oracle session 101).
const RADIO_ATTRS: &[&str] = &["T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8", "T9"];
const RADIO2_NAMES: &[&str] = &[
    "Name1", "Name2", "Name3", "Name4", "Name5", "Name6", "Name7", "Name8", "Name9", "Name10",
    "Name11", "Name12", "Name13", "Name14", "Name15", "Name16", "OffName",
];
/// On the block with 16 outputs, `T17=` names the "All off" button.
const RADIO2_ATTRS: &[&str] = &[
    "T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8", "T9", "T10", "T11", "T12", "T13", "T14", "T15",
    "T16", "T17",
];

/// Every text parameter of the two blocks.
const RADIO_TEXTS: &[&str] = &[
    "Name1", "Name2", "Name3", "Name4", "Name5", "Name6", "Name7", "Name8", "OffName", "Desc",
    "Hint",
];
const RADIO2_TEXTS: &[&str] = &[
    "Name1", "Name2", "Name3", "Name4", "Name5", "Name6", "Name7", "Name8", "Name9", "Name10",
    "Name11", "Name12", "Name13", "Name14", "Name15", "Name16", "OffName", "Desc", "Hint",
];

/// The texts of a TextGenerator, each named after its output (`Text1:` is
/// what `Txt1` puts out). The attributes count from the first text on.
const TEXT_NAMES: &[&str] = &["Text", "Text1", "Text2", "Text3", "Text4"];
const TEXT_ATTRS: &[&str] = &["Text", "Text2", "Text3", "Text4", "Text5"];

/// The attribute at the position `param` has among `names`, else `param`.
fn renamed<'a>(names: &[&str], attrs: &[&'static str], param: &'a str) -> &'a str {
    names
        .iter()
        .position(|n| *n == param)
        .map_or(param, |i| attrs[i])
}

/// The element attribute an attribute parameter is stored in: the
/// parameter's own name, except where the attribute's name says nothing:
/// `At:` on `PulseAt` is `Sec=`, the fire time in seconds since midnight,
/// `Pulse:` its `Typ=`, and `Type:` on `Memory` is `Tp=`. A setting of one
/// of the block's rows is stored in a slot, `Load[3].nm` ([`crate::rows`]).
pub fn attr_name<'a>(block_type: &str, param: &'a str) -> &'a str {
    match (block_type, param) {
        (_, "Hint") => "NTXT",
        ("PulseAt", "At") => "Sec",
        ("PulseAt", "Pulse") => "Typ",
        ("Memory", "Type") => "Tp",
        ("Place" | "Category", "Color") => "BkColor",
        ("Place", "Area") => "Sqm",
        ("Category", "Group") => "CatGroup",
        ("Door", "Connection") => "CtrlType",
        ("AlarmClock", "AckRequired") => "NeedsAck",
        ("Ventilation", "Extract") => "Exh",
        ("Ventilation", "MaxAirflow") => "ACR",
        ("PVProductionForecast", "MaxPower") => "Pwr",
        ("JoinWindowSensor", "OpenSensor") => "PosW",
        ("JoinWindowSensor", "TiltSensor") => "PosT",
        ("AcControl", "SilentFan") => "SilM",
        ("AcControl", "DefaultFan") => "DefFan",
        ("AcControl", "DefaultAirflow") => "DefAir",
        ("Radio", _) => renamed(RADIO_NAMES, RADIO_ATTRS, param),
        ("Radio2" | "StepSel", _) => renamed(RADIO2_NAMES, RADIO2_ATTRS, param),
        ("TextGenerator", _) => renamed(TEXT_NAMES, TEXT_ATTRS, param),
        ("LoadShed", "Mode") => "opMode",
        ("LoadShed", "Interval") => "pmI",
        ("LoadShed", "ShedDelay") => "pmLd",
        ("MailGen", "Recipient") => "Rcp",
        ("MailGen", "Subject") => "Sbj",
        ("MailGen" | "CallGen", "Message") => "Msg",
        ("CallGen", "Language") => "Lng",
        ("CallGen", "Phone") => "Tel",
        ("SpotOpt", "Prices") => "Mod",
        ("SpotOpt", "Market") => "EpxM",
        ("SpotOpt", "MarketInterval") => "Int",
        ("SpotOpt", "Formula") => "Fm",
        ("SpotOpt", "Unit") => "Un",
        ("Wallbox", "MinPower") => "P1",
        ("Wallbox", "MaxPower") => "P2",
        ("Leaf", "Extract") => "Exh",
        ("Ping", "Address") => "Addr",
        ("Ping", "StartDelay") => "WaitAfterRestart",
        ("AlarmChain", "AlarmText") => "AT",
        ("AlarmChain", "EmergencyText") => "EST",
        ("Heatmixer2", "Controller") => "Cool",
        ("HeatIRoomController2", "AllSources") => "AllS",
        ("HeatIRoomController2", "PwmOutputs") => "AQDig",
        ("HeatIRoomController2", "SingleComfort") => "ComfHC",
        ("HeatIRoomController2", "NoMonitoring") => "DMtc",
        ("HeatIRoomController2", "Surplus") => "ExT",
        ("Alarm" | "SmokeAlarm" | "Tracker", "Messages") => "Entries",
        ("Tracker", "Remanence") => "Rem",
        ("UserGroup", "NoStatusPush") => "SL",
        ("CSysM", "Severity") => "sev",
        ("Mailer", "Recipient") => "SmtpReceiver",
        ("Mailer", "Subject") => "SmtpSubject",
        ("Mailer", "SystemMessages") => "Msg",
        ("Mailer", "MonitorService") => "EnableSys",
        ("VirtualHttpInCmd" | "VirtualUdpInCmd", "RangeCheck") => "EnVal",
        ("VirtualHttpInCmd" | "VirtualUdpInCmd", "OutOfRange") => "ValORe",
        ("VirtualHttpInCmd" | "VirtualUdpInCmd", "NoMonitoring") => "ValMsgs",
        ("Alarm", "StartDelay") => "WaitAfterRestart",
        ("Alarm", "SuppressOutputs") => "SuppressQ",
        ("Irrigation", "Messages") => "TRK_NE",
        (crate::constant::BLOCK_TYPE, crate::constant::SETTING) => crate::constant::SLOT,
        _ => crate::rows::slot(block_type, param).unwrap_or(param),
    }
}

/// The attribute parameter stored in element attribute `attr`, the
/// inverse of [`attr_name`].
pub fn attr_param(block_type: &str, attr: &str) -> Option<&'static str> {
    attr_params(block_type)
        .into_iter()
        .find(|p| attr_name(block_type, p) == attr)
}

/// Attribute parameters that take one of a few words, each stored as a
/// code. The codes are what Loxone Config writes and shows for the choice.
pub fn choice_values(
    block_type: &str,
    param: &str,
) -> Option<&'static [(&'static str, &'static str)]> {
    match (block_type, param) {
        // The memory flag's type (oracle session 43).
        ("Memory", "Type") => Some(&[("digital", "0"), ("analog", "1"), ("text", "2")]),
        ("Category", "Group") => Some(crate::logic::taxonomy::GROUPS),
        // When a PulseAt fires (oracle sessions 43 and 44).
        ("PulseAt", "Pulse") => Some(&[
            ("time", "0"),
            ("year", "1"),
            ("month", "2"),
            ("day", "3"),
            ("hour", "4"),
            ("minute", "5"),
            ("second", "6"),
            ("start", "7"),
            ("dusk", "8"),
            ("dawn", "9"),
            ("sunset", "10"),
            ("sunrise", "11"),
        ]),
        // *Connection Type* of a gate: the outputs switch a motor, or press
        // the buttons of the gate's own controller.
        ("Door", "Connection") => Some(&[("direct", "0"), ("controller", "1")]),
        // *Allow surplus heating* and *Allow surplus cooling*, two boxes in
        // one number (oracle session 128).
        ("HeatIRoomController2", "Surplus") => Some(&[
            ("none", "0"),
            ("heating", "1"),
            ("cooling", "2"),
            ("both", "3"),
        ]),
        // The *Severity* of a message in the Miniserver's message center
        // (oracle session 129).
        ("CSysM", "Severity") => Some(&[
            ("info", "1"),
            ("warning", "2"),
            ("important", "3"),
            ("critical", "4"),
        ]),
        // What the value of a virtual command becomes outside `MinVal:` to
        // `MaxVal:` (oracle session 131).
        ("VirtualHttpInCmd" | "VirtualUdpInCmd", "OutOfRange") => {
            Some(&[("default value", "0"), ("last value", "1")])
        }
        // *Sensor position* of the two contacts on a window, one field with
        // three combinations in Loxone Config (oracle session 104).
        ("JoinWindowSensor", "OpenSensor") => {
            Some(&[("handle side bottom", "0"), ("handle side top", "1")])
        }
        ("JoinWindowSensor", "TiltSensor") => {
            Some(&[("handle side top", "1"), ("hinge side top", "2")])
        }
        // The words are the names Loxone Config places the block with; a
        // name changed in the block's dialog does not change the code.
        ("AcControl", "SilentFan" | "DefaultFan") => Some(&[
            ("auto", "1"),
            ("silent", "2"),
            ("ultra low", "3"),
            ("low", "4"),
            ("medium", "5"),
            ("high", "6"),
            ("very high", "7"),
        ]),
        ("AcControl", "DefaultAirflow") => Some(&[
            ("auto", "1"),
            ("position 1", "2"),
            ("position 2", "3"),
            ("position 3", "4"),
            ("position 4", "5"),
            ("position 5", "6"),
            ("swing", "7"),
            ("no swing", "8"),
        ]),
        ("LoadShed", "Mode") => {
            Some(&[("overload", "0"), ("peak", "1"), ("peak and overload", "2")])
        }
        // The *Language* list. Code 2 is not in it.
        ("CallGen", "Language") => Some(&[
            ("standard", "0"),
            ("german", "1"),
            ("english", "3"),
            ("czech", "4"),
            ("spanish", "5"),
            ("french", "6"),
            ("dutch", "7"),
            ("swedish", "8"),
            ("danish", "9"),
            ("norwegian", "10"),
            ("finnish", "11"),
            ("portuguese", "12"),
            ("hungarian", "13"),
            ("italian", "14"),
            ("turkish", "15"),
            ("polish", "16"),
            ("russian", "17"),
            ("ukrainian", "18"),
        ]),
        ("SpotOpt", "Prices") => {
            Some(&[("relative", "0"), ("absolute", "1"), ("spot market", "2")])
        }
        ("SpotOpt", "MarketInterval") => Some(&[("60 min", "0"), ("15 min", "2")]),
        // The *Controller type* list (oracle session 107).
        ("Heatmixer2", "Controller") => {
            Some(&[("cooling", "0"), ("heating", "1"), ("inherit", "2")])
        }
        ("EnergyManager2", p) if p.starts_with("Until") => Some(RUN_UNTIL),
        _ => None,
    }
}

/// By when an energy manager's load has had its daily run time: the list of
/// the table's *Min run-time until* column (oracle session 105).
const RUN_UNTIL: &[(&str, &str)] = &[
    ("sunset", "0"),
    ("dusk", "1"),
    ("sunrise", "2"),
    ("dawn", "3"),
    ("01:00", "4"),
    ("02:00", "5"),
    ("03:00", "6"),
    ("04:00", "7"),
    ("05:00", "8"),
    ("06:00", "9"),
    ("07:00", "10"),
    ("08:00", "11"),
    ("09:00", "12"),
    ("10:00", "13"),
    ("11:00", "14"),
    ("12:00", "15"),
    ("13:00", "16"),
    ("14:00", "17"),
    ("15:00", "18"),
    ("16:00", "19"),
    ("17:00", "20"),
    ("18:00", "21"),
    ("19:00", "22"),
    ("20:00", "23"),
    ("21:00", "24"),
    ("22:00", "25"),
    ("23:00", "26"),
    ("24:00", "27"),
];

/// Column and terminal of a setting that is a cell of the block's rows
/// (`Power3:` on a `LoadShed`: `Power`, 3).
pub fn row_setting<'a>(block_type: &str, param: &'a str) -> Option<(&'a str, usize)> {
    crate::rows::slot(block_type, param)?;
    let column = param.trim_end_matches(|c: char| c.is_ascii_digit());
    Some((column, param[column.len()..].parse().ok()?))
}

/// How many rows a block of this type has, 0 when it has none.
pub fn row_count(block_type: &str) -> usize {
    crate::rows::of(block_type).map_or(0, |r| r.count)
}

/// The words of a choice parameter for messages: `"a"`, `"b"` or `"c"`.
pub fn choice_list(choices: &[(&str, &str)]) -> String {
    let words: Vec<String> = choices.iter().map(|(w, _)| format!("\"{w}\"")).collect();
    match words.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// Attribute parameters that take text: a string, or a number written as one.
pub fn text_params(block_type: &str) -> &'static [&'static str] {
    match block_type {
        "DayTimer" => &["On", "Off", "Desc", "Hint"],
        "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterPUni" | "MeterPBi" => {
            &["PwrN", "Un1", "Un2", "Desc", "Hint"]
        }
        "MeterAbsSt" | "MeterPSt" => &["PwrN", "Un1", "Un2", "UnSt", "Desc", "Hint"],
        "EFM" => &["Un1", "Un2", "UnSt", "Desc", "Hint"],
        "Radio" => RADIO_TEXTS,
        "Radio2" | "StepSel" => RADIO2_TEXTS,
        "TextGenerator" => TEXT_NAMES,
        "MailGen" => &["Recipient", "Subject", "Message"],
        "CallGen" => &["Phone", "Message"],
        "SpotOpt" => &["Market", "Formula", "Unit", "Desc", "Hint"],
        "Wallbox" => &["PwrN", "Un1", "Un2", "Desc", "Hint"],
        "Ping" => &["Address", "Desc", "Hint"],
        "Logger" => &["Address"],
        "Mailer" => &["Recipient", "Subject"],
        "AlarmChain" => &["AlarmText", "EmergencyText", "Desc", "Hint"],
        "StatusMonitor" => STATUS_TEXTS,
        "LoadShed" | "EnergyManager2" => LOAD_TEXTS,
        t if DESC_TYPES.contains(&t) => &["Desc", "Hint"],
        _ => &[],
    }
}

/// The names and colors of a status monitor's states.
const STATUS_TEXTS: &[&str] = &[
    "State1", "State2", "State3", "State4", "State5", "State6", "State7", "State8", "State9",
    "State10", "State11", "Color1", "Color2", "Color3", "Color4", "Color5", "Color6", "Color7",
    "Color8", "Color9", "Color10", "Color11", "Desc", "Hint",
];
/// The names of the loads of a load manager or an energy manager.
const LOAD_TEXTS: &[&str] = &[
    "Load1", "Load2", "Load3", "Load4", "Load5", "Load6", "Load7", "Load8", "Load9", "Load10",
    "Load11", "Load12", "Desc", "Hint",
];
/// Which of the loads are analog.
const LOAD_BOOLS: &[&str] = &[
    "Analog1", "Analog2", "Analog3", "Analog4", "Analog5", "Analog6", "Analog7", "Analog8",
    "Analog9", "Analog10", "Analog11", "Analog12",
];

/// Text attribute parameters that may be empty. A save writes `On=""` and
/// `Off=""` on a day timer and an empty recipient and subject on a mailer,
/// and real configs have loggers without an address; an empty name or unit
/// is not seen. An empty `Desc` or `Hint` takes the text away
/// ([`omitted_value`]).
pub fn empty_ok(block_type: &str, param: &str) -> bool {
    matches!(
        (block_type, param),
        ("DayTimer", "On" | "Off")
            | ("Mailer", "Recipient" | "Subject")
            | ("Logger", "Address")
            | (_, "Desc" | "Hint")
    )
}

/// The member type a central block takes: LightController2 under a
/// CentralLight, AutoJalousie under a CentralShade, and so on. An `HvacAC` has
/// none: its AC blocks name it, not the other way round.
pub fn central_member_type(central_type: &str) -> Option<&'static str> {
    match central_type {
        "CentralLight" => Some("LightController2"),
        "CentralShade" => Some("AutoJalousie"),
        "CentralAlarm" => Some("Alarm"),
        "CentralGate" => Some("Door"),
        "CentralPresence" => Some("PresenceDetector"),
        "CentralRoofwindow" => Some("RoofWindow"),
        _ => None,
    }
}

/// Attributes Loxone Config keeps that the source does not claim, with
/// the reason. Binding one is refused by name.
pub fn unclaimed_reason(block_type: &str, attr: &str) -> Option<&'static str> {
    Some(match (block_type, attr) {
        (t, "rec") if central_member_type(t).is_some() => {
            "it is the member list; write it as `<slug>.members = (<slug>, …)`"
        }
        // Oracle session 48: the hidden refs of the members are wired into
        // the alarm's own inputs, and a save neither adds nor removes them.
        ("Alarm" | "SmokeAlarm", "Objects") => {
            "the alarm's members come with hidden refs wired into the block, \
             which Loxone Config creates; Lox Logic does not write them"
        }
        ("Alarm" | "SmokeAlarm", "CentralOut") => {
            "Loxone Config shows no field for it and its meaning is not documented"
        }
        ("EFM", "StatsType" | "Statistics") => {
            "the monitor always records statistics; how often is set in Loxone Config"
        }
        (t, "StatsType" | "StatsAutoDel" | "StatsAcc") if crate::statistics::has(t) => {
            "write what it records as `Statistics: on`; when old values are deleted and \
             differential recording are set in Loxone Config"
        }
        (t, "Statistics") if !crate::statistics::has(t) => {
            "Loxone Config offers no statistics on this type, or Lox Logic does not know them"
        }
        (
            "HeatIRoomController2",
            "SourceCap" | "custRU" | "custRI" | "srcName" | "PrioH" | "PrioC" | "Cap" | "DefFan"
            | "DefFanNP",
        ) => "its meaning is not documented, and real configs show too few values to tell",
        ("HeatIRoomController2", "UUIDTimer" | "Objects" | "linkC") => {
            "it names objects Loxone Config keeps for the block"
        }
        ("Irrigation", "TRK_MAX") => "Loxone Config shows no field for it",
        ("TpfController", "PRE") => {
            "its meaning is not documented, and real configs show too few values to tell"
        }
        ("VirtualIn", "MinChange" | "MinTime" | "ValOT" | "Idx") => {
            "Loxone Config shows no field for it and its meaning is not documented"
        }
        (
            "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterAbsSt" | "MeterPUni" | "MeterPBi"
            | "MeterPSt" | "Wallbox",
            "Rec",
        ) => {
            "it names the energy flow monitors the block is in; write them as \
             `<monitor>.meters = (<slug>, …)`"
        }
        ("Wallbox", "WBEM") => {
            "it names the wallbox manager; write it as `<manager>.wallboxes = (<slug>, …)`"
        }
        ("Mailer", "Cloud" | "SmtpServer" | "SmtpUser" | "SmtpPwd" | "SmtpSender") => {
            "a mail server and its password are set in Loxone Config; a mailer created from \
             source is a LOXONE Cloud Mailer, which needs none"
        }
        ("UserGroup", "User") => {
            "users and their groups are the Miniserver's; use `loxli user group` or the app"
        }
        ("UserGroup", "UserGroups") => "a group in a group is set in Loxone Config",
        ("UserGroup", "TwSL") => {
            "Loxone Config sets the Multi-Factor login of a group: its members can no longer use \
             FTP and the web services, and loxli is one of those"
        }
        ("Code16" | "Code8", "Task") => "every save writes `Task=\"1\"`; there is nothing to set",
        _ => return None,
    })
}

/// The value a save writes for an attribute when nothing is set. Decompile
/// leaves it out: the compile carries it anyway.
pub fn attr_save_default(block_type: &str, attr: &str) -> Option<&'static str> {
    match (block_type, attr) {
        ("Memory", "Tp") | ("PulseAt", "Typ") => Some("0"),
        ("DayTimer", "On" | "Off") => Some(""),
        ("TextGenerator", _) => TEXT_ATTRS.contains(&attr).then_some(""),
        ("Door", "CtrlType") => Some("0"),
        // What Loxone Config gives a new room and a new category.
        ("Place", "Icon") => Some(crate::logic::taxonomy::ROOM_ICON),
        ("Category", "Icon") => Some(crate::logic::taxonomy::CATEGORY_ICON),
        ("Ventilation" | "Leaf", "Exh") => Some("false"),
        ("AlarmChain", "AT" | "EST") | ("Ping", "Addr") => Some(""),
        ("Ventilation", "ACR") => Some("40"),
        ("VirtualIn", "Analog") => Some("false"),
        ("LoadShed", "opMode") => Some("0"),
        ("SpotOpt", "Fm") => Some("I1"),
        ("HeatIRoomController2", "ExT") => Some("3"),
        ("Alarm" | "SmokeAlarm", "Entries") => Some("40"),
        ("Irrigation", "TRK_NE") => Some("0"),
        ("Tracker", "Entries") => Some("10"),
        ("Tracker", "Rem") | ("Mailer", "Msg") => Some("false"),
        ("Mailer", "EnableSys") => Some("true"),
        ("Mailer", "SmtpSubject") => Some(""),
        ("Logger", "Address") => Some("/log/user.log"),
        ("CSysM", "sev") => Some("1"),
        _ => crate::rows::save_default(block_type, attr),
    }
}

/// Attribute parameters whose value is a time of day (`At: 19:00`),
/// stored as seconds since midnight. They take a time of day and nothing
/// else.
pub fn clock_params(block_type: &str) -> &'static [&'static str] {
    match block_type {
        "PulseAt" => &["At"],
        _ => &[],
    }
}

/// Whether `on`/`off` on this attribute parameter is stored as
/// `true`/`false`: on a [`bool_params`] entry, and on the value of a constant,
/// which may be a number as well.
pub fn takes_on_off(block_type: &str, param: &str) -> bool {
    bool_params(block_type).contains(&param) || crate::constant::is_value(block_type, param)
}

/// Attribute parameters stored as the text `true`/`false`: written
/// `on`/`off` in source, they take nothing else. Real configs (150)
/// hold no other value on any of them. Off is written two ways, see
/// [`omitted_when_off`].
pub fn bool_params(block_type: &str) -> &'static [&'static str] {
    match block_type {
        "VirtualIn" | "VirtualOutCmd" => &["Analog"],
        "AutoJalousie" => &["Sun"],
        "VirtualHttpInCmd" | "VirtualUdpInCmd" => {
            &["Signed", "Analog", "RangeCheck", "NoMonitoring"]
        }
        "VirtualOut" => &["CloseAfterSend"],
        "Place" | "Category" => &["UseFav"],
        "UserGroup" => &["NoStatusPush"],
        "AlarmClock" => &["AckRequired"],
        "Ventilation" | "Leaf" => &["Extract"],
        "HeatIRoomController2" => &["AllSources", "PwmOutputs", "SingleComfort", "NoMonitoring"],
        "Alarm" => &["SuppressOutputs"],
        "Tracker" => &["Remanence"],
        "Mailer" => &["SystemMessages", "MonitorService"],
        "LoadShed" | "EnergyManager2" => LOAD_BOOLS,
        _ => &[],
    }
}

/// Whether the parameter is `on` or `off` in source and nothing else: one
/// of [`bool_params`], or an app setting (`UseFav:`, `Visu:`).
pub fn is_switch(block_type: &str, param: &str) -> bool {
    bool_params(block_type).contains(&param)
        || (crate::app_entry::applies(block_type, param) && crate::app_entry::is_switch(param))
}

/// What `Statistics:` takes on a type, `None` for another parameter.
pub fn statistics_values(block_type: &str, param: &str) -> Option<&'static str> {
    crate::statistics::applies(block_type, param).then(|| crate::statistics::takes(block_type))
}

/// Whether the parameter is the icon the app shows, by its name
/// ([`crate::icons`]).
pub fn is_icon(block_type: &str, param: &str) -> bool {
    param == crate::app_entry::ICON
        && (crate::app_entry::applies(block_type, param)
            || crate::logic::taxonomy::TYPES.contains(&block_type))
}

/// What a room's or category's setting takes that is neither an icon nor one
/// of a list: its color, its area.
pub fn taxonomy_values(block_type: &str, param: &str) -> Option<&'static str> {
    crate::logic::taxonomy::takes(block_type, param).filter(|_| !is_icon(block_type, param))
}

/// Whether the parameter is a rating, 0 to 10 stars: an app setting, or a
/// room's or category's own.
pub fn is_rating(param: &str) -> bool {
    param == "Rating"
}

/// Whether a save writes this text-boolean attribute only when it is
/// on: an unticked box has no attribute, and a save drops an explicit
/// `"false"`, so `off` compiles to no attribute. That holds for every
/// [`bool_params`] entry except a VirtualIn's `Analog=`: a save writes
/// `Analog="false"` on a digital one, and adds it where it is missing
/// (corpus and Loxone Config 17.2, see loxone-format.md). A ventilation
/// block's `Exh=` is written either way (oracle sessions 104 and 107), and
/// so are the boxes of a tracker and a mailer (session 129).
pub fn omitted_when_off(block_type: &str, attr: &str) -> bool {
    !matches!(block_type, "VirtualIn" | "Tracker" | "Mailer")
        && attr_param(block_type, attr).is_some_and(|p| bool_params(block_type).contains(&p))
        && !matches!((block_type, attr), ("Ventilation" | "Leaf", "Exh"))
}

/// The numeric settings a save writes only when they are not 0: an
/// absent attribute is 0, and a save drops an explicit `"0"`.
const OMITTED_WHEN_ZERO: &[&str] = &[
    // A room's or category's stars (oracle session 95), a room's area and a
    // category's group (session 127).
    "Rating",
    "Sqm",
    "CatGroup",
    // A user group's rights.
    "Rights",
    "Denies",
    "SourceValLow",
    "DestValLow",
    "SourceValHigh",
    "DestValHigh",
    "MinVal",
    "MaxVal",
    "DefVal",
    "MinChange",
    "MinTime",
    "MaxTime",
    "ValOT",
    "ValORe",
    "ResetTime",
    "AverageTime",
    "Repeat",
    "RepeatRate",
    "CmdOnMethod",
    "Allowedtimeouts",
    "Port",
    "Channel",
    "ModbusAddress",
    "ModbusDataType",
    "ModbusCmd",
    "ModbusPollingCycle",
    "ModbusCoilQuantity",
    "DimmType",
    "Mode",
    "From",
    "To",
    "EasterOffset",
    "WeekDayInMonth",
];

/// Whether a save writes this numeric setting only when it is not 0, so
/// a bound 0 compiles to no attribute. That holds for every number the
/// source can set on a virtual input, a virtual or Modbus object, a
/// calendar entry and a physical input or output, except a Modbus
/// server's `Timeout=` (a save keeps `"0"`) and a virtual HTTP input's
/// `Poll=` and `Timeout=` (a save raises them to 10). Loxone Config
/// 17.2, and no real config holds `"0"` on any of them (see
/// loxone-format.md).
pub fn omitted_when_zero(block_type: &str, attr: &str) -> bool {
    let settable = block_type == "VirtualIn"
        || crate::settings::SETTING_TYPES.contains(&block_type)
        || crate::periphery::periphery(block_type).is_some_and(|p| {
            attr_param(block_type, attr).is_some_and(|name| p.settings.contains(&name))
        });
    settable && OMITTED_WHEN_ZERO.contains(&attr)
}

/// Whether a save writes this `Def=` on a block's connector. It writes
/// none at 0, so an absent `Def=` is 0 on every block type and a bound 0
/// compiles to no attribute. Loxone Config 17.2, and no real config holds
/// `Def="0"` on a connector (see loxone-format.md).
pub fn def_written(value: &str) -> bool {
    !is_zero(value)
}

/// Whether a setting's value is 0 as a number (`0`, `0.0`, `-0`).
pub fn is_zero(value: &str) -> bool {
    value.trim().parse::<f64>().is_ok_and(|v| v == 0.0)
}

/// Whether a save leaves out this attribute at this value: `off` on a
/// box of [`omitted_when_off`], 0 on a number of [`omitted_when_zero`].
/// An empty display name or hint text is no attribute either, like on every
/// block without one.
pub fn omitted_value(block_type: &str, attr: &str, value: &str) -> bool {
    (value == "false" && omitted_when_off(block_type, attr))
        || (is_zero(value) && omitted_when_zero(block_type, attr))
        || (value.is_empty() && matches!(attr, "Desc" | "NTXT"))
        || (block_type == "JoinWindowSensor" && attr == "PosW" && value == "0")
        // The green every room and category has.
        || (attr == "BkColor" && value == "141,255,112")
        || (matches!(
            (block_type, attr),
            ("CallGen", "Lng")
                | ("SpotOpt", "Mod" | "Int")
                | ("LoadShed", "pmLd")
                | ("Heatmixer2", "Cool")
                | ("Wallbox", "P1" | "P2")
                | ("Ping" | "Alarm", "WaitAfterRestart")
        ) && is_zero(value))
        || crate::rows::omitted(block_type, attr, value)
}

/// The connectors Loxone Config hides at the block's current settings, and
/// what shows them. A save drops a wire into a hidden connector and keeps a
/// value on it (oracle session 103). `attr` reads the block's attributes.
pub fn hidden_ports<'a>(
    block_type: &str,
    attr: impl Fn(&str) -> Option<&'a str>,
) -> Option<(&'static [&'static str], &'static str)> {
    match block_type {
        "Door" if attr("CtrlType").is_none_or(|v| v == "0") => Some((
            &["PulseHigh", "PulseLow"],
            "on a gate with `Connection: \"direct\"`. Set `Connection: \"controller\"`",
        )),
        "AlarmClock" if attr("Dev").is_none_or(str::is_empty) => Some((
            &[
                "BrightInact",
                "BrightAct",
                "ParWakeAlarmSound",
                "ParWakeAlarmVolume",
                "ParWakeAlarmSloping",
            ],
            "on an alarm clock without a Touch Nightlight. Assign one in Loxone Config",
        )),
        _ => None,
    }
}

/// What a Loxone Config save writes instead of `value`, and the rule it
/// follows, or `None` when a save keeps the value. `digital` says whether
/// a `VirtualIn` is digital. Loxone Config 17.2 (see loxone-format.md):
///
/// - A virtual HTTP input's `Poll`, `Timeout` and `Allowedtimeouts` are
///   32-bit whole numbers: a fraction is cut off, a larger number wraps.
///   `Poll` then goes up to 10 and down to 604800, `Timeout` up to 10.
/// - A virtual UDP command's `MaxTime` and `ValOT` are 32-bit whole
///   numbers the same way, with no bounds.
/// - A digital `VirtualIn` has `MaxVal` 1 and `MinVal` 0.
pub fn save_rewrite(
    block_type: &str,
    attr: &str,
    value: &str,
    digital: bool,
) -> Option<(String, &'static str)> {
    let (written, rule) = match (block_type, attr) {
        ("VirtualHttpIn", "Poll" | "Timeout" | "Allowedtimeouts") => {
            let v = value.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
            // Cut to a whole number, then to 32 bits, as the save does.
            let n = (v.trunc() as i64) as i32;
            match attr {
                "Poll" => (
                    n.clamp(10, 604_800),
                    "a virtual HTTP input polls in whole seconds, from 10 to 604800",
                ),
                "Timeout" => (
                    n.max(10),
                    "a virtual HTTP input's timeout is whole milliseconds, at least 10",
                ),
                _ => (n, "allowed timeouts are a whole number"),
            }
        }
        ("VirtualUdpInCmd", "MaxTime" | "ValOT") => {
            let v = value.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
            let n = (v.trunc() as i64) as i32;
            match attr {
                "MaxTime" => (
                    n,
                    "a virtual UDP command's receive timeout is whole milliseconds",
                ),
                _ => (n, "`ValOT` is a whole number"),
            }
        }
        ("VirtualIn", "MaxVal") if digital => (1, "a digital VirtualIn's range is 0 to 1"),
        ("VirtualIn", "MinVal") if digital => (0, "a digital VirtualIn's range is 0 to 1"),
        _ => return None,
    };
    let same = match attr {
        "MinVal" | "MaxVal" => value.trim().parse::<f64>().ok() == Some(f64::from(written)),
        _ => value.trim() == written.to_string(),
    };
    (!same).then(|| (written.to_string(), rule))
}

/// The compile error for a value a save rewrites ([`save_rewrite`]):
/// `value` as compiled, `source` as written (`4.5ms`).
pub fn save_rewrite_error(
    slug: &str,
    block_type: &str,
    attr: &str,
    (value, source): (&str, &str),
    digital: bool,
) -> Option<String> {
    // A save keeps any whole number, but the pane has two choices.
    if (block_type, attr) == ("VirtualUdpInCmd", "ValOT") && !matches!(value.trim(), "0" | "1") {
        return Some(format!(
            "block `{slug}`: `{attr}: {source}` is not a choice. Write 0 (after the timeout the \
             value is `DefVal:`) or 1 (it stays as it was)"
        ));
    }
    let (written, rule) = save_rewrite(block_type, attr, value, digital)?;
    Some(format!(
        "block `{slug}`: `{attr}: {source}`: {rule}, so a Loxone Config save turns it into \
         `{attr}: {written}`. Write that instead."
    ))
}

/// The characters a Loxone Config save turns into `_` in the title of an
/// object of `block_type`, or `None` where the title is not checked: a page
/// and a Modbus server keep any title, and types no oracle run has saved are
/// left alone. Loxone Config 17.2 (see loxone-format.md, *Titles a save
/// rewrites*).
pub(crate) fn title_underscored(block_type: &str) -> Option<&'static [char]> {
    match block_type {
        "Mode" => Some(&['%', ',', ':', ';', '=', '|']),
        "CalendarEntry" => Some(&['%', '/', '<', '|']),
        "LightController2" => Some(&['%', '|']),
        "ModbusServer" | "TpfController" | "NfcCodeTouch" | "Intercom" => None,
        t if t == "Actor" || BUILTIN_TYPES.contains(&t) => Some(&['%', '<', '|']),
        _ => None,
    }
}

/// What a Loxone Config save writes for the title `title` of an object of
/// `block_type`, or `None` when it keeps the title. An empty result means
/// the save leaves the object without a title. Loxone Config 17.2:
///
/// - `{` and `}` go, and so do a tab and a line break.
/// - Each space or tab at either end becomes `_` (checked after the braces
///   go: `"{ a}"` is written `"_a"`).
/// - The type's characters ([`title_underscored`]) become `_`: `%`, `<`
///   and `|` on most objects.
///
/// An empty title is not handled here: a save names the object
/// `noname <UUID>`.
pub fn title_save_rewrite(block_type: &str, title: &str) -> Option<String> {
    let underscored = title_underscored(block_type)?;
    let kept: Vec<char> = title.chars().filter(|c| !matches!(c, '{' | '}')).collect();
    let end = |c: &char| matches!(c, ' ' | '\t');
    let lead = kept.iter().take_while(|c| end(c)).count();
    let trail = kept[lead..].iter().rev().take_while(|c| end(c)).count();
    let mut written = String::with_capacity(title.len());
    for (i, &c) in kept.iter().enumerate() {
        match c {
            _ if i < lead || i >= kept.len() - trail => written.push('_'),
            '\t' | '\n' | '\r' => {}
            c if underscored.contains(&c) => written.push('_'),
            c => written.push(c),
        }
    }
    (written != title).then_some(written)
}

/// The container a block type lives in when it is not drawn on a page:
/// a minted object of such a type is appended to the base's one
/// element of that type, never placed, and never governed by `page`.
pub fn container_type(block_type: &str) -> Option<&'static str> {
    match block_type {
        "VirtualIn" => Some("VirtualInCaption"),
        t => crate::periphery::folder(t),
    }
}

/// An object of the object tree rather than a page block: a virtual input,
/// or a virtual device, Modbus device or one of their I/Os.
/// Never placed, never governed by `page`.
pub fn object_tree(block_type: &str) -> bool {
    container_type(block_type).is_some() || crate::periphery::periphery(block_type).is_some()
}

/// Per-type GUI-owned attributes beyond the global
/// [`crate::doc::GUI_OWNED_ATTRS`]: re-emitted verbatim from the base so a
/// GUI save converges. A VirtualIn's input-dialog settings — `IName=` its
/// `VI<n>` designation (minted once, then the GUI's), `Desc=`, `ValOT=`,
/// `MinChange=`/`MinTime=` change filters, `EnVal=`, `DefOnFirstStart=`,
/// `Idx=` — and the value range the source may also bind (a binding is a
/// claim, as with `Code=`).
pub fn carried_attrs(block_type: &str) -> &'static [&'static str] {
    match block_type {
        "VirtualIn" => &[
            "IName",
            "Desc",
            "ValOT",
            "MinVal",
            "MaxVal",
            "DefVal",
            "MinChange",
            "MinTime",
            "EnVal",
            "DefOnFirstStart",
            "Idx",
        ],
        // The house-control batch: every attribute the corpus and the
        // house show on these types beyond the global set — settings of
        // the GUI's block dialogs (history sizes, unit texts, output
        // names, answer texts), UUID lists the dialogs maintain
        // (`Objects=` the members of an alarm or a room controller,
        // `UUIDTimer=`/`SpCdUuid=` the ids of a child), and the device
        // binding of a block a device carries (`Ref=`, see
        // `adopt_only`). Carried, never authored: none of them changes
        // what a declared wire or parameter means.
        "HeatIRoomController2" => &[
            "UUIDTimer",
            "AllS",
            "AQDig",
            "ComfHC",
            "SourceCap",
            "DMtc",
            "ExT",
            "custRU",
            "custRI",
            "srcName",
            "Objects",
            "PrioH",
            "PrioC",
            "Cap",
            "linkC",
            "DefFan",
            "DefFanNP",
        ],
        "Irrigation" => &["TRK_NE", "TRK_MAX"],
        "Alarm" => &[
            "Entries",
            "CentralOut",
            "WaitAfterRestart",
            "SuppressQ",
            "Objects",
        ],
        "SmokeAlarm" => &["Entries", "CentralOut", "Objects", "ST"],
        "EFM" => &["UnSt", "Un1", "Un2"],
        // The virtual status dialog: text output, the blocks it is linked to.
        "StateV" => &["Tx", "linkC"],
        // A search pattern of the pulse-by dialog (corpus values such as
        // `*10001*`); where its other three patterns go is unknown.
        "PulseBy" => &["WTA"],
        // The output names of the *Edit outputs* dialog.
        "Radio" => RADIO_ATTRS,
        "Radio2" | "StepSel" => RADIO2_ATTRS,
        "TextGenerator" => TEXT_ATTRS,
        // Its option in the pane, unknown to the source.
        "Ramp" => &["Fix"],
        // The dialogs of the home batch: the Touch Nightlight a clock runs on
        // (`Dev=`) and the blocks it is linked to.
        "AlarmClock" => &["Dev", "linkC", "NeedsAck"],
        "Door" => &["T5Side", "CtrlType"],
        "WindowsMonitor" => &["iObj"],
        "JoinWindowSensor" => &["PosW", "PosT"],
        // The presence sensors assigned to the block, and its history.
        "PresenceDetector" => &["DEVS", "TRK_NE", "TRK_MAX"],
        "AcControl" => &[
            "linkC", "Objects", "namV", "FsAm", "DefTemp", "DefFan", "DefTempM", "DefAir", "SilM",
            "TTC", "cap",
        ],
        "Ventilation" => &["cCap", "cC", "Modes", "Exh", "ACR"],
        "PVProductionForecast" => &["Pwr"],
        // The history size, the texts of the log, and the objects and status
        // monitors the block sums up.
        "StatusMonitor" => &["TRK_NE", "TRK_MAX", "linkC", "Objects"],
        "LoadShed" => &["opMode", "pmI", "pmLd", "linkC"],
        "EnergyManager2" => &["linkC"],
        // The mailer: absent for Loxone's own, else `1` with a server.
        "MailGen" => &["Mlr", "Rcp", "Sbj", "Msg"],
        "CallGen" => &["Lng", "Tel", "Msg"],
        // `Sec`: the second of the day the prices are fetched at.
        "SpotOpt" => &[
            "Un",
            "Mod",
            "EpxM",
            "Sec",
            "Int",
            "Fm",
            "StatsType",
            "linkC",
        ],
        // *Window Type* is the element's second `Type=` ([`crate::xml::Attr`]).
        // Loxone Config 17.3 writes it and forgets it when it opens the file
        // again (oracle session 107), so the source does not offer it.
        "RoofWindow" => &["Type#2", "linkC"],
        // Its manager (`Rec=`, `WBEM=`), the metering options and the number
        // of messages.
        "Wallbox" => &[
            "PwrN", "Un1", "Un2", "Rec", "WBEM", "P1", "P2", "Acum", "NoIvp", "TRK_NE", "TRK_MAX",
            "linkC",
        ],
        "WBEM" | "CentralAlarm" | "CentralPresence" | "CentralRoofwindow" | "Heatmixer" => {
            &["linkC"]
        }
        "CentralGate" => &["T5Side", "linkC"],
        "HvacAC" => &["cCap", "linkC"],
        // The Leaf the block drives (`Dev=`) and the direction of its air.
        "Leaf" => &["cCap", "Exh", "Dir", "Dev", "linkC"],
        "MailBox" => &["TE", "SpecialStateDeviceState", "linkC"],
        "Ping" => &["Addr", "WaitAfterRestart"],
        "AlarmChain" => &["AT", "EST"],
        // The heating controller an "inherit" follows.
        "Heatmixer2" => &["Cool", "HVAC"],
        "TpfController" => &["PRE"],
        "NfcCodeTouch" => &["Ref", "SpCdUuid", "OStr", "HSize", "AP", "NAUTT"],
        // `bpv` is set in the app's Intercom settings (live custom change,
        // firmware 17.3, 2026-12-12: `bpv="true"`, its meaning unknown).
        "Intercom" => &[
            "Ref", "Objects", "ans", "OutName1", "OutName2", "OutName3", "bpv",
        ],
        // The meter dialog: units, recording and statistics settings, the
        // storage's level cap, an EFM member's `NOEFM`.
        "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterAbsSt" | "MeterPUni" | "MeterPBi"
        | "MeterPSt" => &[
            "PwrN",
            "Un1",
            "Un2",
            "UnSt",
            "Rec",
            "StatsType",
            "NOEFM",
            "NoIvp",
            "MaxLvl",
        ],
        _ => &[],
    }
}

/// Per-type GUI-owned child elements beyond the global
/// [`crate::doc::GUI_OWNED_CHILDREN`], carried verbatim: the irrigation
/// zones (`<zone nm=…>`), the room controller's heating schedule
/// (`<Timer>` with its `<Entry>` rows), the energy flow monitor's node
/// tree (`<root>`/`<nd>`), statistics groups (`<statGrp>`) and the
/// meters it creates for itself (nested `<C>`), and an NFC Code Touch's
/// access codes (nested `<C Type="Keycode">`). A nested `<C>` keeps its
/// UUIDs: the rebuild re-emits the subtree as the base holds it.
pub fn carried_children(block_type: &str) -> &'static [&'static str] {
    match block_type {
        "HeatIRoomController2" => &["Timer"],
        "Irrigation" => &["zone"],
        "EFM" => &["root", "statGrp", "C"],
        "NfcCodeTouch" => &["C"],
        // The alarm entries (`<AlarmClock Name=… Time=…>`), set in the app.
        "AlarmClock" => &["AlarmClock"],
        // The modes, fan speeds and air directions the unit offers.
        "AcControl" => &["MO", "FS", "AF"],
        // Their rows ([`crate::rows`]).
        "StatusMonitor" => &["State"],
        "LoadShed" | "EnergyManager2" => &["Load"],
        // The statistics groups the meter records into (Statistics V2).
        "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterAbsSt" | "MeterPUni" | "MeterPBi"
        | "MeterPSt" | "SpotOpt" => &["statGrp"],
        // The charging modes, set in the *Configuration* dialog.
        "Wallbox" => &["Modes", "statGrp"],
        // The wallboxes and the fuses they share.
        "WBEM" => &["root"],
        // What the fan offers a room controller as a source.
        "Leaf" => &["OSet"],
        _ => &[],
    }
}

/// What a Loxone Config save gives a block minted from source, as far as its
/// app entry names it (oracle sessions 134 and 135): UUIDs, minted once and pinned in
/// the lock, and child elements. A block the base carries keeps its own.
#[derive(Debug, Clone, Copy)]
pub struct SaveDefaults {
    /// The number of special states (`SpStates=`)
    pub special: usize,
    /// Further attributes of UUIDs with their number, in front of the
    /// special states
    pub lists: &'static [(&'static str, usize)],
    /// The tree of an energy flow monitor (`<root>`), empty and with a UUID
    /// of its own
    pub root: bool,
    /// Shown in the app without a setting that says so (`<IoData Visu>`)
    pub shown: bool,
    /// The history the app keeps, in entries (`<COHist TRK_NE=>`, the last
    /// child)
    pub history: Option<&'static str>,
}

impl SaveDefaults {
    /// How many UUIDs the block gets.
    pub fn uuids(&self) -> usize {
        self.special + self.lists.iter().map(|(_, n)| n).sum::<usize>() + usize::from(self.root)
    }
}

/// The value a new block gets for a setting the source leaves out, where a
/// save adds none and the block is of little use without it. Every meter in
/// the real configs shows its power in kW; without `Un1=` the app shows the
/// bare number.
pub fn mint_default(block_type: &str, attr: &str) -> Option<&'static str> {
    match (block_type, attr) {
        (
            "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterAbsSt" | "MeterPUni" | "MeterPBi"
            | "MeterPSt" | "Wallbox",
            "Un1",
        ) => Some("<v.3>kW"),
        ("EFM", "UnSt") => Some("<v>%"),
        ("EFM", "Un1") => Some("<v.3>kW"),
        ("EFM", "Un2") => Some("<v.1>kWh"),
        _ => None,
    }
}

/// The [`SaveDefaults`] of a type at a block version, `None` for one that
/// gets nothing its entry names. The number of special states belongs to the
/// version: a save of 17.3 gives a smoke alarm nine, one of 16.1 eight. The
/// first types here had the same number in every version Lox Logic writes,
/// the others get theirs from 179 (Loxone Config 17.3) on.
pub fn save_defaults(block_type: &str, version: &str) -> Option<SaveDefaults> {
    const KEPT: &str = "20";
    const EMPTY: &str = "0";
    let (special, history) = match block_type {
        "Alarm" => (9, None),
        "AutoJalousie" => (7, Some(KEPT)),
        "CentralLight" => (1, Some(EMPTY)),
        "CentralShade" => (2, Some(EMPTY)),
        "DayTimer" => (2, None),
        "PulseAt" => (3, None),
        "PushButton" => (3, Some(EMPTY)),
        "PButtonT" => (0, Some(EMPTY)),
        _ if version != "179" => return None,
        "AcControl" => (7, Some(KEPT)),
        "AlarmClock" => (14, None),
        "CentralAlarm" | "CentralGate" | "CentralRoofwindow" => (1, Some(EMPTY)),
        "CentralPresence" => (0, Some(EMPTY)),
        "Door" => (2, Some(KEPT)),
        // It gets a special state with each meter.
        "EFM" => (0, None),
        "EnergyManager2" => (1, Some(KEPT)),
        "HeatIRoomController2" => (21, Some(KEPT)),
        "HourCounter" => (2, None),
        "HvacAC" => (15, None),
        "Irrigation" | "MailBox" => (3, None),
        "Leaf" | "Ventilation" => (12, None),
        "LightController2" => (17, Some(KEPT)),
        "LoadShed" => (5, None),
        "MultiFuncSW" | "PushDimmer" | "StairwayLS" => (2, Some(EMPTY)),
        "PVProductionForecast" | "PresenceDetector" => (5, None),
        "PushButton2" | "PushButton2Sel" | "PushButtonSel" | "Radio" | "Radio2" | "StepSel" => {
            (0, Some(EMPTY))
        }
        "RoofWindow" | "StatusMonitor" | "WBEM" => (1, Some(KEPT)),
        "SmokeAlarm" => (9, None),
        "SpotOpt" => (4, None),
        "Wallbox" => (15, None),
        "WindowsMonitor" => (2, None),
        _ => return None,
    };
    Some(SaveDefaults {
        special,
        lists: match block_type {
            "LightController2" => &[("uuidSeqencing", 20), ("uuidSeqenceIx", 20)],
            "HeatIRoomController2" => &[("UUIDTimer", 1)],
            _ => &[],
        },
        root: block_type == "EFM",
        shown: block_type == "AutoJalousie",
        history,
    })
}

/// Builtin types that are adopted but never minted: a block a device
/// carries — the Code Touch's and the Intercom's (bound by `Ref=`), and
/// the Touch Pure Flex's controller — exists because Loxone Config paired
/// the device. The source owns its parameters and wires once adopted;
/// creating one stays with Loxone Config.
pub fn adopt_only(block_type: &str) -> bool {
    matches!(block_type, "NfcCodeTouch" | "Intercom" | "TpfController")
}

/// Message parameters per block type: the `<LoggerMailer>` child of
/// an `OutputRefLM` holds what a notification says when its input turns
/// on (`On=`) and off (`Off=`), and the least time between two messages
/// (`MinimumTime=`, milliseconds in the XML, seconds in the source like every
/// duration). They bind like attribute parameters and never take a wire.
pub fn message_params(block_type: &str) -> &'static [&'static str] {
    match block_type {
        "OutputRefLM" => &["On", "Off", "MinimumTime"],
        _ => &[],
    }
}

/// Circuit parameters of a LightController2: `Circuit<n>:` declares the
/// kind of the circuit behind output `AQ<n>`, as the mood editor's
/// *Lichtkreise* tab sets it. A controller has 18 circuits (`AQ1` …
/// `AQ18`).
pub const CIRCUIT_PARAMS: &[&str] = &[
    "Circuit1",
    "Circuit2",
    "Circuit3",
    "Circuit4",
    "Circuit5",
    "Circuit6",
    "Circuit7",
    "Circuit8",
    "Circuit9",
    "Circuit10",
    "Circuit11",
    "Circuit12",
    "Circuit13",
    "Circuit14",
    "Circuit15",
    "Circuit16",
    "Circuit17",
    "Circuit18",
];

/// The circuit number `Circuit<n>:` declares on `block_type`, if it is a
/// circuit parameter.
pub fn circuit_param(block_type: &str, key: &str) -> Option<usize> {
    if block_type != "LightController2" || !CIRCUIT_PARAMS.contains(&key) {
        return None;
    }
    key.strip_prefix("Circuit")?.parse().ok()
}

/// Circuit name parameters of a LightController2: `CircuitName<n>:` gives
/// the circuit `Circuit<n>:` declares its name, as typing one into the mood
/// editor does.
pub const CIRCUIT_NAME_PARAMS: &[&str] = &[
    "CircuitName1",
    "CircuitName2",
    "CircuitName3",
    "CircuitName4",
    "CircuitName5",
    "CircuitName6",
    "CircuitName7",
    "CircuitName8",
    "CircuitName9",
    "CircuitName10",
    "CircuitName11",
    "CircuitName12",
    "CircuitName13",
    "CircuitName14",
    "CircuitName15",
    "CircuitName16",
    "CircuitName17",
    "CircuitName18",
];

/// The circuit number `CircuitName<n>:` names on `block_type`, if it is a
/// circuit name parameter.
pub fn circuit_name_param(block_type: &str, key: &str) -> Option<usize> {
    if block_type != "LightController2" || !CIRCUIT_NAME_PARAMS.contains(&key) {
        return None;
    }
    key.strip_prefix("CircuitName")?.parse().ok()
}

/// The circuit kinds source can declare and the mood prefix each stores
/// (`Q<n> >> 28`): the editor's *Schalter*, *Dimmer 0-100%* and
/// *Lumitech DMX*.
pub const CIRCUIT_KINDS: &[(&str, u32)] = &[
    ("switch", 0),
    ("dimmer", DIMMER_PREFIX),
    ("lumitech", LUMITECH_PREFIX),
];

/// The mood prefix of a Lumitech circuit: its output carries the mood's
/// colour value, packed like the mood, for logic to read.
pub const LUMITECH_PREFIX: u32 = 5;

/// The mood prefix of a dimmer circuit.
pub const DIMMER_PREFIX: u32 = 1;

/// Attribute parameters holding program text — the only bindings that
/// take a `file("…")` value: a PicoC program is hundreds of lines,
/// which the line-oriented Lox Logic cannot hold inline.
pub fn file_params(block_type: &str) -> &'static [&'static str] {
    match block_type {
        "Code16" => &["Code"],
        _ => &[],
    }
}

/// The unit a port's value is in, as far as a suffixed value is concerned.
/// Known only where Loxone's documentation states one
/// (`port_meta`); an undocumented port keeps the default reading:
/// time suffixes scale into seconds, `%`/`K` are annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortUnit {
    Milliseconds,
    Seconds,
    Minutes,
    Percent,
    Kelvin,
    Degrees,
    /// A documented unit Lox Logic has no suffix for (`mm`, `lux`, …).
    Other(&'static str),
}

impl PortUnit {
    pub fn describe(self) -> String {
        match self {
            PortUnit::Milliseconds => "milliseconds".into(),
            PortUnit::Seconds => "seconds".into(),
            PortUnit::Minutes => "minutes".into(),
            PortUnit::Percent => "percent".into(),
            PortUnit::Kelvin => "kelvin".into(),
            PortUnit::Degrees => "degrees".into(),
            PortUnit::Other(u) => format!("`{u}`"),
        }
    }
}

/// The documented unit of a block type's port, if any.
pub fn port_unit(block_type: &str, port: &str) -> Option<PortUnit> {
    let unit = crate::port_meta::port_meta(block_type, port)?.unit?;
    // `port_meta` takes the source name or the key.
    Some(match unit {
        "ms" => PortUnit::Milliseconds,
        "s" => PortUnit::Seconds,
        "min" => PortUnit::Minutes,
        "%" => PortUnit::Percent,
        "K" => PortUnit::Kelvin,
        "°" => PortUnit::Degrees,
        other => PortUnit::Other(other),
    })
}

/// Verified port tables for the block types the compiler may create.
/// Order = connector-index order. Each spec carries the connector key
/// and the source name of the port ([`crate::port_names`]). The table
/// holds every verified version's connectors; [`builtin_at`] gives the
/// ones of one version.
pub fn builtin(block_type: &str) -> Option<&'static [PortSpec]> {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};
    static NAMED: OnceLock<Mutex<BTreeMap<String, &'static [PortSpec]>>> = OnceLock::new();
    let cache = NAMED.get_or_init(Default::default);
    if let Some(specs) = cache.lock().expect("port table").get(block_type) {
        return Some(specs);
    }
    let raw = builtin_raw(block_type)?;
    let named: Vec<PortSpec> = raw
        .iter()
        .map(|s| PortSpec {
            name: crate::port_names::name_of(block_type, s.key),
            ..*s
        })
        .collect();
    let leaked: &'static [PortSpec] = Box::leak(named.into_boxed_slice());
    cache
        .lock()
        .expect("port table")
        .insert(block_type.to_string(), leaked);
    Some(leaked)
}

/// The ports of [`builtin`] that a block at `version` (`V=`) has.
pub fn builtin_at(block_type: &str, version: &str) -> Option<Vec<PortSpec>> {
    Some(
        builtin(block_type)?
            .iter()
            .filter(|s| s.in_version(version))
            .copied()
            .collect(),
    )
}

/// The port tables as written: connector keys only.
fn builtin_raw(block_type: &str) -> Option<&'static [PortSpec]> {
    match block_type {
        "And" | "Or" => Some(GATE),
        "Not" => Some(NOT),
        "Equal" | "NotEqual" | "Greater" | "GreaterEqual" | "Less" | "LessEqual" => Some(CMP),
        "Formula" => Some(FORMULA),
        "Monoflop" => Some(MONOFLOP),
        "PulseGen" => Some(PULSE_GEN),
        "AnalogThresholdTrigger" => Some(THRESHOLD),
        "Memory" => Some(MEMORY),
        "PushButton" => Some(PUSH_BUTTON),
        "PButtonT" => Some(PBUTTON_T),
        "AutoJalousie" => Some(AUTO_JALOUSIE),
        "PulseAt" => Some(PULSE_AT),
        "DayTimer" => Some(DAY_TIMER),
        "LightController2" => Some(LIGHT_CONTROLLER2),
        "Switch2Button" => Some(SWITCH2_BUTTON),
        "CentralShade" => Some(CENTRAL_SHADE),
        "CentralLight" => Some(CENTRAL_LIGHT),
        "Code16" => Some(CODE16),
        "OnPulseDelay" => Some(ON_PULSE_DELAY),
        "OffDelay" | "OnDelay" => Some(OFF_DELAY),
        "StairwayLS" => Some(STAIRWAY_LS),
        "EdgeDetection" => Some(EDGE_DETECTION),
        "AnalogMultiplexer2" => Some(ANALOG_MULTIPLEXER2),
        "SRFlipFlop" => Some(SR_FLIP_FLOP),
        "State" => Some(STATE),
        "StateV" => Some(STATE_V),
        "WipingRelay" => Some(WIPING_RELAY),
        "Mult" | "Add" | "Sub" | "Div" => Some(ARITH2),
        "Avg" => Some(AVG),
        "Int" => Some(INT),
        "UpDownCounter" => Some(UP_DOWN_COUNTER),
        "HourCounter" => Some(HOUR_COUNTER),
        "Counter" => Some(COUNTER),
        "PulseBy" => Some(PULSE_BY),
        "AMemory" => Some(A_MEMORY),
        "Xor" => Some(GATE),
        "Add4" | "Average" => Some(ARITH4),
        "Minmax" => Some(MINMAX),
        "TimeMinmax" => Some(TIME_MINMAX),
        "OnOffDelay" => Some(ON_OFF_DELAY),
        "AnalogScaler" => Some(ANALOG_SCALER),
        "AnalogStepper" => Some(ANALOG_STEPPER),
        "LongClick" => Some(LONG_CLICK),
        "MultiClick" => Some(MULTI_CLICK),
        "Heatcurve" => Some(HEATCURVE),
        "Radio" => Some(RADIO),
        "Radio2" => Some(RADIO2),
        "PushDimmer" => Some(PUSH_DIMMER),
        "AlarmClock" => Some(ALARM_CLOCK),
        "Door" => Some(DOOR),
        "WindowsMonitor" => Some(WINDOWS_MONITOR),
        "JoinWindowSensor" => Some(JOIN_WINDOW_SENSOR),
        "PresenceDetector" => Some(PRESENCE_DETECTOR),
        "AcControl" => Some(AC_CONTROL),
        "Ventilation" => Some(VENTILATION),
        "PVProductionForecast" => Some(PV_PRODUCTION_FORECAST),
        "MeterPUni" => Some(METER_P_UNI),
        "MeterPBi" => Some(METER_P_BI),
        "MeterPSt" => Some(METER_P_ST),
        "StatusMonitor" => Some(STATUS_MONITOR),
        "LoadShed" => Some(LOAD_SHED),
        "EnergyManager2" => Some(ENERGY_MANAGER2),
        "SpotOpt" => Some(SPOT_OPT),
        "AMinmax" => Some(A_MINMAX),
        "AnalogMultiplexer" => Some(ANALOG_MULTIPLEXER),
        "AnalogComparator" => Some(ANALOG_COMPARATOR),
        "AnalogDiffTrigger" => Some(ANALOG_DIFF_TRIGGER),
        "AnalogWatchdog" => Some(ANALOG_WATCHDOG),
        "PWM" => Some(PWM),
        "Validator" => Some(VALIDATOR),
        "PushButton2" => Some(PUSH_BUTTON2),
        "PushButtonSel" => Some(PUSH_BUTTON_SEL),
        "PushButton2Sel" => Some(PUSH_BUTTON2_SEL),
        "StepSel" => Some(STEP_SEL),
        "MultiFuncSW" => Some(MULTI_FUNC_SW),
        "PI" => Some(PI_CONTROLLER),
        "PID" => Some(PID_CONTROLLER),
        "Ramp" => Some(RAMP),
        "DewPoint" => Some(DEW_POINT),
        "BinDecoder" => Some(BIN_DECODER),
        "BinEncoder" => Some(BIN_ENCODER),
        "Shift" => Some(SHIFT),
        "Sequencer" => Some(SEQUENCER),
        "FlipFlop" => Some(FLIP_FLOP),
        "RSFlipFlop" => Some(RS_FLIP_FLOP),
        "Mod" => Some(MOD),
        "RandomGen" => Some(RANDOM_GEN),
        "Rand" => Some(RAND),
        "RetOnDelay" => Some(RET_ON_DELAY),
        "TextGenerator" => Some(TEXT_GENERATOR),
        "MailGen" => Some(MAIL_GEN),
        "CallGen" => Some(CALL_GEN),
        "RoofWindow" => Some(ROOF_WINDOW),
        "Wallbox" => Some(WALLBOX),
        "WBEM" => Some(WBEM),
        "ToiletFan" => Some(TOILET_FAN),
        "MailBox" => Some(MAIL_BOX),
        "Ping" => Some(PING),
        "AlarmChain" => Some(ALARM_CHAIN),
        "EdgeWipingRelay" => Some(EDGE_WIPING_RELAY),
        "Leaf" => Some(LEAF),
        "Wind" => Some(WIND),
        "Heatmixer" => Some(HEATMIXER),
        "Heatmixer2" => Some(HEATMIXER2),
        "CentralAlarm" => Some(CENTRAL_ALARM),
        "CentralGate" => Some(CENTRAL_GATE),
        "CentralPresence" => Some(CENTRAL_PRESENCE),
        "CentralRoofwindow" => Some(CENTRAL_ROOFWINDOW),
        "HvacAC" => Some(HVAC_AC),
        "HeatIRoomController2" => Some(HEAT_I_ROOM_CONTROLLER2),
        "Irrigation" => Some(IRRIGATION),
        "Alarm" => Some(ALARM),
        "SmokeAlarm" => Some(SMOKE_ALARM),
        "EFM" => Some(EFM),
        "TpfController" => Some(TPF_CONTROLLER),
        "NfcCodeTouch" => Some(NFC_CODE_TOUCH),
        "Intercom" => Some(INTERCOM),
        "MeterDig" => Some(METER_DIG),
        "MeterAbsUni" => Some(METER_ABS_UNI),
        "MeterAbsBi" => Some(METER_ABS_BI),
        "MeterAbsSt" => Some(METER_ABS_ST),
        "InputRef" => Some(INPUT_REF),
        "OutputRef" | "OutputRefLM" => Some(OUTPUT_REF),
        "VirtualIn" => Some(VIRTUAL_IN),
        t => crate::periphery::periphery(t).map(|p| p.ports),
    }
}

/// Direction evidence for one port key of one block type, accumulated over
/// every occurrence in a document (or, after [`merge`], a whole corpus).
#[derive(Debug, Clone, Default, Serialize)]
pub struct ObservedPort {
    /// Connector index from the port UUID (when consistent across
    /// occurrences; `None` if never seen or conflicting — `index_conflict`
    /// distinguishes the two).
    pub index: Option<u8>,
    /// Two occurrences carried different connector indexes.
    pub index_conflict: bool,
    /// Occurrences where this port had incoming `<In>` wires → it is an input.
    pub wired_as_sink: u32,
    /// Occurrences where this port was referenced as a wire source → output.
    pub wired_as_source: u32,
    /// Occurrences carrying a `Def=` value → parameter-like.
    pub has_def: u32,
    pub occurrences: u32,
}

impl ObservedPort {
    /// Best direction guess from the evidence, if any.
    pub fn inferred_dir(&self) -> Option<PortDir> {
        match (self.wired_as_sink, self.wired_as_source) {
            (0, 0) if self.has_def > 0 => Some(PortDir::Param),
            (0, 0) => None,
            (s, o) if s >= o => Some(PortDir::Input),
            _ => Some(PortDir::Output),
        }
    }
}

/// Block type → port key → accumulated evidence.
pub type Observations = BTreeMap<String, BTreeMap<String, ObservedPort>>;

/// Scan a document and accumulate port-direction evidence.
pub fn observe(doc: &LoxoneDoc) -> Observations {
    let mut obs: Observations = BTreeMap::new();
    // Port UUID → (type, key), for resolving wire sources in pass 2.
    let mut owner: BTreeMap<String, (String, String)> = BTreeMap::new();

    for obj in doc.objects() {
        let el = doc.element_at(&obj.path).expect("path from objects()");
        for port in ports(el) {
            let entry = obs
                .entry(obj.block_type.clone())
                .or_default()
                .entry(port.key.clone())
                .or_default();
            entry.occurrences += 1;
            if !port.inputs.is_empty() {
                entry.wired_as_sink += 1;
            }
            if port.def.is_some() {
                entry.has_def += 1;
            }
            if let Ok(u) = LoxUuid::parse(&port.uuid)
                && let Some(idx) = u.connector_index()
            {
                match entry.index {
                    None if !entry.index_conflict => entry.index = Some(idx),
                    Some(prev) if prev != idx => {
                        entry.index = None;
                        entry.index_conflict = true;
                    }
                    _ => {}
                }
            }
            owner.insert(
                port.uuid.clone(),
                (obj.block_type.clone(), port.key.clone()),
            );
        }
    }

    for wire in doc.wires() {
        if let Some((ty, key)) = owner.get(&wire.from_port)
            && let Some(entry) = obs.get_mut(ty).and_then(|m| m.get_mut(key))
        {
            entry.wired_as_source += 1;
        }
    }
    obs
}

/// Merge evidence from another document (or corpus) into `into`.
///
/// Counters add; connector indexes stay only while every occurrence agrees
/// (a disagreement poisons the index permanently via `index_conflict`).
/// This is the aggregation step of the consolidated connector database:
/// `observe` each config separately (wire resolution is per-document),
/// then `merge` the results.
pub fn merge(into: &mut Observations, other: Observations) {
    for (ty, ports) in other {
        let target = into.entry(ty).or_default();
        for (key, o) in ports {
            let e = target.entry(key).or_default();
            e.wired_as_sink += o.wired_as_sink;
            e.wired_as_source += o.wired_as_source;
            e.has_def += o.has_def;
            e.occurrences += o.occurrences;
            e.index_conflict |= o.index_conflict;
            if let (Some(a), Some(b)) = (e.index, o.index)
                && a != b
            {
                e.index_conflict = true;
            }
            e.index = if e.index_conflict {
                None
            } else {
                e.index.or(o.index)
            };
        }
    }
}

/// One entry of a legacy connector database, in the `connector-map.json`
/// shape used by lox-cli: `c` = canonical connector order, `t` = port key →
/// `"I"` / `"O"`. (lox-sim's `block_signature` table converts into the same
/// shape: inputs+params as `"I"`, outputs as `"O"`.)
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct LegacyType {
    #[serde(default)]
    pub c: Vec<String>,
    #[serde(default)]
    pub t: BTreeMap<String, String>,
}

/// Block type → legacy entry.
pub type LegacyDb = BTreeMap<String, LegacyType>;

/// Read a cross-check database in either accepted shape. The
/// connector-map shape (`type -> {c, t}`) is taken as is. The documented
/// shape — Loxone's TechDoc as scraped into
/// `loxone-block-types-full.json` (`type -> {connectors: [{name, type:
/// "Input"|"Output"|"Parameter"}]}`) — is folded into it: a
/// `%d`-patterned name (`AQ%d`) expands to the observed keys it matches,
/// and stays a literal pattern when none does, so it surfaces as
/// legacy-only.
pub fn legacy_db_from_json(
    value: &serde_json::Value,
    obs: &Observations,
) -> std::result::Result<LegacyDb, String> {
    let map = value
        .as_object()
        .ok_or("a cross-check database is a JSON object: type -> entry")?;
    let documented = map
        .values()
        .any(|e| e.get("connectors").is_some_and(|c| c.is_array()));
    if !documented {
        return serde_json::from_value(value.clone()).map_err(|e| e.to_string());
    }
    let mut db = LegacyDb::new();
    for (ty, entry) in map {
        let Some(conns) = entry.get("connectors").and_then(|c| c.as_array()) else {
            continue;
        };
        let observed: Vec<&String> = obs.get(ty).map(|p| p.keys().collect()).unwrap_or_default();
        let mut l = LegacyType::default();
        for c in conns {
            let Some(name) = c.get("name").and_then(|n| n.as_str()) else {
                continue;
            };
            let dir = match c.get("type").and_then(|t| t.as_str()) {
                Some("Output") => "O",
                Some("Parameter") => "P",
                _ => "I",
            };
            let keys: Vec<String> = match name.split_once("%d") {
                Some((pre, post)) => {
                    let hits: Vec<String> = observed
                        .iter()
                        .filter(|k| {
                            k.strip_prefix(pre)
                                .and_then(|r| r.strip_suffix(post))
                                .is_some_and(|d| {
                                    !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
                                })
                        })
                        .map(|k| k.to_string())
                        .collect();
                    if hits.is_empty() {
                        vec![name.to_string()]
                    } else {
                        hits
                    }
                }
                None => vec![name.to_string()],
            };
            for k in keys {
                if !l.t.contains_key(&k) {
                    l.c.push(k.clone());
                    l.t.insert(k, dir.to_string());
                }
            }
        }
        db.insert(ty.clone(), l);
    }
    Ok(db)
}

/// Comparison of corpus evidence against one legacy entry, for one type.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TypeCheck {
    /// Ports whose inferred direction matches the legacy direction.
    pub dir_agreements: u32,
    /// `"key: corpus=Input legacy=O"` — evidence contradicts the legacy db.
    pub dir_conflicts: Vec<String>,
    /// Keys seen in real configs but absent from the legacy db.
    pub only_in_corpus: Vec<String>,
    /// Keys the legacy db lists but no config ever materialized.
    pub only_in_legacy: Vec<String>,
    /// Set when the legacy `c` order disagrees with the observed
    /// connector-index order (compared over the keys both sides know).
    pub order_mismatch: Option<String>,
}

/// Cross-check corpus observations against a legacy database, reporting per
/// type present in **both**. Types known to only one side are not errors —
/// enumerate them with set operations on the two maps.
pub fn crosscheck(obs: &Observations, legacy: &LegacyDb) -> BTreeMap<String, TypeCheck> {
    let mut out = BTreeMap::new();
    for (ty, ports) in obs {
        let Some(l) = legacy.get(ty) else { continue };
        let mut c = TypeCheck::default();

        for (key, o) in ports {
            match (o.inferred_dir(), l.t.get(key).map(String::as_str)) {
                (_, None) => c.only_in_corpus.push(key.clone()),
                (None, Some(_)) => {} // no direction evidence — nothing to compare
                (Some(dir), Some(ldir)) => {
                    // Directions compare on the input/output axis: params
                    // are input-like on both sides (corpus `Param` = Def
                    // evidence; legacy `"P"` = connector-map's param flag).
                    let ours = match dir {
                        PortDir::Output => "O",
                        PortDir::Input | PortDir::Param => "I",
                        // Inference never yields Api (bidirectional is a
                        // per-type judgment, not a corpus rule); nothing
                        // to compare on the input/output axis.
                        PortDir::Api => continue,
                    };
                    let ldir = if ldir == "P" { "I" } else { ldir };
                    if ours == ldir {
                        c.dir_agreements += 1;
                    } else {
                        c.dir_conflicts
                            .push(format!("{key}: corpus={dir:?} legacy={ldir}"));
                    }
                }
            }
        }
        for key in l.t.keys() {
            if !ports.contains_key(key) {
                c.only_in_legacy.push(key.clone());
            }
        }

        // Order: observed keys sorted by connector index, filtered to the
        // keys the legacy `c` list also names, must appear in the same order.
        let mut indexed: Vec<(&String, u8)> = ports
            .iter()
            .filter_map(|(k, o)| o.index.map(|i| (k, i)))
            .collect();
        indexed.sort_by_key(|&(_, i)| i);
        let observed_order: Vec<&String> = indexed
            .iter()
            .map(|&(k, _)| k)
            .filter(|k| l.c.contains(k))
            .collect();
        let legacy_order: Vec<&String> = l.c.iter().filter(|k| ports.contains_key(*k)).collect();
        if observed_order != legacy_order {
            c.order_mismatch = Some(format!(
                "observed {observed_order:?} vs legacy {legacy_order:?}"
            ));
        }

        out.insert(ty.clone(), c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ref_link_types_name_one_type_per_code() {
        let mut types = std::collections::BTreeSet::new();
        let mut codes = std::collections::BTreeSet::new();
        for &(t, code, _) in REF_LINK_TYPES {
            assert!(types.insert(t), "{t} listed twice");
            assert!(codes.insert(code), "LinkRefType {code} listed twice");
        }
        assert_eq!(ref_link_type("ApiActor"), Some((136, RefValue::Text)));
        assert_eq!(ref_link_type("Memory"), Some((320, RefValue::Digital)));
        assert_eq!(ref_link_type("And"), None);
    }

    #[test]
    fn titles_a_save_rewrites() {
        // Oracle sessions 80 to 82, Loxone Config 17.2.
        let w = |t: &str, title: &str| title_save_rewrite(t, title);
        let all = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~äß€°µ²é😀";
        let most = "!\"#$_&'()*+,-./:;_=>?@[\\]^_`_~äß€°µ²é😀";
        for t in [
            "VirtualIn",
            "And",
            "Formula",
            "VirtualHttpInCmd",
            "ModbusDev",
            "Actor",
        ] {
            assert_eq!(w(t, all).as_deref(), Some(most), "{t}");
        }
        assert_eq!(
            w("LightController2", all).as_deref(),
            Some("!\"#$_&'()*+,-./:;<=>?@[\\]^_`_~äß€°µ²é😀")
        );
        assert_eq!(
            w("Mode", all).as_deref(),
            Some("!\"#$_&'()*+_-./__<_>?@[\\]^_`_~äß€°µ²é😀")
        );
        assert_eq!(
            w("CalendarEntry", all).as_deref(),
            Some("!\"#$_&'()*+,-._:;_=>?@[\\]^_`_~äß€°µ²é😀")
        );
        assert_eq!(w("ModbusServer", all), None);
        assert_eq!(w("Page", all), None);
        assert_eq!(w("TreeSensor", all), None);
        for (title, saved) in [
            (" V lead trail ", Some("_V lead trail_")),
            ("  W two lead", Some("__W two lead")),
            ("W\ttab", Some("Wtab")),
            ("V new\nline", Some("V newline")),
            ("W a\rb", Some("W ab")),
            ("a\t ", Some("a__")),
            (" ", Some("_")),
            ("{ a}", Some("_a")),
            (" {a} ", Some("_a_")),
            ("{}", Some("")),
            ("V double  space", None),
            ("R Ana Def>Max", None),
            ("", None),
        ] {
            assert_eq!(w("VirtualIn", title).as_deref(), saved, "{title:?}");
        }
    }

    #[test]
    fn what_a_save_writes_instead() {
        // Oracle sessions 61 to 64, Loxone Config 17.2.
        let w = |t: &str, a: &str, v: &str, digital: bool| {
            save_rewrite(t, a, v, digital).map(|(w, _)| w)
        };
        let http = |a: &str, v: &str| w("VirtualHttpIn", a, v, false);
        for (v, poll, timeout) in [
            ("0", Some("10"), Some("10")),
            ("1", Some("10"), Some("10")),
            ("9", Some("10"), Some("10")),
            ("-5", Some("10"), Some("10")),
            ("9.5", Some("10"), Some("10")),
            ("10", None, None),
            ("10.6", Some("10"), Some("10")),
            ("12.5", Some("12"), Some("12")),
            ("600.5", Some("600"), Some("600")),
            ("604800", None, None),
            ("604801", Some("604800"), None),
            ("999999999", Some("604800"), None),
            ("2147483647", Some("604800"), None),
            ("2147483648", Some("10"), Some("10")),
            ("4294967296", Some("10"), Some("10")),
            ("99999999999", Some("604800"), Some("1215752191")),
        ] {
            assert_eq!(http("Poll", v).as_deref(), poll, "Poll {v}");
            assert_eq!(http("Timeout", v).as_deref(), timeout, "Timeout {v}");
        }
        assert_eq!(http("Allowedtimeouts", "-1"), None);
        assert_eq!(http("Allowedtimeouts", "1000"), None);
        assert_eq!(http("Allowedtimeouts", "2.5").as_deref(), Some("2"));
        assert_eq!(
            http("Allowedtimeouts", "99999999999").as_deref(),
            Some("1215752191")
        );
        // A digital VirtualIn's range is 0 to 1; its default is its own.
        for v in ["0", "0.5", "2", "5", "-1"] {
            assert_eq!(w("VirtualIn", "MaxVal", v, true).as_deref(), Some("1"));
        }
        assert_eq!(w("VirtualIn", "MaxVal", "1", true), None);
        assert_eq!(w("VirtualIn", "MinVal", "0", true), None);
        assert_eq!(w("VirtualIn", "MinVal", "-1", true).as_deref(), Some("0"));
        assert_eq!(w("VirtualIn", "DefVal", "2", true), None);
        assert_eq!(w("VirtualIn", "MaxVal", "5", false), None);
        assert_eq!(w("ModbusServer", "Timeout", "0", false), None);
        // Oracle session 86: a UDP command's receive timeout settings.
        let udp = |a: &str, v: &str| w("VirtualUdpInCmd", a, v, false);
        assert_eq!(udp("MaxTime", "1500.5").as_deref(), Some("1500"));
        assert_eq!(udp("MaxTime", "0.4").as_deref(), Some("0"));
        assert_eq!(udp("MaxTime", "3000000000").as_deref(), Some("-1294967296"));
        assert_eq!(udp("MaxTime", "-3000"), None);
        assert_eq!(udp("MaxTime", "7000"), None);
        assert_eq!(udp("ValOT", "0.5").as_deref(), Some("0"));
        assert_eq!(udp("ValOT", "1"), None);
        assert_eq!(udp("DefVal", "0.001"), None);
    }

    #[test]
    fn a_save_leaves_out_zero_on_numbers_it_drops() {
        assert!(is_zero("0") && is_zero("0.0") && is_zero("-0"));
        assert!(!is_zero("0.5") && !is_zero("") && !is_zero("false"));
        assert!(omitted_value("VirtualIn", "MinVal", "0"));
        assert!(omitted_value("ModbusASensor", "ModbusDataType", "0"));
        assert!(omitted_value("VoltageIn", "MaxVal", "0.0"));
        assert!(omitted_value("CalendarEntry", "EasterOffset", "0"));
        // A save keeps a Modbus server's 0 and raises an HTTP input's.
        assert!(!omitted_value("ModbusServer", "Timeout", "0"));
        assert!(!omitted_value("VirtualHttpIn", "Poll", "0"));
        assert!(!omitted_value("VirtualHttpIn", "Timeout", "0"));
        // Not a setting of the type, and not a number.
        assert!(!omitted_value("Formula", "MinVal", "0"));
        assert!(!omitted_value("VirtualOutCmd", "CmdOn", "0"));
        // A month has no 0.
        assert!(!omitted_value("CalendarEntry", "Month", "0"));
    }

    #[test]
    fn builtin_shapes() {
        let and = builtin("And").unwrap();
        assert_eq!(and.len(), 3);
        assert_eq!(and[2].key, "Q");
        assert_eq!(and[2].dir, PortDir::Output);
        // AutoJalousie: 49 connectors in the uniform house element order;
        // OutputAPI is the first bidirectional (Api) port.
        let aj = builtin("AutoJalousie").unwrap();
        assert_eq!(aj.len(), 49);
        assert_eq!((aj[0].key, aj[0].dir), ("InputTrigger", PortDir::Input));
        assert_eq!((aj[6].key, aj[6].dir), ("AutoShade", PortDir::Input));
        assert_eq!((aj[17].key, aj[17].dir), ("Dir", PortDir::Param));
        assert_eq!((aj[39].key, aj[39].dir), ("OutputUp", PortDir::Output));
        assert_eq!((aj[47].key, aj[47].dir), ("TargetPos", PortDir::Output));
        assert_eq!((aj[48].key, aj[48].dir), ("OutputAPI", PortDir::Api));
        // Corpus-consolidated entries: index order matches the observed
        // connector indexes (docs/connector-db.md).
        let formula = builtin("Formula").unwrap();
        assert_eq!(formula.len(), 6);
        assert_eq!((formula[0].key, formula[0].dir), ("Input1", PortDir::Input));
        assert_eq!((formula[4].key, formula[4].dir), ("AQ", PortDir::Output));
        assert_eq!((formula[5].key, formula[5].dir), ("TQ", PortDir::Output));
        let mono = builtin("Monoflop").unwrap();
        assert_eq!((mono[1].key, mono[1].dir), ("Reset", PortDir::Input));
        assert_eq!((mono[3].key, mono[3].dir), ("Time", PortDir::Param));
        assert_eq!((mono[4].key, mono[4].dir), ("Q", PortDir::Output));
        assert_eq!(builtin("Less").unwrap().len(), 3);
        assert_eq!(builtin("AnalogThresholdTrigger").unwrap().len(), 8);
        // Admitted 2026-08-25 from the web-grown corpus: 16 uniform
        // modern instances; OutputAPI inert-flag Input.
        let pa = builtin("PulseAt").unwrap();
        assert_eq!(pa.len(), 5);
        assert_eq!((pa[2].key, pa[2].dir), ("Time", PortDir::Param));
        assert_eq!((pa[3].key, pa[3].dir), ("Q", PortDir::Output));
        assert_eq!((pa[4].key, pa[4].dir), ("OutputAPI", PortDir::Input));
        // DayTimer: the V259+ element order (PulseTime moved to index 3
        // by a schema migration that kept its port UUID).
        // The timer/edge/state batch (oracle-decided descriptors).
        let stair = builtin("StairwayLS").unwrap();
        assert_eq!(stair.len(), 10);
        assert_eq!((stair[1].key, stair[1].dir), ("On", PortDir::Param));
        assert_eq!((stair[2].key, stair[2].dir), ("Reset", PortDir::Input));
        assert_eq!((stair[9].key, stair[9].dir), ("OutputAPI", PortDir::Output));
        assert_eq!(builtin("OnDelay"), builtin("OffDelay"));
        assert_eq!(builtin("OnPulseDelay").unwrap().len(), 6);
        let mux = builtin("AnalogMultiplexer2").unwrap();
        assert_eq!((mux[0].key, mux[4].key), ("Select", "AQ"));
        let edge = builtin("EdgeDetection").unwrap();
        assert_eq!((edge[1].key, edge[1].dir), ("PulseTime", PortDir::Param));
        assert_eq!(builtin("SRFlipFlop").unwrap()[0].key, "InputS");
        let state = builtin("State").unwrap();
        assert_eq!(state.len(), 11);
        assert_eq!((state[9].key, state[9].dir), ("AQ", PortDir::Output));
        // The simple-logic batch: Loxone Config 17.2 reorders the
        // UpDownCounter of the corpus and appends OutputAPI to HourCounter.
        let keys = |t| {
            builtin(t)
                .unwrap()
                .iter()
                .map(|p| p.key)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys("UpDownCounter"),
            [
                "Trigger",
                "InputDir",
                "Reset",
                "OnValue",
                "OffValue",
                "Remanence",
                "StartValue",
                "Q",
                "AQ"
            ]
        );
        let hc = builtin("HourCounter").unwrap();
        assert_eq!((hc[10].key, hc[10].dir), ("OutputAPI", PortDir::Input));
        assert_eq!(
            keys("Avg"),
            ["Input", "Reset", "Remanence", "Time", "Max", "AQ"]
        );
        for t in ["Mult", "Add", "Sub", "Div"] {
            assert_eq!(keys(t), ["Input1", "Input2", "AQ"]);
        }
        assert_eq!(keys("StateV"), ["I", "AQ"]);
        assert_eq!(
            keys("WipingRelay"),
            ["InputTrigger", "Remanence", "TimeOn", "Q"]
        );
        assert_eq!(keys("PulseBy"), ["Text", "Time", "Pulse"]);
        let dt = builtin("DayTimer").unwrap();
        assert_eq!(dt.len(), 13);
        assert_eq!((dt[3].key, dt[3].dir), ("PulseTime", PortDir::Param));
        assert_eq!((dt[7].key, dt[7].dir), ("AQ", PortDir::Output));
        assert_eq!((dt[11].key, dt[11].dir), ("AQmt", PortDir::Output));
        assert_eq!((dt[12].key, dt[12].dir), ("OutputAPI", PortDir::Input));
        // Mint-oracle verified 2026-08-25 (docs/oracle-sessions.md): minted
        // minimal instances survived a GUI open+save; Memory's never-wired
        // `Q` proved an output by a compiled wire sourced from it surviving
        // the save (off-descriptor wires get deleted).
        let mem = builtin("Memory").unwrap();
        assert_eq!(mem.len(), 3);
        assert_eq!((mem[1].key, mem[1].dir), ("AQ", PortDir::Output));
        assert_eq!((mem[2].key, mem[2].dir), ("Q", PortDir::Output));
        let pb = builtin("PushButton").unwrap();
        assert_eq!(pb.len(), 9);
        // Flipped Output -> Api by the 2026-08-25 web corpus (2 sink /
        // 2 source wires).
        assert_eq!((pb[8].key, pb[8].dir), ("OutputAPI", PortDir::Api));
        let pbt = builtin("PButtonT").unwrap();
        assert_eq!(pbt.len(), 7);
        assert_eq!((pbt[4].key, pbt[4].dir), ("Time", PortDir::Param));
        // Zero evidence anywhere -> inert-flag Input (corrected from the
        // unsupported Output name-prior).
        assert_eq!((pbt[6].key, pbt[6].dir), ("OutputAPI", PortDir::Input));
        // The 2026-08-25 batch (LightController2, Switch2Button,
        // CentralShade, CentralLight, Code16): modern house-V273 element
        // orders, directions per docs/connector-db.md.
        let lc = builtin("LightController2").unwrap();
        assert_eq!(lc.len(), 75);
        assert_eq!((lc[0].key, lc[0].dir), ("I1", PortDir::Input));
        // I5–I8 are the V273 insertion into the V259 order.
        assert_eq!((lc[4].key, lc[4].dir), ("I5", PortDir::Input));
        assert_eq!((lc[12].key, lc[12].dir), ("Sel1", PortDir::Input));
        assert_eq!(
            (lc[30].key, lc[30].dir),
            ("BrightnessLimit", PortDir::Param)
        );
        // Def= on every instance but also a corpus sink wire — wire
        // evidence precedes, Input still admits the Def.
        assert_eq!((lc[32].key, lc[32].dir), ("MoveOn", PortDir::Input));
        assert_eq!((lc[51].key, lc[51].dir), ("AQ1", PortDir::Output));
        assert_eq!((lc[72].key, lc[72].dir), ("OutputReset", PortDir::Output));
        // Flipped Input -> Api by the pinned corpus (2026-10-31): 6 API
        // links, each a source wire plus the GUI's hidden reverse sink.
        assert_eq!((lc[74].key, lc[74].dir), ("OutputAPI", PortDir::Api));
        let s2 = builtin("Switch2Button").unwrap();
        assert_eq!(s2.len(), 9);
        // Modern order: On before Reset (swapped relative to V74–162).
        assert_eq!((s2[1].key, s2[1].dir), ("On", PortDir::Input));
        assert_eq!((s2[2].key, s2[2].dir), ("Reset", PortDir::Input));
        assert_eq!((s2[5].key, s2[5].dir), ("Q", PortDir::Output));
        assert_eq!((s2[8].key, s2[8].dir), ("OutputAPI", PortDir::Input));
        let cs = builtin("CentralShade").unwrap();
        assert_eq!(cs.len(), 18);
        assert_eq!((cs[3].key, cs[3].dir), ("EndUp", PortDir::Input));
        // Appended keys: inert-flag Input at admission, Output since
        // oracle session 17 (wires drawn from them survive the save).
        assert_eq!((cs[15].key, cs[15].dir), ("OutOpen", PortDir::Output));
        assert_eq!((cs[17].key, cs[17].dir), ("OutputAPI", PortDir::Output));
        let cl = builtin("CentralLight").unwrap();
        assert_eq!(cl.len(), 24);
        assert_eq!((cl[18].key, cl[18].dir), ("Alarm", PortDir::Input));
        assert_eq!((cl[22].key, cl[22].dir), ("OutActive", PortDir::Output));
        assert_eq!((cl[23].key, cl[23].dir), ("OutputAPI", PortDir::Output));
        let c16 = builtin("Code16").unwrap();
        assert_eq!(c16.len(), 34);
        assert_eq!((c16[3].key, c16[3].dir), ("AI1", PortDir::Input));
        assert_eq!((c16[17].key, c16[17].dir), ("TQ1", PortDir::Output));
        assert_eq!((c16[33].key, c16[33].dir), ("TeQ", PortDir::Output));
        for t in BUILTIN_TYPES {
            assert!(builtin(t).is_some(), "BUILTIN_TYPES lists `{t}`");
        }
    }

    fn port(index: Option<u8>, sink: u32, source: u32, def: u32) -> ObservedPort {
        ObservedPort {
            index,
            index_conflict: false,
            wired_as_sink: sink,
            wired_as_source: source,
            has_def: def,
            occurrences: 1,
        }
    }

    fn obs(ty: &str, ports: &[(&str, ObservedPort)]) -> Observations {
        let mut o = Observations::new();
        let m = o.entry(ty.into()).or_default();
        for (k, p) in ports {
            m.insert((*k).into(), p.clone());
        }
        o
    }

    #[test]
    fn merging() {
        let mut a = obs("T", &[("Q", port(Some(2), 0, 1, 0))]);
        merge(&mut a, obs("T", &[("Q", port(Some(2), 0, 3, 0))]));
        let q = &a["T"]["Q"];
        assert_eq!((q.index, q.wired_as_source, q.occurrences), (Some(2), 4, 2));
        assert!(!q.index_conflict);

        // Conflicting index poisons permanently, even against later agreement.
        merge(&mut a, obs("T", &[("Q", port(Some(5), 0, 1, 0))]));
        assert!(a["T"]["Q"].index_conflict);
        assert_eq!(a["T"]["Q"].index, None);
        merge(&mut a, obs("T", &[("Q", port(Some(2), 0, 1, 0))]));
        assert_eq!(a["T"]["Q"].index, None);

        // New types/keys appear.
        merge(&mut a, obs("U", &[("I", port(Some(0), 1, 0, 0))]));
        assert_eq!(a["U"]["I"].index, Some(0));
    }

    #[test]
    fn crosschecking() {
        let o = obs(
            "And",
            &[
                ("I1", port(Some(0), 2, 0, 0)),
                ("I2", port(Some(1), 1, 0, 1)),
                ("Q", port(Some(2), 0, 3, 0)),
                ("Mystery", port(Some(3), 0, 0, 2)), // Param, unknown to legacy
            ],
        );
        let legacy: LegacyDb = serde_json::from_str(
            r#"{"And": {"c": ["I1","I2","Q"],
                        "t": {"I1":"I","I2":"I","Q":"I","Ghost":"O"}},
                "OnlyLegacy": {"c": [], "t": {}}}"#,
        )
        .unwrap();
        let checks = crosscheck(&o, &legacy);
        let c = &checks["And"];
        assert_eq!(c.dir_agreements, 2, "I1, I2");
        assert_eq!(c.dir_conflicts, ["Q: corpus=Output legacy=I"]);
        assert_eq!(c.only_in_corpus, ["Mystery"]);
        assert_eq!(c.only_in_legacy, ["Ghost"]);
        assert!(c.order_mismatch.is_none());
        assert!(!checks.contains_key("OnlyLegacy"), "intersection only");
    }

    #[test]
    fn inference() {
        let mut o = ObservedPort::default();
        assert_eq!(o.inferred_dir(), None);
        o.has_def = 1;
        assert_eq!(o.inferred_dir(), Some(PortDir::Param));
        o.wired_as_source = 2;
        assert_eq!(o.inferred_dir(), Some(PortDir::Output));
        o.wired_as_sink = 3;
        assert_eq!(o.inferred_dir(), Some(PortDir::Input));
    }

    #[test]
    fn documented_shape_folds_into_a_legacy_entry() {
        let port = |sink, source| ObservedPort {
            index: None,
            index_conflict: false,
            wired_as_sink: sink,
            wired_as_source: source,
            has_def: 0,
            occurrences: 1,
        };
        let mut obs = Observations::new();
        let ports = obs.entry("Mux".into()).or_default();
        ports.insert("I1".into(), port(1, 0));
        ports.insert("I2".into(), port(1, 0));
        ports.insert("Q".into(), port(0, 1));
        let doc = serde_json::json!({ "Mux": { "connectors": [
            { "name": "I%d", "type": "Input" },
            { "name": "T", "type": "Parameter" },
            { "name": "Q", "type": "Output" },
            { "name": "AQ%d", "type": "Output" },
        ]}});
        let db = legacy_db_from_json(&doc, &obs).unwrap();
        assert_eq!(db["Mux"].c, ["I1", "I2", "T", "Q", "AQ%d"]);
        assert_eq!(db["Mux"].t["T"], "P");
        let check = &crosscheck(&obs, &db)["Mux"];
        assert_eq!(check.dir_agreements, 3);
        assert_eq!(check.only_in_legacy, ["AQ%d", "T"]);

        // The connector-map shape still reads as before.
        let map = serde_json::json!({ "Mux": { "c": ["I1"], "t": { "I1": "I" } } });
        assert_eq!(legacy_db_from_json(&map, &obs).unwrap()["Mux"].c, ["I1"]);
    }
}
