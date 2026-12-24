//! The value Loxone Config gives a block's connector when it places the
//! block: its GUI default. A save writes it for every connector a block
//! lacks, so oracle session 92 (Loxone Config 17.2.8.28) read the table
//! off a save of one block of each builtin page type whose connectors had
//! all been removed. It agrees with the documented default of every port
//! the documentation gives one for.
//!
//! Only defaults other than 0 are listed: a save writes no `Def=` at 0. A
//! port that is not listed is 0 when a block is placed.
//!
//! A block the compiler creates gets these values on the ports the source
//! leaves out, as Loxone Config does. A block that already existed keeps a
//! missing `Def=`, which is 0 (`loxli logic lint` reports it as `implicit-zero`).

/// The GUI default of a builtin block's connector, as the exact `Def=`
/// string, or `None` when it is 0.
pub fn gui_default(block_type: &str, port: &str) -> Option<&'static str> {
    // The source name or the connector key, either way.
    let port = crate::port_names::key_of(block_type, port).unwrap_or(port);
    TABLE
        .iter()
        .find(|(t, _)| *t == block_type)
        .and_then(|(_, ports)| ports.iter().find(|(k, _)| *k == port))
        .map(|(_, v)| *v)
}

/// The connectors of `block_type` with a GUI default other than 0, in
/// connector order.
pub fn gui_defaults(block_type: &str) -> &'static [(&'static str, &'static str)] {
    TABLE
        .iter()
        .find(|(t, _)| *t == block_type)
        .map_or(&[], |(_, ports)| ports)
}

type Ports = &'static [(&'static str, &'static str)];

/// The types of oracle session 92 that got no `Def=` at all.
#[cfg(test)]
const ALL_ZERO: &[&str] = &[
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
    "Memory",
    "PushButton",
    "DayTimer",
    "CentralShade",
    "CentralLight",
    "Code16",
    "AnalogMultiplexer2",
    "SRFlipFlop",
    "State",
    "StateV",
    "Mult",
    "Add",
    "Sub",
    "Div",
    "Int",
    "HourCounter",
    "AMemory",
    "MeterAbsUni",
    "MeterAbsBi",
    "MeterAbsSt",
    "Xor",
    "Add4",
    "Average",
    "Minmax",
    "TimeMinmax",
    "Wallbox",
    "MailBox",
    "CentralAlarm",
    "CentralGate",
    "CentralRoofwindow",
    "PushButton2",
    "DewPoint",
    "BinDecoder",
    "BinEncoder",
    "FlipFlop",
    "RSFlipFlop",
    "Mod",
    "TextGenerator",
    "WindowsMonitor",
    "JoinWindowSensor",
    "StatusMonitor",
    "EnergyManager2",
    "MailGen",
    "CallGen",
];

