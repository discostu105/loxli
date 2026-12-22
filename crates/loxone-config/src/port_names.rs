//! The source names of the builtin ports.
//!
//! Loxone Config stores a connector under a key (`K="InputTrigger"`,
//! `K="Pf"`). Lox Logic source names the port by a name of its own:
//! the key where it reads well (`Reset`, `AutoShade`), a curated name
//! where it does not (`Trigger`, `Power`), and one name per family
//! (`In1`, `In2` on every two-input block). The lockfile, the compiled
//! config and the simulator keep the keys; everything that reads or
//! writes source goes through [`name_of`] and [`key_of`].
//!
//! A name is unique within its type and never equals the key of another
//! port of the type, so a lookup by "name or key" is unambiguous
//! (`tests` below check both for every builtin type).

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The source name of the port stored under `key` on `block_type`: the
/// curated name, else the key itself.
pub fn name_of(block_type: &str, key: &str) -> &'static str {
    if let Some(name) = explicit(block_type, key) {
        return name;
    }
    generic(block_type, key).unwrap_or_else(|| intern(key))
}

/// The connector key of the port a source names `name` on `block_type`,
/// when `name` is a port of the type: its name, or the key of a port
/// that has no other name. `None` for anything else, a renamed port's
/// key included (`InputTrigger` on a Monoflop is `Trigger` now).
pub fn key_of(block_type: &str, name: &str) -> Option<&'static str> {
    let specs = crate::connectors::builtin(block_type)?;
    specs.iter().find(|s| s.name == name).map(|s| s.key)
}

/// [`key_of`], else `name` itself: the key under which the config stores
/// a port the table does not know (an open-world extern port). On a type
/// outside the table the family names still read back to their keys
/// (`In` on a Tree actuator is its `I`).
pub fn key_or_raw<'a>(block_type: &str, name: &'a str) -> &'a str {
    if let Some(key) = key_of(block_type, name) {
        return key;
    }
    if crate::connectors::builtin(block_type).is_none()
        && let Some(key) = generic_key(name)
    {
        return key;
    }
    name
}

/// The key among `keys`, a block's connector keys as the config stores
/// them, of the port a source names `name`. This is the reverse of
/// [`name_of`] for any block type, including types outside the table,
/// whose keys differ (`In` is `I` on one type and `Input` on another).
/// `None` when no key reads as `name`, or more than one does.
pub fn key_among<'k>(block_type: &str, name: &str, keys: &[&'k str]) -> Option<&'k str> {
    let direct = key_or_raw(block_type, name);
    if let Some(key) = keys.iter().find(|k| **k == direct) {
        return Some(key);
    }
    let mut named = keys.iter().filter(|k| name_of(block_type, k) == name);
    let key = named.next()?;
    named.next().is_none().then_some(*key)
}

/// The key a family name reads back to on a type outside the table.
fn generic_key(name: &str) -> Option<&'static str> {
    Some(match name {
        "In" => "I",
        "Trigger" => "InputTrigger",
        "TriggerUp" => "InputTriggerUp",
        "TriggerDown" => "InputTriggerDown",
        "Enable" => "InputEnable",
        "Invert" => "InputInvert",
        "Disable" => "InputDisable",
        _ => return None,
    })
}

/// The source name of a renamed port whose key `name` is, if `name` is
/// such a key on `block_type` ("write `Trigger` instead of
/// `InputTrigger`").
pub fn renamed(block_type: &str, name: &str) -> Option<&'static str> {
    let specs = crate::connectors::builtin(block_type)?;
    specs
        .iter()
        .find(|s| s.key == name && s.name != name)
        .map(|s| s.name)
}

/// The output a bare block name stands for (`sonne` is `sonne.Q`), as a
/// source name: a type's only output, else the one listed here. `None`
/// for a type whose outputs are all equally meaningful.
pub fn default_output(block_type: &str) -> Option<&'static str> {
    if let Some(name) = DEFAULT_OUTPUTS
        .iter()
        .find(|(t, _)| *t == block_type)
        .map(|(_, o)| *o)
    {
        return Some(name);
    }
    let specs = crate::connectors::builtin(block_type)?;
    let mut outputs = specs
        .iter()
        .filter(|s| s.dir == crate::connectors::PortDir::Output);
    let first = outputs.next()?;
    outputs.next().is_none().then_some(first.name)
}

/// Types with several outputs, one of which is the one a reader means.
const DEFAULT_OUTPUTS: &[(&str, &str)] = &[
    ("Formula", "AQ"),
    ("AnalogThresholdTrigger", "Q"),
    ("PushButton", "Q"),
    ("Switch2Button", "Q"),
    ("DayTimer", "AQ"),
    ("EdgeDetection", "Edge"),
    ("UpDownCounter", "AQ"),
    ("Counter", "AQ"),
    ("HourCounter", "AQ"),
    ("Heatcurve", "AQ"),
    ("Radio", "AQ"),
    ("Radio2", "AQ"),
    ("PushDimmer", "AQ"),
    ("AlarmClock", "Buzzer"),
    ("WindowsMonitor", "Opened"),
    ("JoinWindowSensor", "Position"),
    ("PresenceDetector", "Combined"),
    ("AcControl", "Status"),
    ("Ventilation", "Fan"),
    ("PVProductionForecast", "Power"),
    ("MeterPUni", "Reading"),
    ("MeterPBi", "Power"),
    ("MeterPSt", "Power"),
    ("StatusMonitor", "LastChange"),
    ("LoadShed", "AvailablePower"),
    ("EnergyManager2", "Next"),
    ("SpotOpt", "Active"),
    ("AnalogDiffTrigger", "Q"),
    ("Validator", "Value"),
    ("StepSel", "AQ"),
    ("Sequencer", "AQ"),
    ("TextGenerator", "Txt"),
    ("VirtualIn", "Q"),
    ("VirtualHttpInCmd", "AQ"),
    ("VirtualUdpInCmd", "AQ"),
    ("ModbusASensor", "Q"),
    ("ModbusSensor", "Q"),
    ("OutputRef", "AQ"),
    ("OutputRefLM", "AQ"),
    ("TreeSensor", "Q"),
    ("TreeAsensor", "AQ"),
    ("LoxAIRsensor", "Q"),
    ("LoxAIRAsensor", "AQ"),
    ("DigitalIn", "Q"),
    ("VoltageIn", "AQ"),
    ("Lox1wireAsensor", "AQ"),
];

