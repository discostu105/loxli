//! What can be created, sorted for somebody who looks for a block: groups,
//! names and what each is for.

use loxone_config::kinds::{self, Kind};

use super::setting_words as words;

/// Shown first.
pub const COMMON: &[&str] = &[
    "PushButton",
    "LightController2",
    "AutoJalousie",
    "HeatIRoomController2",
    "DayTimer",
    "VirtualIn",
    "OffDelay",
    "Monoflop",
    "And",
    "Or",
    "Notification",
];

/// A type, another name than [`words::kind_name`] and another text than
/// [`words::purpose`]. Empty: that one.
type Row = (&'static str, &'static str, &'static str);

const GROUPS: &[(&str, &[Row])] = &[
    (
        "Light, blinds and switches",
        &[
            ("LightController2", "", ""),
            ("PushButton", "", ""),
            ("PButtonT", "", ""),
            ("AutoJalousie", "", ""),
            (
                "PushButton2",
                "Switch with on and off",
                "One key switches on, another switches off.",
            ),
            ("MultiFuncSW", "", ""),
            (
                "StairwayLS",
                "Stairwell light",
                "Each press switches on for a while and warns before it goes off.",
            ),
            (
                "PushDimmer",
                "",
                "A click switches on or off, a long press dims.",
            ),
            ("CentralLight", "", ""),
            ("CentralShade", "", ""),
            ("RoofWindow", "", ""),
            ("CentralRoofwindow", "All windows", ""),
        ],
    ),
    (
        "Time",
        &[
            ("DayTimer", "", ""),
            ("PulseAt", "", ""),
            ("Monoflop", "", ""),
            ("OnDelay", "", ""),
            ("OffDelay", "", ""),
            (
                "OnOffDelay",
                "",
                "Switches on a while after its input, and off a while after it.",
            ),
            (
                "RetOnDelay",
                "Switch-on delay that stays on",
                "Switches on once its input has been on long enough, and stays on until a reset.",
            ),
            (
                "OnPulseDelay",
                "",
                "Gives a pulse a while after its input went on.",
            ),
            (
                "WipingRelay",
                "",
                "Switches on for a set time. A new pulse starts the time again.",
            ),
            ("EdgeWipingRelay", "", ""),
            ("PulseGen", "", ""),
            ("RandomGen", "", ""),
            (
                "AlarmClock",
                "",
                "Sounds at the times set in the app until somebody confirms it.",
            ),
        ],
    ),
    (
        "Logic",
        &[
            ("And", "AND", "On while all of its inputs are on."),
            ("Or", "OR", "On while at least one of its inputs is on."),
            ("Not", "NOT", "On while its input is off."),
            (
                "Xor",
                "Exclusive OR",
                "On while exactly one of its two inputs is on.",
            ),
            ("Memory", "", ""),
            (
                "FlipFlop",
                "Flip-flop, off wins",
                "One input switches on, the other off. Off wins.",
            ),
            (
                "SRFlipFlop",
                "Flip-flop, on wins",
                "One input switches on, another off, a third in turn. On wins.",
            ),
            (
                "RSFlipFlop",
                "Flip-flop with toggle",
                "One input switches on, another off, a third in turn. Off wins.",
            ),
            (
                "EdgeDetection",
                "Change detection",
                "Gives a pulse whenever its input goes on or off.",
            ),
            ("Switch2Button", "", ""),
            (
                "LongClick",
                "",
                "One key with up to four functions, by how long it is held.",
            ),
            (
                "MultiClick",
                "",
                "One key with up to four functions: single, double, triple and quadruple click.",
            ),
            (
                "Radio",
                "One of eight",
                "Eight outputs, one of them on at a time. The app shows their names.",
            ),
            (
                "Radio2",
                "One of sixteen",
                "Sixteen outputs, one of them on at a time. The app shows their names.",
            ),
            (
                "Sequencer",
                "",
                "Each pulse switches on to the next of up to eight outputs.",
            ),
            (
                "Shift",
                "",
                "Each pulse takes in one bit and moves the others on.",
            ),
            ("Code16", "Program in C", ""),
        ],
    ),
    (
        "Values and calculations",
        &[
            ("Formula", "", ""),
            ("Greater", "Greater than", ""),
            ("GreaterEqual", "Greater or equal", ""),
            ("Less", "Less than", ""),
            ("LessEqual", "Less or equal", ""),
            ("Equal", "Equal", ""),
            ("NotEqual", "Not equal", ""),
            ("AnalogThresholdTrigger", "", ""),
            (
                "AnalogDiffTrigger",
                "Threshold switch with a gap",
                "Switches on at a value, and off when it is some way below or above it.",
            ),
            (
                "AnalogComparator",
                "Difference switch",
                "On while two values are far enough apart.",
            ),
            (
                "AnalogWatchdog",
                "Range watch",
                "On when a value leaves its range.",
            ),
            (
                "Validator",
                "Value check",
                "Tells whether a value is within its limits and still changes.",
            ),
            ("Constant", "", "Always gives the same value."),
            ("Add", "", "Adds two values."),
            ("Add4", "", "Adds up to four values."),
            ("Sub", "", "Subtracts the second value from the first."),
            ("Mult", "", "Multiplies two values."),
            ("Div", "", "Divides the first value by the second."),
            (
                "Mod",
                "Remainder",
                "What is left when a value is divided by another.",
            ),
            (
                "Int",
                "Whole number",
                "Rounds a value down or to the nearest whole number.",
            ),
            ("Average", "", "The average of up to four values."),
            ("Avg", "", "The average of a value over some time."),
            (
                "Minmax",
                "",
                "The lowest and the highest of up to four values.",
            ),
            (
                "TimeMinmax",
                "Lowest and highest so far",
                "Remembers the lowest and the highest value until a reset.",
            ),
            (
                "AMinmax",
                "Value limit",
                "Keeps a value between a lowest and a highest one.",
            ),
            (
                "AnalogScaler",
                "",
                "Turns one range of values into another, for example 0 to 10 into 0 to 100.",
            ),
            (
                "AnalogStepper",
                "",
                "Each pulse raises or lowers a value by a step.",
            ),
            ("PushButtonSel", "Value by one key", ""),
            ("PushButton2Sel", "Value by two keys", ""),
            ("StepSel", "", ""),
            (
                "AnalogMultiplexer2",
                "One of two values",
                "Passes on one of two values, picked by an input.",
            ),
            (
                "AnalogMultiplexer",
                "One of four values",
                "Passes on one of four values, picked by an input.",
            ),
            ("AMemory", "", ""),
            ("Ramp", "", ""),
            ("PWM", "", ""),
            ("PI", "", ""),
            ("PID", "", ""),
            ("Rand", "", ""),
            ("BinDecoder", "Number to bits", ""),
            ("BinEncoder", "Bits to number", ""),
            (
                "Counter",
                "",
                "Counts pulses, and switches on at a set number.",
            ),
            (
                "UpDownCounter",
                "",
                "Counts pulses up or down, and switches at set numbers.",
            ),
            (
                "HourCounter",
                "Operating hours",
                "Counts how long something was on, and when it needs maintenance.",
            ),
        ],
    ),
    (
        "In the app",
        &[
            ("VirtualIn", "", ""),
            ("VirtualTextIn", "", ""),
            (
                "StateV",
                "Value in the app",
                "Shows a value in the app, and can record it.",
            ),
            (
                "State",
                "Status text",
                "Turns the state of up to eight inputs into a text for the app.",
            ),
            (
                "StatusMonitor",
                "",
                "Shows the state of several things and counts them by state.",
            ),
            (
                "TextGenerator",
                "",
                "Builds texts from values, for a display or a message.",
            ),
            (
                "PulseBy",
                "",
                "Gives a pulse when a text matches a pattern.",
            ),
        ],
    ),
    (
        "Climate and water",
        &[
            ("HeatIRoomController2", "", ""),
            (
                "AcControl",
                "",
                "Controls the power, the mode, the fan and the temperature of an air conditioner.",
            ),
            (
                "HvacAC",
                "Shared outdoor unit",
                "Switches the outdoor unit of several air conditioners between heating and cooling.",
            ),
            (
                "Ventilation",
                "",
                "Sets the fan by presence, humidity, CO2 and temperature.",
            ),
            ("Leaf", "", ""),
            ("ToiletFan", "", ""),
            (
                "Heatcurve",
                "",
                "The flow temperature for the temperature outside.",
            ),
            ("Heatmixer", "", ""),
            ("Heatmixer2", "", ""),
            ("DewPoint", "", ""),
            ("Irrigation", "", ""),
        ],
    ),
    (
        "Doors, presence and alarms",
        &[
            (
                "PresenceDetector",
                "",
                "On while a sensor reports somebody, and for a while after that.",
            ),
            ("CentralPresence", "All presence", ""),
            (
                "Door",
                "",
                "Opens, stops and closes by a key or the app, and knows its position.",
            ),
            (
                "CentralGate",
                "All gates",
                "Opens and closes several gates at once.",
            ),
            (
                "WindowsMonitor",
                "",
                "Counts the open, tilted and unlocked doors and windows and names them.",
            ),
            (
                "JoinWindowSensor",
                "",
                "Up to three contacts of one window become one position.",
            ),
            ("Alarm", "", ""),
            (
                "CentralAlarm",
                "All burglar alarms",
                "Arms and disarms several burglar alarms at once.",
            ),
            ("SmokeAlarm", "", ""),
            ("AlarmChain", "", ""),
            ("MailBox", "", ""),
        ],
    ),
    (
        "Energy and meters",
        &[
            ("EFM", "", ""),
            ("MeterAbsUni", "Meter", ""),
            ("MeterAbsBi", "Two-way meter", ""),
            ("MeterAbsSt", "Battery meter", ""),
            ("MeterDig", "Meter by rated power", ""),
            (
                "MeterPUni",
                "Pulse meter",
                "Turns the pulses of a meter into power and a reading.",
            ),
            (
                "MeterPBi",
                "Two-way pulse meter",
                "Turns the pulses for what comes in and what goes out into power and readings.",
            ),
            (
                "MeterPSt",
                "Battery pulse meter",
                "Turns the pulses of a battery's meter into power and readings.",
            ),
            (
                "EnergyManager2",
                "",
                "Switches things on in their order while there is power to spare.",
            ),
            (
                "LoadShed",
                "",
                "Switches things off in their order when the house takes too much power.",
            ),
            ("SpotOpt", "", "On in the cheapest hours of the day."),
            (
                "PVProductionForecast",
                "",
                "What a solar system can produce, from the weather service.",
            ),
            (
                "Wallbox",
                "",
                "Lets a car charge, limits its power and counts the energy.",
            ),
            ("WBEM", "", "Shares the power between several wallboxes."),
            (
                "Wind",
                "",
                "The wind speed from the pulses of a wind gauge, with an alarm.",
            ),
        ],
    ),
    (
        "Messages",
        &[
            ("Notification", "", ""),
            ("Mailer", "", "Sends a mail when something happens."),
            (
                "MailGen",
                "Mail with its own text",
                "Sends a mail with a text that other blocks make.",
            ),
            (
                "CallGen",
                "Phone call",
                "Calls a number and speaks a message.",
            ),
            ("Logger", "", ""),
            (
                "Tracker",
                "",
                "A list in the app of the latest things that happened.",
            ),
            ("CSysM", "", ""),
        ],
    ),
    (
        "Other devices in the network",
        &[
            ("VirtualHttpIn", "", ""),
            ("VirtualHttpInCmd", "", ""),
            ("VirtualUdpIn", "", ""),
            ("VirtualUdpInCmd", "", ""),
            ("VirtualOut", "", ""),
            ("VirtualOutCmd", "Command to a device", ""),
            ("ModbusServer", "", ""),
            ("ModbusDev", "", ""),
            (
                "ModbusASensor",
                "Modbus value",
                "Reads a number from a Modbus device.",
            ),
            (
                "ModbusSensor",
                "Modbus on or off",
                "Reads on or off from a Modbus device.",
            ),
            ("ModbusAActor", "", ""),
            ("Ping", "", ""),
        ],
    ),
    (
        "House",
        &[
            ("Place", "", "A room of the house, for the app."),
            (
                "Category",
                "",
                "What things are about, such as lights or heating, for the app.",
            ),
            ("Mode", "", ""),
            (
                "UserGroup",
                "User group",
                "People who may do the same, such as the children or guests.",
            ),
            (
                "CalendarEntry",
                "Days in the calendar",
                "Switches an operating mode on by itself, on one day or a range of days. For holidays and vacations.",
            ),
        ],
    ),
];

/// The name and the text of a type here. Empty: it has none of its own.
pub fn own(typ: &str) -> Option<(&'static str, &'static str)> {
    let mut rows = GROUPS.iter().flat_map(|(_, rows)| rows.iter());
    rows.find(|r| r.0 == typ).map(|r| (r.1, r.2))
}

/// A kind in words.
pub struct Said {
    pub kind: Kind,
    pub group: &'static str,
    pub name: String,
    pub help: String,
}

/// Everything that can be created, group by group.
pub fn all() -> Vec<Said> {
    let known = kinds::kinds();
    (GROUPS.iter())
        .flat_map(|(group, rows)| rows.iter().map(move |r| (*group, r)))
        .filter_map(|(group, (typ, ..))| {
            Some(Said {
                kind: *known.iter().find(|k| k.block_type == *typ)?,
                group,
                name: words::kind_name(typ),
                help: words::purpose(typ),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn everything_is_there_once_with_words() {
        let all = all();
        let shown: BTreeSet<&str> = all.iter().map(|s| s.kind.block_type).collect();
        let known: BTreeSet<&str> = kinds::kinds().iter().map(|k| k.block_type).collect();
        assert_eq!(shown, known);
        let rows: usize = GROUPS.iter().map(|g| g.1.len()).sum();
        assert_eq!(rows, known.len(), "one is there twice");
        assert!(COMMON.iter().all(|t| known.contains(t)));

        let names: BTreeSet<&str> = all.iter().map(|s| s.name.as_str()).collect();
        let twice: Vec<&str> = (all.iter().map(|s| s.name.as_str()))
            .filter(|n| all.iter().filter(|s| s.name == *n).count() > 1)
            .collect();
        assert_eq!(names.len(), all.len(), "same name: {twice:?}");
        for s in &all {
            assert!(!s.help.is_empty(), "{} says nothing", s.name);
            // the name of a terminal means nothing here
            for word in ["AQ", "TQ", "Input1", "InputTrigger", "Trigger", " Q ", "Q1"] {
                assert!(!s.help.contains(word), "{}: {}", s.name, s.help);
            }
        }
    }
}