/// Oracle session 92, in the order the save wrote the connectors.
const TABLE: &[(&str, Ports)] = &[
    (
        "Alarm",
        &[
            ("Delay", "600"),
            ("MaxDurOut", "900"),
            ("TQ2", "20"),
            ("TQ3", "40"),
            ("TQ4", "90"),
            ("TQ5", "150"),
            ("TQ6", "300"),
            ("WI2", "900"),
        ],
    ),
    (
        "AnalogThresholdTrigger",
        &[("On", "5"), ("Off", "1"), ("PulseTime", "1")],
    ),
    (
        "AutoJalousie",
        &[
            ("Dir", "-1"),
            ("TimeEnd", "75"),
            ("TimeEndDown", "70"),
            ("AutoShadeEnd", "1"),
            ("AutMode", "1"),
            ("MinPulse", "3"),
            ("DblClk", "0.3"),
            ("DirTol", "85"),
            ("DirTol2", "85"),
            ("AutoShadeTime", "120"),
            ("SRoff", "30"),
            ("SSoff", "-30"),
            ("Width", "70"),
            ("Space", "60"),
            ("TimeBlock", "0.5"),
            ("TurnOffset", "0.15"),
            ("MinMove", "0.4"),
            ("Back", "0.8"),
        ],
    ),
    ("Avg", &[("Time", "60"), ("Max", "60")]),
    ("Counter", &[("EndValue", "1000")]),
    ("EFM", &[("Pre", "0.2"), ("Pri", "0.2"), ("CO2", "0.42")]),
    ("EdgeDetection", &[("PulseTime", "1")]),
    (
        "HeatIRoomController2",
        &[
            ("inFan", "2"),
            ("inAirDir", "1"),
            ("TComfort", "22.5"),
            ("TComfortC", "24.5"),
            ("TComfortHC", "22"),
            ("TDiff", "1.5"),
            ("TShadeHeat", "27.5"),
            ("TShadeCool", "23.5"),
            ("TSaveL", "3"),
            ("TSaveU", "3"),
            ("TSave", "2"),
            ("TDeepSleep", "5"),
            ("TMax", "28"),
            ("TimeMove", "14"),
            ("TimeC", "3600"),
            ("TimeS", "3600"),
            ("TimeMv", "1800"),
            ("THCelvin", "120"),
            ("TCCelvin", "60"),
            ("TWin", "300"),
            ("TExcess", "1"),
        ],
    ),
    (
        "Irrigation",
        &[
            ("MaxP", "2"),
            ("MaxR", "1800"),
            ("Tv1", "600"),
            ("Tv2", "600"),
            ("Tv3", "600"),
            ("Tv4", "600"),
            ("Tv5", "600"),
            ("Tv6", "600"),
            ("Tv7", "600"),
            ("Tv8", "600"),
        ],
    ),
    (
        "LightController2",
        &[
            ("BrightnessLimit", "30"),
            ("MoveOn", "900"),
            ("MoveIgnore", "300"),
            ("Step", "2"),
            ("Steptime", "0.2"),
            ("Max", "100"),
            ("MaxP", "0.35"),
            ("MoveTimeout", "3600"),
            ("SceneMixTime", "1"),
            ("FadingTime", "1"),
            ("AlarmClockPeriod", "3"),
            ("DayMinTemp", "2700"),
            ("DayMaxTemp", "6500"),
            ("AlarmPeriod", "4"),
            ("AlarmBrightness", "50"),
        ],
    ),
    ("MeterDig", &[("Ppwr", "1")]),
    ("Monoflop", &[("Time", "2")]),
    ("OffDelay", &[("Time", "1")]),
    ("OnDelay", &[("Time", "1")]),
    ("OnPulseDelay", &[("Delay", "5"), ("Time", "0.5")]),
    ("PButtonT", &[("Time", "0.3")]),
    ("PulseAt", &[("Time", "1")]),
    ("PulseBy", &[("Time", "1")]),
    ("PulseGen", &[("TimeHigh", "1"), ("TimeLow", "1")]),
    (
        "SmokeAlarm",
        &[
            ("AlarmDelay", "120"),
            ("MaxTemp", "43"),
            ("MaxDuration", "300"),
        ],
    ),
    (
        "StairwayLS",
        &[("TimeHigh", "180"), ("TimeWarn", "15"), ("WarnTime", "0.5")],
    ),
    ("Switch2Button", &[("Time", "0.02")]),
    ("UpDownCounter", &[("OnValue", "10"), ("OffValue", "5")]),
    ("WipingRelay", &[("TimeOn", "1")]),
    (
        "RoofWindow",
        &[
            ("DurationOpen", "5"),
            ("DurationClose", "5"),
            ("SoPos", "50"),
            ("MinMove", "0.4"),
            ("Block", "0.5"),
        ],
    ),
    ("WBEM", &[("PrEco", "0.1"), ("PrPrio", "0.2")]),
    (
        "ToiletFan",
        &[("AiringDelay", "30"), ("MaxAiringDuration", "180")],
    ),
    (
        "Ping",
        &[("PingTime", "10"), ("TimeoutTime", "30"), ("Timeouts", "5")],
    ),
    ("AlarmChain", &[("Time", "60"), ("MaxRuns", "4")]),
    (
        "EdgeWipingRelay",
        &[("TimeHigh", "1"), ("TimeLow", "2"), ("Cycles", "10")],
    ),
    (
        "Leaf",
        &[
            ("IN_H_MAX", "60"),
            ("IN_H_MIN", "40"),
            ("IN_A_MAX", "1000"),
            ("IN_P_H", "1800"),
            ("IN_S_H", "7200"),
            ("IN_V_MAX", "100"),
            ("IN_V_MIN", "10"),
            ("IN_V_P_MAX", "30"),
            ("IN_V_P_MIN", "20"),
            ("IN_T_T", "23"),
        ],
    ),
    ("Wind", &[("Time", "10"), ("Factor", "1"), ("Warn", "50")]),
    (
        "Heatmixer",
        &[
            ("Time", "150"),
            ("Kp", "2"),
            ("Ki", "0.03"),
            ("Sample", "40"),
            ("StopMode", "2"),
            ("Max", "100"),
            ("TimeMove", "14"),
        ],
    ),
    (
        "Heatmixer2",
        &[
            ("PrevInc", "2"),
            ("Min", "5"),
            ("Max", "40"),
            ("BufferInc", "5"),
            ("Transconductance", "0.5"),
            ("Treshold", "35"),
            ("Gain", "1"),
        ],
    ),
    ("CentralPresence", &[("ParamTAbsence", "48")]),
    (
        "HvacAC",
        &[
            ("Mode", "-1"),
            ("TOm", "2"),
            ("TempLimitC", "18"),
            ("TempLimitH", "15"),
        ],
    ),
    ("AMinmax", &[("Max", "10")]),
    ("AnalogMultiplexer", &[("Select", "1")]),
    ("AnalogComparator", &[("On", "5"), ("Off", "1")]),
    ("AnalogDiffTrigger", &[("On", "5"), ("Delta", "2")]),
    ("AnalogWatchdog", &[("Threshold", "7"), ("Threshold2", "3")]),
    ("PWM", &[("PT", "1")]),
    (
        "Validator",
        &[("mintime", "3600"), ("minval", "-1000"), ("maxval", "1000")],
    ),
    (
        "PushButtonSel",
        &[
            ("Min", "1"),
            ("Max", "10"),
            ("Step", "1"),
            ("Repeat", "0.2"),
            ("Def", "1"),
        ],
    ),
    (
        "PushButton2Sel",
        &[
            ("Min", "1"),
            ("Max", "10"),
            ("Step", "1"),
            ("Repeat", "0.2"),
            ("Def", "1"),
        ],
    ),
    ("StepSel", &[("Max", "4")]),
    (
        "MultiFuncSW",
        &[
            ("TimeHigh", "180"),
            ("TimeWarn", "15"),
            ("TimeTrigger", "0.5"),
            ("WarnTime", "0.5"),
        ],
    ),
    (
        "PI",
        &[
            ("Target", "5"),
            ("P", "2"),
            ("I", "1"),
            ("SampleTime", "1"),
            ("Trigger", "1"),
            ("MV", "5"),
            ("Max", "10"),
        ],
    ),
    (
        "PID",
        &[
            ("Target", "5"),
            ("P", "2"),
            ("I", "1"),
            ("SampleTime", "1"),
            ("Trigger", "1"),
            ("MV", "5"),
            ("Max", "10"),
        ],
    ),
    (
        "Ramp",
        &[
            ("StartValue", "5"),
            ("Rate", "1"),
            ("Level1", "7"),
            ("Level2", "3"),
        ],
    ),
    ("Shift", &[("Bit", "8")]),
    ("Sequencer", &[("Max", "8"), ("Def", "1")]),
    ("RandomGen", &[("TimeOn", "100"), ("TimeOff", "10")]),
    ("Rand", &[("Maximum", "10"), ("Factor", "1")]),
    ("RetOnDelay", &[("Time", "1")]),
    (
        "LoadShed",
        &[("maxP", "20"), ("maxTp", "40"), ("Hysteresis", "1")],
    ),
    ("SpotOpt", &[("Tn", "4"), ("Ta", "24"), ("Mvh", "1")]),
    (
        "AlarmClock",
        &[
            ("AlarmTime", "120"),
            ("PrepTime", "180"),
            ("SnoozeTime", "300"),
            ("BrightAct", "50"),
            ("ParWakeAlarmSound", "1"),
            ("ParWakeAlarmVolume", "100"),
        ],
    ),
    (
        "Door",
        &[
            ("PulseOpen", "60"),
            ("PulseClose", "60"),
            ("PoPos", "0.2"),
            ("PulseHigh", "0.5"),
            ("PulseLow", "0.5"),
            ("TimeBlock", "0.5"),
            ("TimeHigh", "1"),
            ("TimeLow", "1"),
        ],
    ),
    (
        "PresenceDetector",
        &[("ParamTOn", "900"), ("ParamTWarn", "15")],
    ),
    (
        "AcControl",
        &[
            ("inMode", "1"),
            ("inFan", "2"),
            ("inAirDir", "1"),
            ("parHyst", "0.5"),
            ("parOff", "1"),
            ("parPause", "7200"),
            ("minTemp", "1"),
            ("maxTemp", "40"),
        ],
    ),
    (
        "Ventilation",
        &[
            ("IN_V_P_MAX", "100"),
            ("IN_V_P_MIN", "20"),
            ("IN_T_T", "23"),
            ("IN_H_MAX", "60"),
            ("IN_H_MIN", "40"),
            ("IN_A_MAX", "1000"),
            ("IN_P_H", "1800"),
            ("IN_S_H", "7200"),
            ("IN_V_MAX", "100"),
            ("IN_V_MIN", "10"),
            ("IN_T_F", "-1"),
        ],
    ),
    ("PVProductionForecast", &[("Period", "24")]),
    ("MeterPUni", &[("Np", "1000")]),
    ("MeterPBi", &[("Np1", "1000"), ("Np2", "1000")]),
    ("MeterPSt", &[("Np1", "1000"), ("Np2", "1000")]),
    ("OnOffDelay", &[("TimeOn", "1"), ("TimeOff", "1")]),
    ("AnalogScaler", &[("Src2", "10"), ("Dst2", "10")]),
    ("AnalogStepper", &[("Step", "1"), ("Max", "10")]),
    (
        "LongClick",
        &[
            ("Max", "0.35"),
            ("Time", "0.1"),
            ("V1", "1"),
            ("V2", "2"),
            ("V3", "3"),
            ("V4", "4"),
        ],
    ),
    (
        "MultiClick",
        &[
            ("Max", "0.35"),
            ("Time", "0.1"),
            ("V1", "1"),
            ("V2", "2"),
            ("V3", "3"),
            ("V4", "4"),
        ],
    ),
    (
        "Heatcurve",
        &[("Min", "15"), ("Max", "65"), ("Transconductance", "1.3")],
    ),
    ("Radio", &[("Max", "8")]),
    ("Radio2", &[("Max", "16")]),
    (
        "PushDimmer",
        &[
            ("Max", "100"),
            ("Switchtime", "0.4"),
            ("Step", "0.5"),
            ("Steptime", "0.2"),
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectors::builtin;

    #[test]
    fn every_entry_is_a_port_in_connector_order_and_not_zero() {
        for (ty, ports) in TABLE {
            let specs = builtin(ty).unwrap_or_else(|| panic!("{ty} is not builtin"));
            let mut last = 0;
            for (key, value) in *ports {
                let at = specs
                    .iter()
                    .position(|s| s.key == *key)
                    .unwrap_or_else(|| panic!("{ty}.{key} is no port"));
                assert!(at >= last, "{ty}.{key} out of connector order");
                last = at;
                assert!(crate::connectors::def_written(value), "{ty}.{key}");
            }
        }
    }

    #[test]
    fn agrees_with_the_documented_defaults() {
        let types = TABLE
            .iter()
            .map(|(t, _)| *t)
            .chain(ALL_ZERO.iter().copied());
        for ty in types {
            for spec in builtin(ty).unwrap_or_else(|| panic!("{ty} is not builtin")) {
                let documented = crate::port_meta::port_meta(ty, spec.key).and_then(|m| m.default);
                let Some(doc) = documented else { continue };
                let gui = gui_default(ty, spec.key).unwrap_or("0");
                assert_eq!(
                    doc.parse::<f64>().ok(),
                    gui.parse::<f64>().ok(),
                    "{ty}.{}: documented {doc}, GUI {gui}",
                    spec.key
                );
            }
        }
    }
}