/// Ports whose key reads well enough but whose family has one name.
fn generic(block_type: &str, key: &str) -> Option<&'static str> {
    Some(match key {
        "I" | "Input" => "In",
        "InputTrigger" => "Trigger",
        "InputTriggerUp" => "TriggerUp",
        "InputTriggerDown" => "TriggerDown",
        "InputEnable" => "Enable",
        "InputInvert" => "Invert",
        "InputDisable" => "Disable",
        "InputS" => "Set",
        "InputR" => "Reset",
        "InputDir" => "Direction",
        "InputResetAll" => "ResetAll",
        "RtD" => "ResetToDefault",
        _ => {
            // `I<n>` and `Input<n>` are `In<n>`; a lighting controller's
            // `AQ<n>` circuits keep their key.
            let n = key
                .strip_prefix("InputTrigger ")
                .or_else(|| key.strip_prefix("Input"))
                .or_else(|| key.strip_prefix('I'))?;
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let _ = block_type;
            return Some(intern(&format!("In{n}")));
        }
    })
}

/// Curated names per type, where the key says nothing a reader knows.
fn explicit(block_type: &str, key: &str) -> Option<&'static str> {
    let table: &[(&str, &str)] = match block_type {
        "PushButton" | "SRFlipFlop" => &[("InputTrigger", "Toggle")],
        "DayTimer" => &[
            ("InputTrigger", "Activate"),
            ("AQm", "ActiveMode"),
            ("AQmt", "RemainingTime"),
        ],
        "PulseGen" => &[("TimeHigh", "OnTime"), ("TimeLow", "OffTime")],
        "OnPulseDelay" => &[("Time", "PulseTime")],
        "StairwayLS" => &[
            ("TimeHigh", "Time"),
            ("TimeWarn", "WarnBefore"),
            ("WarnTime", "WarnDuration"),
        ],
        "Minmax" => &[("AQmin", "Min"), ("AQmax", "Max")],
        "TimeMinmax" => &[("AQmin", "Min"), ("AQmax", "Max")],
        "AnalogStepper" => &[("Dir", "Direction")],
        "LongClick" => &[
            ("Max", "Interval"),
            ("Time", "PulseTime"),
            ("V1", "Value1"),
            ("V2", "Value2"),
            ("V3", "Value3"),
            ("V4", "Value4"),
        ],
        "MultiClick" => &[
            ("Max", "ClickTime"),
            ("Time", "PulseTime"),
            ("V1", "Value1"),
            ("V2", "Value2"),
            ("V3", "Value3"),
            ("V4", "Value4"),
        ],
        "Heatcurve" => &[
            ("Input", "Target"),
            ("Outer", "Outdoor"),
            ("Transconductance", "Slope"),
            ("Translate", "Offset"),
            ("Qe", "Invalid"),
        ],
        "Radio" => &[
            ("InputTriggerP", "Next"),
            ("InputTriggerM", "Previous"),
            ("InputSel", "Select"),
            ("Max", "MaxOutputs"),
            ("Mode", "SkipOff"),
        ],
        "Radio2" => &[
            ("InputTriggerP", "Next"),
            ("InputTriggerM", "Previous"),
            ("InputSel", "Select"),
            ("Max", "MaxOutputs"),
            ("Mode", "SkipOff"),
        ],
        "PushDimmer" => &[
            ("InputTrigger 1", "Toggle"),
            ("InputTriggerP", "DimUp"),
            ("InputTriggerM", "DimDown"),
            ("Pos", "Set"),
            ("Switchtime", "ClickTime"),
            ("Steptime", "StepTime"),
            ("Wrap", "DimWrap"),
            ("NoLast", "OnToMax"),
        ],
        "AlarmClock" => &[
            ("Acknowledge", "Confirm"),
            ("Deactivate", "DisableAlarms"),
            ("TgMe", "Toggle"),
            ("TMe", "SetTime"),
            ("AlarmTime", "MaxAlarmTime"),
            ("PrepTime", "PreAlarmTime"),
            ("BrightInact", "BrightnessInactive"),
            ("BrightAct", "BrightnessActive"),
            ("ParWakeAlarmSound", "Sound"),
            ("ParWakeAlarmVolume", "SoundVolume"),
            ("ParWakeAlarmSloping", "SoundFadeIn"),
            ("QTa", "AlarmStart"),
            ("QTe", "AlarmEnd"),
            ("Qa", "Buzzer"),
            ("Qat", "Alarm"),
            ("QTp", "PreAlarm"),
            ("QMe", "DefaultAlarmOn"),
            ("AQs", "SnoozeLeft"),
            ("QTna", "NextAlarm"),
        ],
        "Door" => &[
            ("Trigger", "Toggle"),
            ("InputStop", "Off"),
            ("InputPo", "PartlyOpen"),
            ("EndOpen", "BlockOpen"),
            ("EndClose", "BlockClose"),
            ("InputDisable", "Disable"),
            ("Type", "Animation"),
            ("PulseOpen", "OpenTime"),
            ("PulseClose", "CloseTime"),
            ("PoPos", "PartlyOpenPosition"),
            ("PulseHigh", "PulseTime"),
            ("PulseLow", "PulsePause"),
            ("TimeBlock", "MotorLockTime"),
            ("TimeHigh", "LightOnTime"),
            ("TimeLow", "LightOffTime"),
            ("OutputTrigger", "Pulse"),
            ("OutputOpen", "OpenOut"),
            ("OutputClose", "CloseOut"),
            ("OutputActive", "Moving"),
            ("OutputPos", "Position"),
        ],
        "WindowsMonitor" => &[
            ("Wh", "Handle"),
            ("W", "OpenContact"),
            ("Wt", "TiltContact"),
            ("Wl", "SecuredContact"),
            ("AQo", "Opened"),
            ("AQt", "Tilted"),
            ("AQc", "Closed"),
            ("AQof", "Offline"),
            ("AQl", "Secured"),
            ("AQu", "Unlocked"),
            ("TQ", "LastTriggered"),
            ("TQo", "Unsecured"),
        ],
        "JoinWindowSensor" => &[
            ("W", "Open"),
            ("Wt", "Tilted"),
            ("Wl", "Secured"),
            ("AQ", "Position"),
            ("Q", "IsOpen"),
        ],
        "PresenceDetector" => &[
            ("InputActivate", "Activate"),
            ("InputExtend", "Extend"),
            ("InputTrigger", "ActivateExtend"),
            ("InputReset", "Off"),
            ("DeviceActivate", "DeviceActivate"),
            ("ParamTOn", "ExtendTime"),
            ("ParamTWarn", "WarnTime"),
            ("OutputPresence", "Combined"),
            ("OutputActive", "Presence"),
            ("OutputOn", "Started"),
            ("OutputOff", "Ended"),
            ("OutputOnTime", "Duration"),
            ("OutputWarn", "Warning"),
            ("OutputDevOnTime", "DeviceOnTime"),
            ("OutputDevActiveTime", "DeviceActiveTime"),
        ],
        "AcControl" => &[
            ("toggle", "Toggle"),
            ("on", "On"),
            ("off", "Off"),
            ("inTempTarget", "Target"),
            ("inTempCurr", "Current"),
            ("inMode", "Mode"),
            ("inFan", "Fan"),
            ("inAirDir", "AirDirection"),
            ("inWin", "Window"),
            ("inPause", "Pause"),
            ("inLoadS", "LoadShed"),
            ("parHyst", "Hysteresis"),
            ("parOff", "TargetOffset"),
            ("parPause", "PauseTime"),
            ("minTemp", "MinTarget"),
            ("maxTemp", "MaxTarget"),
            ("status", "Status"),
            ("mode", "ModeOut"),
            ("fan", "FanOut"),
            ("airDir", "AirDirectionOut"),
            ("tempTarget", "TargetOut"),
            ("tempCurr", "CurrentOut"),
        ],
        "Ventilation" => &[
            ("IN_H_I", "Humidity"),
            ("IN_H_O", "HumidityOutdoor"),
            ("IN_A_I", "CO2"),
            ("IN_T_I", "Temperature"),
            ("IN_T_O", "SupplyTemperature"),
            ("IN_W_C", "Window"),
            ("IN_P", "Presence"),
            ("IN_S", "Off"),
            ("IN_SL", "Sleep"),
            ("IN_T", "Boost"),
            ("IN_E", "Exhaust"),
            ("IN_HE_D", "HeatExchangerOff"),
            ("IN_V_P_MAX", "PresenceIntensive"),
            ("IN_V_P_MIN", "PresenceBasic"),
            ("IN_T_T", "TargetTemperature"),
            ("IN_H_MAX", "MaxHumidity"),
            ("IN_H_MIN", "MinHumidity"),
            ("IN_A_MAX", "MaxCO2"),
            ("IN_P_H", "PresenceExtendTime"),
            ("IN_S_H", "SleepTime"),
            ("IN_V_MAX", "AbsenceIntensive"),
            ("IN_V_MIN", "AbsenceBasic"),
            ("IN_T_F", "FrostTemperature"),
            ("OUT_V", "Fan"),
            ("OUT_VE", "FanExhaust"),
            ("OUT_VI", "FanSupply"),
            ("OUT_HE", "HeatExchanger"),
            ("OUT_R", "Status"),
        ],
        "PVProductionForecast" => &[
            ("Ppwr", "Power"),
            ("Pp", "EnergyPeriod"),
            ("Ptd", "EnergyToday"),
            ("Pnd", "EnergyTomorrow"),
        ],
        "MeterPUni" => &[
            ("P", "Pulse"),
            ("F", "Frequency"),
            ("R", "Reset"),
            ("Np", "PulsesPerUnit"),
            ("Mro", "ReadingOffset"),
            ("OPf", "Power"),
            ("OMr", "Reading"),
            ("ORd", "ReadingToday"),
            ("ORld", "ReadingYesterday"),
            ("ORw", "ReadingWeek"),
            ("ORlw", "ReadingLastWeek"),
            ("ORm", "ReadingMonth"),
            ("ORlm", "ReadingLastMonth"),
            ("ORy", "ReadingYear"),
            ("ORly", "ReadingLastYear"),
        ],
        "MeterPBi" => &[
            ("P1", "PulseIn"),
            ("F1", "FrequencyIn"),
            ("P2", "PulseOut"),
            ("F2", "FrequencyOut"),
            ("R", "Reset"),
            ("Np1", "PulsesPerUnitIn"),
            ("Np2", "PulsesPerUnitOut"),
            ("Mro1", "ReadingOffsetIn"),
            ("Mro2", "ReadingOffsetOut"),
            ("OPf", "Power"),
            ("OMr1", "ReadingIn"),
            ("ORd1", "ReadingInToday"),
            ("ORld1", "ReadingInYesterday"),
            ("ORw1", "ReadingInWeek"),
            ("ORlw1", "ReadingInLastWeek"),
            ("ORm1", "ReadingInMonth"),
            ("ORlm1", "ReadingInLastMonth"),
            ("ORy1", "ReadingInYear"),
            ("ORly1", "ReadingInLastYear"),
            ("OMr2", "ReadingOut"),
            ("ORd2", "ReadingOutToday"),
            ("ORld2", "ReadingOutYesterday"),
            ("ORw2", "ReadingOutWeek"),
            ("ORlw2", "ReadingOutLastWeek"),
            ("ORm2", "ReadingOutMonth"),
            ("ORlm2", "ReadingOutLastMonth"),
            ("ORy2", "ReadingOutYear"),
            ("ORly2", "ReadingOutLastYear"),
        ],
        "MeterPSt" => &[
            ("P1", "PulseIn"),
            ("F1", "FrequencyIn"),
            ("P2", "PulseOut"),
            ("F2", "FrequencyOut"),
            ("R", "Reset"),
            ("Np1", "PulsesPerUnitIn"),
            ("Np2", "PulsesPerUnitOut"),
            ("Mro1", "ReadingOffsetIn"),
            ("Mro2", "ReadingOffsetOut"),
            ("OPf", "Power"),
            ("OMr1", "ReadingIn"),
            ("ORd1", "ReadingInToday"),
            ("ORld1", "ReadingInYesterday"),
            ("ORw1", "ReadingInWeek"),
            ("ORlw1", "ReadingInLastWeek"),
            ("ORm1", "ReadingInMonth"),
            ("ORlm1", "ReadingInLastMonth"),
            ("ORy1", "ReadingInYear"),
            ("ORly1", "ReadingInLastYear"),
            ("OMr2", "ReadingOut"),
            ("ORd2", "ReadingOutToday"),
            ("ORld2", "ReadingOutYesterday"),
            ("ORw2", "ReadingOutWeek"),
            ("ORlw2", "ReadingOutLastWeek"),
            ("ORm2", "ReadingOutMonth"),
            ("ORlm2", "ReadingOutLastMonth"),
            ("ORy2", "ReadingOutYear"),
            ("ORly2", "ReadingOutLastYear"),
            ("Slvl", "StorageLevel"),
            ("OSlvl", "OutStorageLevel"),
        ],
        "StatusMonitor" => &[
            ("Stat", "Status"),
            ("Csr", "CountOther"),
            ("Txlc", "LastChange"),
            ("API", "OutputAPI"),
            ("Cs1", "Count1"),
            ("Cs2", "Count2"),
            ("Cs3", "Count3"),
            ("Cs4", "Count4"),
            ("Cs5", "Count5"),
            ("Cs6", "Count6"),
            ("Cs7", "Count7"),
            ("Cs8", "Count8"),
            ("Cs9", "Count9"),
            ("Cs10", "Count10"),
        ],
        "LoadShed" => &[
            ("cP", "GridPower"),
            ("EV", "EnergyImport"),
            ("Tr", "NewInterval"),
            ("Reset", "Off"),
            ("maxP", "MaxPower"),
            ("maxTp", "MaxTechnicalPower"),
            ("aP", "AvailablePower"),
            ("aPPeak", "AvailablePeak"),
            ("AvgP", "AveragePower"),
            ("TsU", "IntervalTime"),
            ("maxPe", "Overload"),
            ("Sl1", "Status1"),
            ("Sl2", "Status2"),
            ("Sl3", "Status3"),
            ("Sl4", "Status4"),
            ("Sl5", "Status5"),
            ("Sl6", "Status6"),
            ("Sl7", "Status7"),
            ("Sl8", "Status8"),
            ("Sl9", "Status9"),
            ("Sl10", "Status10"),
            ("Sl11", "Status11"),
            ("Sl12", "Status12"),
            ("AQl1", "Lock1"),
            ("AQl2", "Lock2"),
            ("AQl3", "Lock3"),
            ("AQl4", "Lock4"),
            ("AQl5", "Lock5"),
            ("AQl6", "Lock6"),
            ("AQl7", "Lock7"),
            ("AQl8", "Lock8"),
            ("AQl9", "Lock9"),
            ("AQl10", "Lock10"),
            ("AQl11", "Lock11"),
            ("AQl12", "Lock12"),
        ],
        "EnergyManager2" => &[
            ("Gpwr", "GridPower"),
            ("Ppwr", "ProductionPower"),
            ("Spwr", "StoragePower"),
            ("Soc", "StateOfCharge"),
            ("Prio", "Priority"),
            ("Recalc", "Recalculate"),
            ("Reset", "Off"),
            ("O", "Offset"),
            ("MinSoc", "MinStateOfCharge"),
            ("MaxSpwr", "MaxStoragePower"),
            ("ONext", "Next"),
            ("OMinSoc", "OutMinStateOfCharge"),
            ("API", "OutputAPI"),
            ("IL1", "InLoad1"),
            ("IL2", "InLoad2"),
            ("IL3", "InLoad3"),
            ("IL4", "InLoad4"),
            ("IL5", "InLoad5"),
            ("IL6", "InLoad6"),
            ("IL7", "InLoad7"),
            ("IL8", "InLoad8"),
            ("IL9", "InLoad9"),
            ("IL10", "InLoad10"),
            ("IL11", "InLoad11"),
            ("IL12", "InLoad12"),
            ("OL1", "OutLoad1"),
            ("OL2", "OutLoad2"),
            ("OL3", "OutLoad3"),
            ("OL4", "OutLoad4"),
            ("OL5", "OutLoad5"),
            ("OL6", "OutLoad6"),
            ("OL7", "OutLoad7"),
            ("OL8", "OutLoad8"),
            ("OL9", "OutLoad9"),
            ("OL10", "OutLoad10"),
            ("OL11", "OutLoad11"),
            ("OL12", "OutLoad12"),
        ],
        "SpotOpt" => &[
            ("R", "Off"),
            ("Tn", "Demand"),
            ("Ta", "Period"),
            ("Mrt", "MinRuntime"),
            ("Mvh", "VeryHighPrice"),
            ("Var1", "FormulaI2"),
            ("Var2", "FormulaI3"),
            ("Act", "Active"),
            ("Uc", "CurrentPrice"),
            ("vHigh", "VeryHigh"),
            ("vLow", "VeryLow"),
            ("Max", "HighestPrice"),
            ("Min", "LowestPrice"),
            ("Avg", "AveragePrice"),
            ("Nv", "NextPrice"),
            ("Tr", "Trigger"),
            ("U0", "Price0"),
            ("U1", "Price1"),
            ("U2", "Price2"),
            ("U3", "Price3"),
            ("U4", "Price4"),
            ("U5", "Price5"),
            ("U6", "Price6"),
            ("U7", "Price7"),
            ("U8", "Price8"),
            ("U9", "Price9"),
            ("U10", "Price10"),
            ("U11", "Price11"),
            ("U12", "Price12"),
            ("U13", "Price13"),
            ("U14", "Price14"),
            ("U15", "Price15"),
            ("U16", "Price16"),
            ("U17", "Price17"),
            ("U18", "Price18"),
            ("U19", "Price19"),
            ("U20", "Price20"),
            ("U21", "Price21"),
            ("U22", "Price22"),
            ("U23", "Price23"),
        ],
        "MailGen" => &[
            ("I1", "In1"),
            ("I2", "In2"),
            ("I3", "In3"),
            ("I4", "In4"),
            ("I5", "In5"),
            ("I6", "In6"),
            ("I7", "In7"),
            ("I8", "In8"),
            ("UserID", "UserId"),
            ("Td", "TriggerDelay"),
            ("Tu", "UpdateInterval"),
        ],
        "CallGen" => &[
            ("I1", "In1"),
            ("I2", "In2"),
            ("I3", "In3"),
            ("I4", "In4"),
            ("I5", "In5"),
            ("I6", "In6"),
            ("I7", "In7"),
            ("I8", "In8"),
            ("UserID", "UserId"),
            ("Td", "TriggerDelay"),
            ("Tu", "UpdateInterval"),
            ("Q0", "Key0"),
            ("Q1", "Key1"),
            ("Q2", "Key2"),
            ("Q3", "Key3"),
            ("Q4", "Key4"),
            ("Q5", "Key5"),
            ("Q6", "Key6"),
            ("Q7", "Key7"),
            ("Q8", "Key8"),
            ("Q9", "Key9"),
        ],
        "AnalogMultiplexer" => &[("InputDisable", "Off")],
        "AnalogComparator" => &[("On", "OnValue"), ("Off", "OffValue")],
        "AnalogDiffTrigger" => &[("On", "Threshold"), ("Delta", "Difference")],
        "AnalogWatchdog" => &[
            ("InputDisable", "Off"),
            ("Threshold", "UpperThreshold"),
            ("Threshold2", "LowerThreshold"),
        ],
        "PWM" => &[("InputEnable", "Off"), ("PT", "Period")],
        "Validator" => &[
            ("inval", "In"),
            ("enable", "Enable"),
            ("mintime", "ChangeInterval"),
            ("minval", "Min"),
            ("maxval", "Max"),
            ("delay", "Delay"),
            ("outval", "Value"),
            ("error", "Error"),
        ],
        "PushButton2" => &[("InputTriggerOn", "On"), ("InputTriggerOff", "Off")],
        "PushButtonSel" => &[
            ("InputTrigger", "Up"),
            ("InputPos", "Set"),
            ("Repeat", "RepeatTime"),
            ("Def", "Default"),
        ],
        "PushButton2Sel" => &[
            ("InputTrigger 1", "Up"),
            ("InputTrigger 2", "Down"),
            ("InputPos", "Set"),
            ("Repeat", "RepeatTime"),
            ("Def", "Default"),
        ],
        "StepSel" => &[
            ("InputTriggerP", "Next"),
            ("InputTriggerM", "Previous"),
            ("InputSel", "Select"),
            ("Max", "MaxOutputs"),
            ("Mode", "SkipOff"),
        ],
        "MultiFuncSW" => &[
            ("InputTrigger", "Toggle"),
            ("TimeHigh", "Time"),
            ("TimeWarn", "WarnBefore"),
            ("TimeTrigger", "LongClickTime"),
            ("WarnTime", "WarnDuration"),
        ],
        "PI" => &[
            ("Input", "Actual"),
            ("InputAuto", "Auto"),
            ("InputReset", "Off"),
            ("P", "Kp"),
            ("I", "Ki"),
            ("Trigger", "Threshold"),
            ("MV", "ManualValue"),
        ],
        "PID" => &[
            ("Input", "Actual"),
            ("InputAuto", "Auto"),
            ("InputReset", "Off"),
            ("P", "Kp"),
            ("I", "Ki"),
            ("Trigger", "Threshold"),
            ("MV", "ManualValue"),
            ("D", "Kd"),
        ],
        "Ramp" => &[
            ("InputEnable", "Off"),
            ("InputSelect", "Select"),
            ("InputStop", "Stop"),
            ("Rate", "Step"),
        ],
        "DewPoint" => &[
            ("Temp", "Temperature"),
            ("Humid", "Humidity"),
            ("Baro", "Pressure"),
            ("Off", "Offset"),
            ("DewP", "DewPoint"),
        ],
        "BinDecoder" => &[
            ("Q1", "Bit0"),
            ("Q2", "Bit1"),
            ("Q3", "Bit2"),
            ("Q4", "Bit3"),
            ("Q5", "Bit4"),
            ("Q6", "Bit5"),
            ("Q7", "Bit6"),
            ("Q8", "Bit7"),
            ("Q9", "Bit8"),
            ("Q10", "Bit9"),
            ("Q11", "Bit10"),
            ("Q12", "Bit11"),
            ("Q13", "Bit12"),
            ("Q14", "Bit13"),
            ("Q15", "Bit14"),
            ("Q16", "Bit15"),
            ("Q17", "Bit16"),
            ("Q18", "Bit17"),
            ("Q19", "Bit18"),
            ("Q20", "Bit19"),
            ("Q21", "Bit20"),
            ("Q22", "Bit21"),
            ("Q23", "Bit22"),
            ("Q24", "Bit23"),
            ("Q25", "Bit24"),
            ("Q26", "Bit25"),
            ("Q27", "Bit26"),
            ("Q28", "Bit27"),
            ("Q29", "Bit28"),
            ("Q30", "Bit29"),
            ("Q31", "Bit30"),
            ("Q32", "Bit31"),
        ],
        "BinEncoder" => &[
            ("Input1", "Bit0"),
            ("Input2", "Bit1"),
            ("Input3", "Bit2"),
            ("Input4", "Bit3"),
            ("Input5", "Bit4"),
            ("Input6", "Bit5"),
            ("Input7", "Bit6"),
            ("Input8", "Bit7"),
            ("Input9", "Bit8"),
            ("Input10", "Bit9"),
            ("Input11", "Bit10"),
            ("Input12", "Bit11"),
            ("Input13", "Bit12"),
            ("Input14", "Bit13"),
            ("Input15", "Bit14"),
            ("Input16", "Bit15"),
            ("Input17", "Bit16"),
            ("Input18", "Bit17"),
            ("Input19", "Bit18"),
            ("Input20", "Bit19"),
            ("Input21", "Bit20"),
            ("Input22", "Bit21"),
            ("Input23", "Bit22"),
            ("Input24", "Bit23"),
            ("Input25", "Bit24"),
            ("Input26", "Bit25"),
            ("Input27", "Bit26"),
            ("Input28", "Bit27"),
            ("Input29", "Bit28"),
            ("Input30", "Bit29"),
            ("Input31", "Bit30"),
            ("Input32", "Bit31"),
        ],
        "Shift" => &[("InputData", "Data")],
        "Sequencer" => &[
            ("InputPos", "Position"),
            ("Max", "MaxOutputs"),
            ("Def", "Default"),
        ],
        "RSFlipFlop" => &[("InputTrigger", "Toggle")],
        "Mod" => &[("AQ", "Remainder"), ("AQ2", "DecimalRemainder")],
        "RandomGen" => &[("TimeOn", "MaxOnDelay"), ("TimeOff", "MaxOffDelay")],
        "Rand" => &[
            ("Input", "Trigger"),
            ("InputEnable", "Disable"),
            ("Minimum", "Min"),
            ("Maximum", "Max"),
            ("Factor", "Step"),
        ],
        "TextGenerator" => &[
            ("Td", "TriggerDelay"),
            ("Tu", "UpdateInterval"),
            ("TQ", "Txt"),
            ("TQ1", "Txt1"),
            ("TQ2", "Txt2"),
            ("TQ3", "Txt3"),
            ("TQ4", "Txt4"),
        ],
        "WipingRelay" => &[("TimeOn", "Time")],
        "PulseBy" => &[("Time", "PulseTime")],
        "AMemory" => &[("Trigger", "Set")],
        "Avg" => &[("Max", "Count"), ("Time", "Cycle")],
        "Int" => &[("Mode", "Rounding")],
        "Counter" => &[("EndValue", "Limit")],
        "HourCounter" => &[
            ("Maintenance", "MaintenanceInterval"),
            ("AQl", "LastStart"),
            ("AQr", "RemainingTime"),
        ],
        "Code16" => &[
            ("TI1", "TextIn1"),
            ("TI2", "TextIn2"),
            ("TI3", "TextIn3"),
            ("AI1", "In1"),
            ("AI2", "In2"),
            ("AI3", "In3"),
            ("AI4", "In4"),
            ("AI5", "In5"),
            ("AI6", "In6"),
            ("AI7", "In7"),
            ("AI8", "In8"),
            ("AI9", "In9"),
            ("AI10", "In10"),
            ("AI11", "In11"),
            ("AI12", "In12"),
            ("AI13", "In13"),
            ("TQ1", "TextOut1"),
            ("TQ2", "TextOut2"),
            ("TQ3", "TextOut3"),
            ("AQ1", "Out1"),
            ("AQ2", "Out2"),
            ("AQ3", "Out3"),
            ("AQ4", "Out4"),
            ("AQ5", "Out5"),
            ("AQ6", "Out6"),
            ("AQ7", "Out7"),
            ("AQ8", "Out8"),
            ("AQ9", "Out9"),
            ("AQ10", "Out10"),
            ("AQ11", "Out11"),
            ("AQ12", "Out12"),
            ("AQ13", "Out13"),
            ("TeQ", "ErrorText"),
        ],
        "AutoJalousie" | "CentralShade" => &[
            ("InputTrigger", "Toggle"),
            ("EnAutoShade", "DisableAutoShade"),
            ("ReactAutoShade", "RestartAutoShade"),
            ("ManualPosition", "ManualPosition"),
            ("ManualLamelle", "ManualSlats"),
            ("Gesture", "T5"),
            ("SO", "SafetyPosition"),
            ("AutMode", "AutoShadeMode"),
            ("MinPulse", "LongClick"),
            ("DblClk", "DoubleClick"),
            ("DirTol", "DirToleranceIn"),
            ("DirTol2", "DirToleranceOut"),
            ("SRoff", "SunriseOffset"),
            ("SSoff", "SunsetOffset"),
            ("TimeEnd", "OpenTime"),
            ("TimeEndDown", "CloseTime"),
            ("TimeBlock", "MotorLock"),
            ("TurnOffset", "BacklashReverse"),
            ("Deadtime", "BacklashSame"),
            ("MinMove", "MinTravel"),
            ("Back", "ReturnTime"),
            ("Rdd", "ReferenceDown"),
            ("Width", "SlatWidth"),
            ("Space", "SlatSpacing"),
            ("OutputUp", "MotorUp"),
            ("OutputDown", "MotorDown"),
            ("OutputPos", "Position"),
            ("OutputLPos", "SlatPosition"),
            ("OutputAutoShade", "AutoShadeActive"),
            ("OutputSafety", "SafetyActive"),
            ("OutputLock", "Locked"),
            ("OutOpen", "OpenCount"),
            ("OutClose", "ClosedCount"),
        ],
        "LightController2" | "CentralLight" => &[
            ("InputTriggerUp", "NextMood"),
            ("InputTriggerDown", "PrevMood"),
            ("EnMove", "DisablePresence"),
            ("Move", "Motion"),
            ("AlarmClock", "Buzzer"),
            ("MasterBr", "MasterBrightness"),
            ("MoveOn", "MotionExtend"),
            ("MoveIgnore", "PresenceTimeout"),
            ("Steptime", "StepTime"),
            ("Wrap", "DimMode"),
            ("NoLast", "LastValue"),
            ("MoveScene", "PresenceMood"),
            ("MaxP", "DoubleClickTime"),
            ("MoveTimeout", "ManualTimeout"),
            ("RGBalt", "RgbAlternative"),
            ("SceneMixTime", "MoodMixTime"),
            ("AlarmClockPeriod", "BuzzerFade"),
            ("DayMinTemp", "MinColorTemp"),
            ("DayMaxTemp", "MaxColorTemp"),
            ("AlarmPeriod", "AlarmInterval"),
            ("Scene", "Mood"),
            ("OutputReset", "DoubleClick"),
            ("OutputResetAll", "TripleClick"),
            ("OutActive", "ActiveCount"),
        ],
        "HeatIRoomController2" => &[
            ("AMode", "Mode"),
            ("Input", "SetTemp"),
            ("Temp", "RoomTemp"),
            ("Save", "Eco"),
            ("Save2", "BuildingProtection"),
            ("Move", "Presence"),
            ("DisMv", "DisablePresence"),
            ("TempO", "OutdoorTemp"),
            ("InCo2", "Co2"),
            ("InHumid", "Humidity"),
            ("inFan", "Fan"),
            ("inAirDir", "AirDirection"),
            ("TComfort", "ComfortHeat"),
            ("TComfortC", "ComfortCool"),
            ("TComfortHC", "ComfortHeatCool"),
            ("TDiff", "ComfortDeviation"),
            ("TShadeHeat", "ShadeHeat"),
            ("TShadeCool", "ShadeCool"),
            ("TSaveL", "EcoHeat"),
            ("TSaveU", "EcoCool"),
            ("TSave", "EcoDeviation"),
            ("TDeepSleep", "FrostProtection"),
            ("TMax", "HeatProtection"),
            ("TimeMove", "ValveMoveDays"),
            ("TimeC", "ComfortExtend"),
            ("TimeS", "EcoExtend"),
            ("TimeMv", "PresenceExtend"),
            ("THCelvin", "HeatingSpeed"),
            ("TCCelvin", "CoolingSpeed"),
            ("TPWM", "PwmInterval"),
            ("TWin", "WindowDelay"),
            ("TExcess", "ExcessOffset"),
            ("AQh", "Heating"),
            ("AQc", "Cooling"),
            ("AQhc", "HeatingCooling"),
            ("AQh1", "Heating1"),
            ("AQc1", "Cooling1"),
            ("AQhc1", "HeatingCooling1"),
            ("AQh2", "Heating2"),
            ("AQc2", "Cooling2"),
            ("AQhc2", "HeatingCooling2"),
            ("AQh3", "Heating3"),
            ("AQc3", "Cooling3"),
            ("AQhc3", "HeatingCooling3"),
            ("Qs", "ShadeDemand"),
            ("AQs", "HeatCoolMode"),
            ("Qe", "Error"),
            ("Qa", "ErrorText"),
            ("AQt", "TargetTemp"),
            ("AQhm", "ScheduleMode"),
            ("AQtm", "TempMode"),
            ("Qb", "Boost"),
        ],
        "Irrigation" => &[
            ("A", "Activate"),
            ("AIv", "SelectValve"),
            ("Rf", "RainForecast"),
            ("Ra", "Rain"),
            ("MaxP", "MaxForecast"),
            ("MaxR", "MaxRain"),
            ("Tv1", "ValveTime1"),
            ("Tv2", "ValveTime2"),
            ("Tv3", "ValveTime3"),
            ("Tv4", "ValveTime4"),
            ("Tv5", "ValveTime5"),
            ("Tv6", "ValveTime6"),
            ("Tv7", "ValveTime7"),
            ("Tv8", "ValveTime8"),
            ("Qp", "Pump"),
            ("Qv1", "Valve1"),
            ("Qv2", "Valve2"),
            ("Qv3", "Valve3"),
            ("Qv4", "Valve4"),
            ("Qv5", "Valve5"),
            ("Qv6", "Valve6"),
            ("Qv7", "Valve7"),
            ("Qv8", "Valve8"),
            ("AQv", "ActiveValve"),
        ],
        "Alarm" => &[
            ("DisMv", "DisablePresence"),
            ("Delay", "ArmDelay"),
            ("MaxDurOut", "MaxDuration"),
            ("IInit", "ArmOpenContact"),
            ("TM", "TestMode"),
            ("TQ1", "SilentDelay"),
            ("TQ2", "AudibleDelay"),
            ("TQ3", "VisualDelay"),
            ("TQ4", "InternalDelay"),
            ("TQ5", "ExternalDelay"),
            ("TQ6", "RemoteDelay"),
            ("TI", "MinPulse"),
            ("WI2", "SecondSensorWindow"),
            ("Q1", "Silent"),
            ("Q2", "Audible"),
            ("Q3", "Visual"),
            ("Q4", "Internal"),
            ("Q5", "External"),
            ("Q6", "Remote"),
            ("AQ", "SensorCount"),
            ("QT", "Test"),
            ("AQr", "RemainingDelay"),
            ("TQ", "Cause"),
            ("OutTime", "LastAlarmTime"),
            ("Qo", "WindowOpen"),
            ("TTS", "OpenWindowsText"),
        ],
        "SmokeAlarm" => &[
            ("InputAlarm", "Smoke"),
            ("InputAlarmW", "Water"),
            ("InputAlarmS", "ArcFault"),
            ("InputTemp", "Temperature"),
            ("OutAlarm1", "PreAlarm"),
            ("OutAlarm2", "MainAlarm"),
            ("OutSilent", "PreAlarmSignal"),
            ("OutHorn", "MainAlarmSignal"),
            ("OutNumAlarms", "SensorCount"),
            ("OutAlarmTest", "Test"),
            ("OutText", "Cause"),
            ("OutTime", "LastAlarmTime"),
        ],
        "EFM" => &[
            ("R", "Reset"),
            ("Pre", "ExportPrice"),
            ("Pri", "ImportPrice"),
            ("OGpwr", "GridPower"),
            ("OPpwr", "ProductionPower"),
            ("OCpwr", "ConsumptionPower"),
            ("OSpwr", "StoragePower"),
            ("OEd", "ExportedToday"),
            ("OId", "ImportedToday"),
            ("OPd", "ProducedToday"),
            ("OCd", "ConsumedToday"),
            ("OScd", "SelfConsumedToday"),
            ("OCo2d", "Co2SavedToday"),
            ("OYd", "YieldToday"),
        ],
        "TpfController" => &[
            ("inpres", "Presence"),
            ("indnd", "DoNotDisturb"),
            ("inlbt", "LightByTouch"),
            ("inroomlight", "RoomLight"),
            ("indaylight", "Daylight"),
            ("inbrightness", "Brightness"),
            ("insetpoint", "Setpoint"),
            ("inoff", "Off"),
            ("indis", "Disable"),
            ("indisplay", "DisplayOn"),
            ("inbacklight", "BacklightOn"),
            ("inText", "Text"),
            ("maxbrightness", "BrightnessLimit"),
            ("parsetpoint1", "DarkPresence"),
            ("parsetpoint2", "DarkAbsence"),
            ("parsetpoint3", "LightPresence"),
            ("parsetpoint4", "LightAbsence"),
            ("parsetpoint5", "BrightPresence"),
            ("parsetpoint6", "BrightAbsence"),
            ("parsetpointFB", "DefaultBrightness"),
            ("outsetpoint", "Backlight"),
            ("outsetpointdisplay", "DisplayBrightness"),
            ("outpresence", "PresenceActive"),
            ("outroomlight", "RoomLightActive"),
            ("outdaylight", "Bright"),
            ("outbrightness", "OutBrightness"),
        ],
        "NfcCodeTouch" => &[
            ("Lr", "LedRed"),
            ("Lg", "LedGreen"),
            ("Lb", "LedBlue"),
            ("Lw", "LedWhite"),
            ("Au", "Authentication"),
            ("La", "NightLight"),
            ("Lon", "ButtonLight"),
            ("Bg", "BellGreen"),
            ("Lbr", "Brightness"),
            ("TQ", "LastAuth"),
            ("TQU", "LastUser"),
            ("TQU2", "LastUserName"),
            ("TQU3", "LastUserId"),
            ("TQo", "LastOutput"),
            ("TQt", "LastTime"),
            ("Qd", "Denied"),
            ("Qa", "Granted"),
            ("Qn", "OutputNumber"),
            ("Be", "Bell"),
            ("BeSel", "BellSelect"),
        ],
        "Intercom" => &[
            ("Ib", "RingBell"),
            ("Lon", "ButtonLight"),
            ("Lbr", "Brightness"),
            ("Tp", "PulseTime"),
            ("Qb", "Bell"),
            ("Qmute", "Muted"),
        ],
        "MeterDig" => &[
            ("A", "Active"),
            ("R", "Reset"),
            ("Ppwr", "Power"),
            ("Mro", "ReadingOffset"),
            ("OPf", "OutPower"),
            ("OMr", "Reading"),
            ("ORd", "ReadingToday"),
            ("ORld", "ReadingYesterday"),
            ("ORw", "ReadingWeek"),
            ("ORlw", "ReadingLastWeek"),
            ("ORm", "ReadingMonth"),
            ("ORlm", "ReadingLastMonth"),
            ("ORy", "ReadingYear"),
            ("ORly", "ReadingLastYear"),
        ],
        "MeterAbsUni" => &[
            ("Pf", "Power"),
            ("Mr", "ReadingIn"),
            ("R", "Reset"),
            ("Mro", "ReadingOffset"),
            ("OPf", "OutPower"),
            ("OMr", "Reading"),
            ("ORd", "ReadingToday"),
            ("ORld", "ReadingYesterday"),
            ("ORw", "ReadingWeek"),
            ("ORlw", "ReadingLastWeek"),
            ("ORm", "ReadingMonth"),
            ("ORlm", "ReadingLastMonth"),
            ("ORy", "ReadingYear"),
            ("ORly", "ReadingLastYear"),
        ],
        "MeterAbsBi" | "MeterAbsSt" => &[
            ("Pf", "Power"),
            ("Mr1", "ReadingIn"),
            ("Mr2", "ReadingOut"),
            ("Slvl", "StorageLevel"),
            ("R", "Reset"),
            ("Mro1", "ReadingOffsetIn"),
            ("Mro2", "ReadingOffsetOut"),
            ("OPf", "OutPower"),
            ("OMr1", "ReadingInOut"),
            ("ORd1", "ReadingInToday"),
            ("ORld1", "ReadingInYesterday"),
            ("ORw1", "ReadingInWeek"),
            ("ORlw1", "ReadingInLastWeek"),
            ("ORm1", "ReadingInMonth"),
            ("ORlm1", "ReadingInLastMonth"),
            ("ORy1", "ReadingInYear"),
            ("ORly1", "ReadingInLastYear"),
            ("OMr2", "ReadingOutOut"),
            ("ORd2", "ReadingOutToday"),
            ("ORld2", "ReadingOutYesterday"),
            ("ORw2", "ReadingOutWeek"),
            ("ORlw2", "ReadingOutLastWeek"),
            ("ORwl2", "ReadingOutLastWeek"),
            ("ORm2", "ReadingOutMonth"),
            ("ORlm2", "ReadingOutLastMonth"),
            ("ORy2", "ReadingOutYear"),
            ("ORly2", "ReadingOutLastYear"),
            ("OSlvl", "OutStorageLevel"),
        ],
        _ => &[],
    };
    table.iter().find(|(k, _)| *k == key).map(|(_, n)| *n)
}

/// A `'static` copy of a computed name (`In12`), made once.
fn intern(s: &str) -> &'static str {
    static POOL: OnceLock<std::sync::Mutex<BTreeMap<String, &'static str>>> = OnceLock::new();
    let pool = POOL.get_or_init(Default::default);
    let mut pool = pool.lock().expect("name pool");
    if let Some(v) = pool.get(s) {
        return v;
    }
    let leaked: &'static str = Box::leak(s.to_string().into_boxed_str());
    pool.insert(s.to_string(), leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    // Types outside the connector table store the same port under
    // different keys; the source names it the same way on all of them.
    #[test]
    fn key_among_reverses_name_of_on_any_type() {
        let cases: &[(&str, &[&str], &str, &str)] = &[
            (
                "AnalogScaler",
                &["Input", "Src1", "Dst1", "AQ"],
                "In",
                "Input",
            ),
            (
                "SomeFlipFlop",
                &["InputS", "InputTrigger", "InputR", "Q"],
                "Set",
                "InputS",
            ),
            (
                "SomeFlipFlop",
                &["InputS", "InputTrigger", "InputR", "Q"],
                "Reset",
                "InputR",
            ),
            (
                "SomeFlipFlop",
                &["InputS", "InputTrigger", "InputR", "Q"],
                "Trigger",
                "InputTrigger",
            ),
            ("SomeActuator", &["I", "Q"], "In", "I"),
            ("SomeLogic", &["Input1", "Input2", "Q"], "In2", "Input2"),
            // A key is its own name when it has no other.
            ("AnalogScaler", &["Input", "Src1"], "Src1", "Src1"),
        ];
        for (ty, keys, name, key) in cases {
            assert_eq!(key_among(ty, name, keys), Some(*key), "{ty}.{name}");
            assert_eq!(name_of(ty, key), *name, "{ty}.{key}");
        }
        assert_eq!(key_among("AnalogScaler", "Nope", &["Input"]), None);
        // Two keys that read the same: neither is picked.
        assert_eq!(key_among("Odd", "In", &["Input", "I0x"]), Some("Input"));
        assert_eq!(key_among("Odd", "In3", &["I3", "Input3"]), None);
    }
    use crate::connectors::{BUILTIN_TYPES, builtin};
    use std::collections::BTreeSet;

    fn every_type() -> Vec<&'static str> {
        let mut v: Vec<&str> = BUILTIN_TYPES.to_vec();
        v.extend(["InputRef", "OutputRef", "OutputRefLM"]);
        v
    }

    #[test]
    fn names_are_unique_and_clash_with_no_key() {
        for t in every_type() {
            let specs = builtin(t).unwrap();
            let names: BTreeSet<&str> = specs.iter().map(|s| s.name).collect();
            assert_eq!(names.len(), specs.len(), "{t}: duplicate source names");
            for s in specs {
                if let Some(other) = specs.iter().find(|o| o.key == s.name && o.key != s.key) {
                    panic!(
                        "{t}: `{}` names port `{}` but is the key of `{}`",
                        s.name, s.key, other.key
                    );
                }
            }
        }
    }

    #[test]
    fn names_round_trip_through_keys() {
        for t in every_type() {
            for s in builtin(t).unwrap() {
                assert_eq!(key_of(t, s.name), Some(s.key), "{t}.{}", s.name);
                assert_eq!(name_of(t, s.key), s.name);
            }
        }
    }

    #[test]
    fn families_and_curated_names() {
        assert_eq!(name_of("And", "I1"), "In1");
        assert_eq!(name_of("Equal", "Input2"), "In2");
        assert_eq!(name_of("Not", "I"), "In");
        assert_eq!(name_of("Monoflop", "InputTrigger"), "Trigger");
        assert_eq!(name_of("PushButton", "InputTrigger"), "Toggle");
        assert_eq!(name_of("MeterAbsBi", "Pf"), "Power");
        assert_eq!(name_of("Monoflop", "Reset"), "Reset");
        assert_eq!(name_of("LightController2", "AQ3"), "AQ3");
        assert_eq!(key_of("Monoflop", "Trigger"), Some("InputTrigger"));
        assert_eq!(key_of("Monoflop", "InputTrigger"), None);
        assert_eq!(renamed("Monoflop", "InputTrigger"), Some("Trigger"));
        assert_eq!(renamed("Monoflop", "Reset"), None);
    }

    /// A bare block name compiles only when the table holds the port's
    /// source name: `AQo` of a WindowsMonitor is `Opened`.
    #[test]
    fn default_outputs_are_source_names() {
        for (block_type, output) in DEFAULT_OUTPUTS {
            let Some(specs) = crate::connectors::builtin(block_type) else {
                continue;
            };
            assert!(
                specs
                    .iter()
                    .any(|s| s.name == *output && s.dir == crate::connectors::PortDir::Output),
                "{block_type}: `{output}` is no output name"
            );
        }
    }

    #[test]
    fn default_outputs() {
        assert_eq!(default_output("And"), Some("Q"));
        assert_eq!(default_output("Monoflop"), Some("Q"));
        assert_eq!(default_output("Formula"), Some("AQ"));
        assert_eq!(default_output("Add"), Some("AQ"));
        assert_eq!(default_output("VirtualIn"), Some("Q"));
        assert_eq!(default_output("Memory"), None);
        assert_eq!(default_output("AutoJalousie"), None);
        assert_eq!(default_output("TreeAsensor"), Some("AQ"));
    }
}
