//! Plain words for the settings of blocks and for the kinds of blocks.
//!
//! The tables of loxone-config say which settings there are and what they do.
//! Here are the words for people who never saw Loxone Config, where those of
//! the tables do not do.

use loxone_config::connectors;
use loxone_config::form::{Content, Field, Group, Kind};
use loxone_config::port_names::name_of;

/// Where a setting stands on its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    /// What the block does
    Main,
    /// Its name, room and category
    Place,
    /// How the app shows it
    App,
    /// What is recorded
    Record,
}

/// How a setting is shown.
#[derive(Debug, Clone)]
pub struct Words {
    pub name: String,
    pub help: String,
    pub section: Section,
    /// Shown only on request
    pub advanced: bool,
    /// Its place among the settings
    pub order: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The names of the choices, in order
    choices: &'static [&'static str],
}

/// Words for one setting.
struct Said {
    key: &'static str,
    name: &'static str,
    help: &'static str,
    range: Option<(f64, f64)>,
    choices: &'static [&'static str],
    advanced: bool,
}

const fn say(key: &'static str, name: &'static str, help: &'static str) -> Said {
    Said {
        key,
        name,
        help,
        range: None,
        choices: &[],
        advanced: false,
    }
}

impl Said {
    const fn range(self, min: f64, max: f64) -> Said {
        Said {
            range: Some((min, max)),
            ..self
        }
    }

    const fn choices(self, choices: &'static [&'static str]) -> Said {
        Said { choices, ..self }
    }

    const fn more(self) -> Said {
        Said {
            advanced: true,
            ..self
        }
    }
}

const BLIND: &[Said] = &[
    say(
        "Sun",
        "Only while the sun shines",
        "Uses the sunshine of the weather service",
    ),
    say("AutoShadeEnd", "When the sun is gone", "").choices(&[
        "Stay as it is",
        "Open",
        "Close",
        "Slats level",
    ]),
    say(
        "SunriseOffset",
        "Starts after sunrise",
        "Below 0 is before sunrise",
    )
    .range(-90.0, 90.0),
    say(
        "SunsetOffset",
        "Ends after sunset",
        "Below 0 is before sunset",
    )
    .range(-90.0, 90.0),
    say("AutoShadeTime", "Moves the slats every", "").range(1.0, 180.0),
    say(
        "Dir",
        "The window faces",
        "0 north, 90 east, 180 south, 270 west",
    )
    .range(0.0, 360.0),
    say("OpenTime", "Time to open", "").range(1.0, 600.0),
    say("CloseTime", "Time to close", "").range(1.0, 600.0),
    say("Type", "Kind of shade", "")
        .choices(&[
            "Venetian blind",
            "Roller blind",
            "Curtain (2)",
            "Curtain (3)",
            "Curtain (4)",
            "Curtain (5)",
            "Awning",
        ])
        .more(),
    say(
        "DirToleranceIn",
        "Sun comes in at",
        "How far from straight ahead",
    )
    .range(0.0, 90.0)
    .more(),
    say(
        "DirToleranceOut",
        "Sun goes out at",
        "How far from straight ahead",
    )
    .range(0.0, 90.0)
    .more(),
    say(
        "AutoShadeMode",
        "Mode of the sun automatic",
        "Its number in Loxone Config",
    )
    .range(0.0, 3.0)
    .more(),
    say("LongClick", "Hold a key to move all the way", "")
        .range(0.0, 10.0)
        .more(),
    say("DoubleClick", "Time for a double click", "0 turns it off")
        .range(0.0, 2.0)
        .more(),
    say("SlatWidth", "Width of a slat", "")
        .range(0.0, 300.0)
        .more(),
    say("SlatSpacing", "Distance of the slats", "")
        .range(0.0, 300.0)
        .more(),
    say("ReturnTime", "Time to turn the slats", "")
        .range(0.1, 60.0)
        .more(),
    say(
        "MotorLock",
        "Pause before it turns around",
        "Protects the motor",
    )
    .range(0.5, 10.0)
    .more(),
    say("MinTravel", "Shortest move", "After a short press of a key").more(),
    say(
        "BacklashReverse",
        "Extra time when it turns around",
        "Makes up for the play of the motor",
    )
    .more(),
    say(
        "BacklashSame",
        "Extra time in the same direction",
        "Makes up for the play of the motor",
    )
    .more(),
];

const LIGHT: &[Said] = &[
    say(
        "BrightnessLimit",
        "Motion counts below",
        "When it is brighter, motion does not switch the light on",
    )
    .range(0.0, 10000.0),
    say(
        "MotionExtend",
        "Stays on after motion",
        "Starts again with every motion",
    )
    .range(0.0, 14400.0),
    say("PresenceTimeout", "Ignores motion after switching off", "").range(0.0, 14400.0),
    say(
        "ManualTimeout",
        "Switches off by itself after",
        "The longest it is on, also when somebody switched it on by hand",
    )
    .range(0.0, 86400.0),
    say("FadingTime", "Fades for", "When the mood changes")
        .range(0.0, 1800.0)
        .more(),
    say("DoubleClickTime", "Time for a double click", "")
        .range(0.0, 2.0)
        .more(),
    say("Step", "Dims in steps of", "While a key is held").more(),
    say("StepTime", "Time between the steps", "While a key is held").more(),
    say(
        "Min",
        "Darkest when dimming",
        "For circuits dimmed with a key",
    )
    .more(),
    say(
        "Max",
        "Brightest when dimming",
        "For circuits dimmed with a key",
    )
    .more(),
    say(
        "DimMode",
        "Holding a key dims up and down",
        "Back and forth between the darkest and the brightest",
    )
    .more(),
    say(
        "LastValue",
        "Keys switch on at full brightness",
        "Off: at the last brightness. For circuits 1 to 4",
    )
    .more(),
    say(
        "PresenceMood",
        "Number of the mood for motion",
        "0: the mood that the automatic picks",
    )
    .more(),
    say(
        "RgbAlternative",
        "Keys step through the colors",
        "For circuits 1 to 4",
    )
    .more(),
    say(
        "MoodMixTime",
        "Hold a key to add its mood",
        "How long. 0 turns it off",
    )
    .more(),
    say("BuzzerFade", "The alarm clock's mood fades for", "").more(),
    say("MinColorTemp", "Warmest daylight", "").more(),
    say("MaxColorTemp", "Coolest daylight", "").more(),
    say("AlarmInterval", "Flashes every", "While there is an alarm").more(),
    say(
        "AlarmBrightness",
        "Brightness in an alarm",
        "Also of \"All on\"",
    )
    .more(),
];

/// Words of one kind of block; more than one kind can share them.
fn of_type(typ: &str) -> &'static [Said] {
    match typ {
        "AutoJalousie" => BLIND,
        "LightController2" => LIGHT,
        "PulseAt" => {
            const {
                &[
                    say("Pulse", "Happens", "").choices(&[
                        "At a time of day",
                        "Every year",
                        "Every month",
                        "Every day",
                        "Every hour",
                        "Every minute",
                        "Every second",
                        "When the Miniserver starts",
                        "At dusk",
                        "At dawn",
                        "At sunset",
                        "At sunrise",
                    ]),
                    say("At", "Time of day", ""),
                    say("Time", "The pulse lasts", "").more(),
                ]
            }
        }
        "And" => const { &[say("Q", "Output", "On while every connected input is on")] },
        "NetworkDevice" => {
            const {
                &[
                    say(
                        "MAC",
                        "Serial number",
                        "12 digits and letters. It is on the device",
                    )
                    .more(),
                    say(
                        "Addr",
                        "Network address",
                        "Its IP address or its name in your network",
                    )
                    .more(),
                ]
            }
        }
        "Lox1wireDevice" => {
            const {
                &[say(
                    "ROMID",
                    "1-Wire number",
                    "16 digits and letters. The first two say what kind of device it is",
                )
                .more()]
            }
        }
        "Monoflop" | "PButtonT" => {
            const {
                &[
                    say("Time", "Stays on for", ""),
                    say("Trigger", "Start", "Each pulse starts the time again"),
                ]
            }
        }
        "MultiFuncSW" => const { &[say("Time", "Stays on for", "")] },
        "StairwayLS" => {
            const {
                &[
                    say("Time", "Stays on for", ""),
                    say("WarnBefore", "Warns before it goes off", "How long before"),
                    say("WarnDuration", "The warning lasts", ""),
                ]
            }
        }
        "Switch2Button" => const { &[say("Time", "The pulse lasts", "")] },
        "Equal" | "NotEqual" | "Greater" | "GreaterEqual" | "Less" | "LessEqual" => {
            const { &[say("In2", "Compares with", "")] }
        }
        "Formula" => {
            const {
                &[
                    say("Formula", "Formula", "I1 to I4 stand for its inputs"),
                    say("In1", "I1", "While nothing is connected"),
                    say("In2", "I2", "While nothing is connected"),
                    say("In3", "I3", "While nothing is connected"),
                    say("In4", "I4", "While nothing is connected"),
                ]
            }
        }
        "OnDelay" | "RetOnDelay" => const { &[say("Time", "Switches on after", "")] },
        "OffDelay" => const { &[say("Time", "Stays on after its input goes off", "")] },
        "OnOffDelay" => {
            const {
                &[
                    say("TimeOn", "Switches on after", ""),
                    say("TimeOff", "Stays on after its input goes off", ""),
                ]
            }
        }
        "OnPulseDelay" => {
            const {
                &[
                    say("Delay", "Waits for", ""),
                    say("PulseTime", "The pulse lasts", ""),
                ]
            }
        }
        "PulseGen" => {
            const {
                &[
                    say("OnTime", "On for", ""),
                    say("OffTime", "Then off for", ""),
                ]
            }
        }
        "PresenceDetector" => {
            const {
                &[
                    say("ExtendTime", "Presence lasts after motion", ""),
                    say(
                        "WarnTime",
                        "Warns before it ends",
                        "How long before. 0: no warning",
                    ),
                ]
            }
        }
        "DayTimer" => {
            const {
                &[
                    say("Desc", "Name in the app", ""),
                    say("On", "Word for on", "What the app shows"),
                    say("Off", "Word for off", "What the app shows"),
                    say(
                        "PulseTime",
                        "Longest time on",
                        "For entries that somebody has to switch on. 0: no limit",
                    )
                    .more(),
                    say(
                        "Manual",
                        "Uses one operating mode only",
                        "Off: the entries of today's operating mode",
                    )
                    .more(),
                    say("Mode", "Number of that operating mode", "").more(),
                ]
            }
        }
        "AnalogThresholdTrigger" => {
            const {
                &[
                    say(
                        "On",
                        "Switches on at",
                        "When this is below the other, it switches on when the value falls",
                    ),
                    say("Off", "Switches off at", ""),
                    say("PulseTime", "The pulses at a change last", "").more(),
                ]
            }
        }
        "HourCounter" => const { &[say("Unit", "Counts in", "")] },
        "Alarm" => {
            const {
                &[
                    say(
                        "ArmDelay",
                        "Time to leave the house",
                        "After arming with a delay",
                    ),
                    say(
                        "MaxDuration",
                        "The alarm ends after",
                        "A silent alarm stays. 0: never",
                    ),
                    say("SilentDelay", "Silent alarm after", ""),
                    say("InternalDelay", "Alarm inside after", ""),
                    say("ExternalDelay", "Alarm outside after", ""),
                    say("AudibleDelay", "Siren after", ""),
                    say("VisualDelay", "Flashing light after", ""),
                    say("RemoteDelay", "Alarm to somebody else after", ""),
                    say(
                        "AutoConfirm",
                        "Confirms the silent alarm by itself",
                        "When the alarm ends",
                    )
                    .more(),
                    say(
                        "ArmOpenContact",
                        "Arms with an open window",
                        "An open window raises an alarm only when it is moved",
                    )
                    .more(),
                    say(
                        "TestMode",
                        "Test mode",
                        "Nothing sounds. Only the test output switches",
                    )
                    .more(),
                    say("MinPulse", "A sensor counts for", "The shortest time").more(),
                    say(
                        "SecondSensorWindow",
                        "Time for a second motion",
                        "An alarm needs a second sensor within it",
                    )
                    .more(),
                    say("StartDelay", "Waits after a restart", "Of the Miniserver").more(),
                    say("SuppressOutputs", "Outputs that lead nowhere stay off", "").more(),
                    say("Messages", "Alarms to remember", "").more(),
                ]
            }
        }
        "SmokeAlarm" => {
            const {
                &[
                    say("AlarmDelay", "Alarm after the first warning", ""),
                    say("MaxTemp", "Alarm at this temperature", ""),
                    say("MaxDuration", "The alarm ends after", "0: never"),
                    say(
                        "Autoconfirm",
                        "Confirms the first warning by itself",
                        "When the alarm ends",
                    )
                    .more(),
                    say(
                        "Servicemode",
                        "Service mode",
                        "Nothing sounds for this long. 1 s: until it is set back to 0",
                    )
                    .more(),
                    say("Messages", "Alarms to remember", "").more(),
                ]
            }
        }
        "Irrigation" => {
            const {
                &[
                    say("MaxForecast", "Skips when more rain is coming than", ""),
                    say(
                        "MaxRain",
                        "Skips when it rained for",
                        "In the last 24 hours",
                    ),
                    say("Messages", "Entries to remember", "").more(),
                ]
            }
        }
        "HeatIRoomController2" => {
            const {
                &[
                    say("ComfortHeat", "Comfort when heating", ""),
                    say("ComfortCool", "Comfort when cooling", ""),
                    say(
                        "ComfortHeatCool",
                        "Comfort all year",
                        "With one temperature for heating and cooling",
                    ),
                    say("SingleComfort", "One comfort temperature all year", ""),
                    say("EcoHeat", "Eco when heating", "This much below comfort"),
                    say("EcoCool", "Eco when cooling", "This much above comfort"),
                    say("FrostProtection", "Never colder than", ""),
                    say("HeatProtection", "Never warmer than", ""),
                    say("WindowDelay", "Pauses when a window is open for", ""),
                    say(
                        "ComfortExtend",
                        "Comfort lasts",
                        "After it was asked for with a key",
                    )
                    .more(),
                    say(
                        "EcoExtend",
                        "Eco lasts",
                        "After it was asked for with a key",
                    )
                    .more(),
                    say("PresenceExtend", "Presence lasts after motion", "").more(),
                    say("ShadeHeat", "Shades above, when heating", "").more(),
                    say("ShadeCool", "Shades above, when cooling", "").more(),
                    say("ComfortDeviation", "Allowed difference in comfort", "").more(),
                    say("EcoDeviation", "Allowed difference in eco", "").more(),
                    say(
                        "HeatingSpeed",
                        "Time to warm up by 1°",
                        "0: the block learns it",
                    )
                    .more(),
                    say(
                        "CoolingSpeed",
                        "Time to cool down by 1°",
                        "0: the block learns it",
                    )
                    .more(),
                    say(
                        "ValveMoveDays",
                        "Moves an idle valve after",
                        "So that it does not get stuck",
                    )
                    .more(),
                    say("ExcessOffset", "Extra with spare energy", "").more(),
                    say("Surplus", "Uses spare energy for", "")
                        .choices(&["Nothing", "Heating", "Cooling", "Heating and cooling"])
                        .more(),
                    say("AllSources", "Uses all heating sources at once", "").more(),
                    say(
                        "PwmOutputs",
                        "Switches the valves on and off",
                        "For valves that cannot stand half open",
                    )
                    .more(),
                    say(
                        "PwmInterval",
                        "Switches the valves every",
                        "0: the block picks it",
                    )
                    .more(),
                    say(
                        "NoMonitoring",
                        "Does not watch the temperature sensor",
                        "On: no message when the sensor fails",
                    )
                    .more(),
                    say(
                        "Fan",
                        "Fan speed",
                        "0 off, 1 automatic, 2 silent to 7 very high",
                    )
                    .more(),
                    say("AirDirection", "Air flow", "").more(),
                ]
            }
        }
        "EFM" => {
            const {
                &[
                    say("ImportPrice", "Price of a kWh from the grid", ""),
                    say("ExportPrice", "Price of a kWh to the grid", ""),
                    say("CO2", "CO₂ saved by a kWh", "Of your own power"),
                    say("Un1", "Shows power as", "").more(),
                    say("Un2", "Shows energy as", "").more(),
                    say("UnSt", "Shows storage as", "").more(),
                ]
            }
        }
        "MeterDig" => {
            const {
                &[
                    say("Power", "Power while it is on", ""),
                    say(
                        "ReadingOffset",
                        "Added to the reading",
                        "To match the real meter",
                    ),
                ]
            }
        }
        "NfcCodeTouch" => {
            const {
                &[
                    say("Authentication", "Opens with", "").choices(&[
                        "Code and NFC tag",
                        "Code or NFC tag",
                        "NFC tag",
                        "Code",
                        "OCPP or NFC tag",
                    ]),
                    say("Brightness", "Light of the keys", ""),
                    say("NightLight", "Lit at night", ""),
                    say("PulseTime", "Its outputs stay on for", ""),
                ]
            }
        }
        "Intercom" => {
            const {
                &[
                    say("Timeout", "Rings for", "At most"),
                    say("Brightness", "Light of the bell button", ""),
                    say("ButtonLight", "The bell button is lit", ""),
                    say("PulseTime", "Its outputs stay on for", ""),
                    say("Vol", "Volume", ""),
                ]
            }
        }
        "TpfController" => {
            const {
                &[
                    say("BrightnessLimit", "It is day above", ""),
                    say("BrightPresence", "By day, when somebody is there", ""),
                    say("BrightAbsence", "By day, when nobody is there", ""),
                    say(
                        "LightPresence",
                        "With the lights on, when somebody is there",
                        "",
                    ),
                    say(
                        "LightAbsence",
                        "With the lights on, when nobody is there",
                        "",
                    ),
                    say("DarkPresence", "In the dark, when somebody is there", ""),
                    say("DarkAbsence", "In the dark, when nobody is there", ""),
                    say("DefaultBrightness", "Otherwise", "").more(),
                ]
            }
        }
        "Memory" => {
            const { &[say("Type", "Holds", "").choices(&["On or off", "A number", "A text"])] }
        }
        "Constant" => const { &[say("Value", "Value", "")] },
        "Place" => {
            const {
                &[
                    say("Color", "Color", ""),
                    say("PType", "Kind of room", "").choices(&[
                        "Bedroom",
                        "Common room",
                        "Thoroughfare",
                        "Central",
                        "Other",
                        "Outdoor area",
                    ]),
                    say("Area", "Size", "In m²"),
                ]
            }
        }
        "Category" => {
            const {
                &[
                    say("Color", "Color", ""),
                    say("Group", "Belongs to", "Which kind of things are in it"),
                ]
            }
        }
        "Mailer" => {
            const {
                &[
                    say("Recipient", "Sent to", ""),
                    say("Subject", "Subject", ""),
                    say("SystemMessages", "Also for messages of the Miniserver", ""),
                    say("MonitorService", "Reports when mails do not get out", "").more(),
                ]
            }
        }
        "VirtualHttpIn" => {
            const {
                &[
                    say("Address", "Web address", ""),
                    say("Poll", "Reads it every", ""),
                    say("Timeout", "Waits for an answer", "").more(),
                    say("Allowedtimeouts", "Missing answers before a message", "").more(),
                ]
            }
        }
        "VirtualUdpIn" => {
            const {
                &[
                    say("Address", "Listens to this sender", "Empty: to everybody"),
                    say("Port", "Port", ""),
                ]
            }
        }
        "ModbusServer" => {
            const {
                &[
                    say("Address", "Network address", ""),
                    say("Timeout", "Waits for an answer", "").more(),
                ]
            }
        }
        "ModbusDev" => const { &[say("Channel", "Modbus address", "Of the device")] },
        "VirtualOut" => {
            const {
                &[
                    say("Address", "Address", "Where the commands go"),
                    say("CloseAfterSend", "Hangs up after each command", "").more(),
                    say("CmdSep", "Between two commands", "").more(),
                ]
            }
        }
        "VirtualOutCmd" => {
            const {
                &[
                    say("CmdOn", "Sent when it goes on", ""),
                    say("CmdOff", "Sent when it goes off", ""),
                    say("Analog", "Sends a number", ""),
                    say("CmdOnMethod", "Method when it goes on", "").more(),
                    say("CmdOnHTTP", "Headers when it goes on", "").more(),
                    say("CmdOnPost", "Body when it goes on", "").more(),
                    say("CmdOffMethod", "Method when it goes off", "").more(),
                    say("CmdOffHTTP", "Headers when it goes off", "").more(),
                    say("CmdOffPost", "Body when it goes off", "").more(),
                    say("CmdAnswer", "Expected answer", "").more(),
                    say("Repeat", "First repeat after", "").more(),
                    say("RepeatRate", "Then repeats every", "").more(),
                ]
            }
        }
        "VirtualIn" => {
            const {
                &[
                    say("Analog", "Holds a number", "Off: on and off"),
                    say("DefVal", "Value after a restart", "Of the Miniserver"),
                    say("MinVal", "Lowest value", ""),
                    say("MaxVal", "Highest value", ""),
                ]
            }
        }
        "VirtualTextIn" => const { &[say("Def", "Text after a restart", "Of the Miniserver")] },
        "Ping" => {
            const {
                &[
                    say("Address", "Address", "Name or IP address"),
                    say("Interval", "Asks every", "While it answers"),
                    say("Timeout", "Asks again after", "While it does not answer"),
                    say("Attempts", "Offline after so many tries", ""),
                    say("StartDelay", "Waits after a restart", "Of the Miniserver").more(),
                ]
            }
        }
        _ => &[],
    }
}

/// Words for settings that many kinds of blocks have.
const MANY: &[Said] = &[
    say("Desc", "Name in the app", "Empty: its own name"),
    say(
        "Hint",
        "Hint in the app",
        "The app shows it in the menu of the block",
    ),
    say("Visu", "Show in the app", ""),
    say("Icon", "Icon", ""),
    say("Rating", "Stars", "More stars: further up in the app"),
    say(
        "UseFav",
        "Favorite",
        "For everybody who has not picked favorites",
    ),
    say(
        "VisuPwd",
        "Ask for the visualization password",
        "Before somebody uses it in the app",
    ),
    say("Statistics", "Record it", "For the curves in the app"),
    say(
        "Unit",
        "Shown as",
        "<v.1> is the value with one decimal, such as <v.1> °C",
    ),
    say("PwrN", "Name of the power", "In the app").more(),
    say(
        "Un1",
        "Shows power as",
        "<v.3> is the value with three decimals",
    )
    .more(),
    say(
        "Un2",
        "Shows the reading as",
        "<v.1> is the value with one decimal",
    )
    .more(),
    say("UnSt", "Shows storage as", "").more(),
    say("MaxLvl", "Size of the storage", ""),
    say(
        "ReadingOffset",
        "Added to the reading",
        "To match the real meter",
    ),
    say(
        "ReadingOffsetIn",
        "Added to the reading of what came in",
        "To match the real meter",
    ),
    say(
        "ReadingOffsetOut",
        "Added to the reading of what went out",
        "To match the real meter",
    ),
    say(
        "Remanence",
        "Keep the state after a restart",
        "Of the Miniserver",
    )
    .more(),
    say("Installation", "Where it is mounted", ""),
    say("SwitchBoard", "Distribution board", ""),
    say("SwitchBoardRow", "Row in the board", ""),
    say("SwitchBoardPos", "Place in the row", ""),
    say("SourceValLow", "Correction, low end: it measures", "").more(),
    say("DestValLow", "Correction, low end: this is really", "").more(),
    say("SourceValHigh", "Correction, high end: it measures", "").more(),
    say("DestValHigh", "Correction, high end: this is really", "").more(),
    say(
        "RangeCheck",
        "Drops values out of range",
        "Below the lowest or above the highest value",
    )
    .more(),
    say("MinVal", "Lowest value", "").more(),
    say("MaxVal", "Highest value", "").more(),
    say("OutOfRange", "Instead of a dropped value", "").more(),
    say("DefVal", "Value without data", "").more(),
    say("ValOT", "Value when nothing arrives", "").more(),
    say("MinChange", "Reports changes of at least", "").more(),
    say("MinTime", "Shortest time between two values", "").more(),
    say("MaxTime", "Counts as lost after", "0: never").more(),
    say("ResetTime", "Back to 0 after", "").more(),
    say("AverageTime", "Averages over", "").more(),
    say("Signed", "Can be below 0", "").more(),
    say("Analog", "Reads a number", "Off: on and off").more(),
    say(
        "Check",
        "Finds the value with",
        "The text around it. \\v is the value",
    ),
    say("NoMonitoring", "No message when it fails", "").more(),
    say("ModbusAddress", "Register", "Its address"),
    say("ModbusCmd", "Modbus function", "The number of the command").more(),
    say(
        "ModbusDataType",
        "Kind of number",
        "How the device stores it",
    )
    .more(),
    say("ModbusPollingCycle", "Reads it every", ""),
    say("ModbusCoilQuantity", "Number of coils", "").more(),
    say("Channel", "Channel", "").more(),
    say("DimmType", "Kind of dimming", "Its number in Loxone Config").more(),
];

/// "ExtendTime" is "Extend time".
pub fn split(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(i + 1);
        let lower = |c: Option<&char>| c.is_some_and(|c| c.is_lowercase());
        let starts = c.is_uppercase() && before.is_some_and(|b| !b.is_uppercase() || lower(after))
            || c.is_ascii_digit() && before.is_some_and(|b| b.is_lowercase());
        if starts {
            out.push(' ');
        }
        // "MaxCO2": an abbreviation stays
        let word = c.is_uppercase()
            && !(after.is_some_and(|a| a.is_uppercase()))
            && !before.is_some_and(|b| b.is_uppercase());
        if i > 0 && word {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A documented setting: "Mode of the pump: 0 off, 1 on." has its name in
/// front, "Arming delay." is one.
fn documented(text: &str, key: &str) -> (String, String) {
    const NAME: usize = 32;
    let text = text.trim();
    let bare = text.trim_end_matches('.');
    if let Some((name, rest)) = text.split_once(": ")
        && name.chars().count() <= NAME
        && !name.contains([',', '.'])
        && !name.starts_with(|c: char| c.is_ascii_digit())
    {
        return (capital(name), capital(rest));
    }
    if !bare.is_empty() && bare.chars().count() <= NAME && !bare.contains([',', ':', ';']) {
        return (capital(bare), String::new());
    }
    (split(key), capital(text))
}

/// What nobody documented has the same meaning on every type.
const PORTS: &[(&str, &str, &str)] = &[
    ("Q", "Output", "On or off"),
    ("AQ", "Value", ""),
    ("TQ", "Text", ""),
    ("Qe", "Error", "On while it does not answer"),
    ("Qon", "Switched on", "A pulse when it switches on"),
    ("Qoff", "Switched off", "A pulse when it switches off"),
    ("I", "Input", ""),
    ("AI", "Value", ""),
    ("In", "Input", ""),
    ("Text", "Text", ""),
    ("Trigger", "Trigger", "A pulse starts it"),
    ("Reset", "Off", "A pulse switches it off"),
    ("Toggle", "On and off in turn", "Each pulse switches it"),
    ("On", "On", "A pulse switches it on"),
    ("Off", "Off", "A pulse switches it off"),
];

/// A name that only the source has, such as "MotionExtend".
fn is_key(word: &str) -> bool {
    let mut last = word.chars();
    last.next();
    word.starts_with(|c: char| c.is_ascii_uppercase())
        && (word.chars().any(|c| c.is_ascii_lowercase()) || word.chars().any(|c| c == '_'))
        && last.any(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// The names of the source in a text become those that a person sees.
fn plain(typ: &str, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        let known = is_key(word)
            && connectors::builtin(typ)
                .is_some_and(|all| all.iter().any(|s| s.name == word || s.key == word));
        if known {
            out.push_str(&format!("\"{}\"", raw_port(typ, word).0));
        } else {
            out.push_str(word);
        }
        let next = after.chars().next().map_or(0, char::len_utf8);
        out.push_str(&after[..next]);
        rest = &after[next..];
    }
    out
}

/// The words for an input or an output, and whether they say more than its
/// key does.
pub fn port(typ: &str, key: &str) -> (String, String, bool) {
    let (name, help, known) = raw_port(typ, key);
    let help = plain(typ, &help);
    (name, help, known)
}

fn raw_port(typ: &str, key: &str) -> (String, String, bool) {
    let name = name_of(typ, key);
    let said = |all: &[Said]| {
        (all.iter().find(|s| s.key == name)).map(|s| (s.name.to_string(), s.help.to_string(), true))
    };
    if let Some(words) = said(of_type(typ)) {
        return words;
    }
    if let Some(text) = loxone_config::port_doc::describe(typ, key) {
        let (said, help) = documented(&text, name);
        let known = PORTS.iter().find(|p| p.0 == name && said == split(name));
        return (known.map_or(said, |p| p.1.into()), help, true);
    }
    if let Some((_, name, help)) = PORTS.iter().find(|p| p.0 == name) {
        return (name.to_string(), help.to_string(), true);
    }
    let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit());
    if !digits.is_empty() && matches!(name.strip_suffix(digits), Some("In" | "I")) {
        return (format!("Input {digits}"), String::new(), true);
    }
    said(MANY).unwrap_or_else(|| (split(name), String::new(), false))
}

/// The settings shown at once when nobody picked them.
const AT_ONCE: usize = 8;

/// The words for a setting. `n` is its place among those of the block.
pub fn words(typ: &str, field: &Field, n: usize) -> Words {
    let key = field.name.as_str();
    // the terminal of a table: "Power3"
    let row = field.row.map(|n| n.to_string());
    let base = (row.as_deref())
        .and_then(|r| key.strip_suffix(r))
        .unwrap_or(key);
    let mine = of_type(typ);
    let order = mine.iter().position(|s| s.key == key);
    let own = order.map(|i| &mine[i]);
    let order = order.unwrap_or(usize::MAX);
    let said = own.or_else(|| MANY.iter().find(|s| s.key == key));
    let section = match (field.group, key) {
        (Group::App, _) | (_, "Desc" | "Hint" | "Unit" | "PwrN" | "Un1" | "Un2" | "UnSt")
            if !(typ == "HourCounter" && key == "Unit" || typ == "SpotOpt") =>
        {
            Section::App
        }
        (Group::Statistics, _) => Section::Record,
        _ => Section::Main,
    };
    let mut out = match said {
        Some(s) => Words {
            name: s.name.into(),
            help: s.help.into(),
            section,
            advanced: s.advanced,
            order,
            min: s.range.map(|r| r.0),
            max: s.range.map(|r| r.1),
            choices: s.choices,
        },
        None => {
            let (mut name, mut help) = documented(field.help.as_deref().unwrap_or(""), base);
            // its choices or its switch say the numbers already
            if matches!(field.kind, Kind::Choice(_) | Kind::Switch) {
                help = without_numbers(&help);
            }
            if let Some(r) = &row {
                name = format!("{name} {r}");
            }
            Words {
                name,
                help,
                section,
                // a block with words of its own shows those
                advanced: section == Section::Main
                    && (n >= AT_ONCE || !mine.is_empty() && !matches!(typ, "Irrigation")),
                order,
                min: None,
                max: None,
                choices: &[],
            }
        }
    };
    out.help = plain(typ, &out.help);
    // tidy when the words are missing: "Hint: ."
    if out.help == out.name {
        out.help.clear();
    }
    out
}

/// "0 none, 1 open" is said by the choices.
fn without_numbers(help: &str) -> String {
    let digit = |s: &str| s.trim_start().starts_with(|c: char| c.is_ascii_digit());
    let kept: Vec<&str> = help
        .split_inclusive(['.', ';'])
        .filter(|s| !digit(s))
        .map(|s| s.trim())
        .collect();
    capital(kept.join(" ").trim_end_matches(';'))
}

impl Words {
    /// The name of a choice.
    pub fn choice(&self, n: usize, name: &str) -> String {
        match self.choices.get(n) {
            Some(c) => (*c).to_string(),
            None => capital(name),
        }
    }
}

/// The unit shown, and how many of the field's units it is: nobody thinks in
/// milliseconds.
pub fn unit(field: &Field) -> (&'static str, f64) {
    match field.unit {
        Some("ms") => ("s", 1000.0),
        Some("Kg/kWh") => ("kg", 1.0),
        Some(u) => (u, 1.0),
        None => ("", 1.0),
    }
}

/// A number in the unit shown.
pub fn scaled(c: Option<Content>, by: f64) -> Option<Content> {
    match c {
        Some(Content::Number(n)) if by != 1.0 => Some(Content::Number(n / by)),
        c => c,
    }
}

/// What a kind of block is called.
pub fn kind_name(typ: &str) -> String {
    if let Some((name, _)) = super::kind_words::own(typ).filter(|(n, _)| !n.is_empty()) {
        return name.into();
    }
    let known = match typ {
        "AutoJalousie" => "Blind",
        "LightController2" | "LightController" => "Light",
        "CentralLight" => "All lights",
        "CentralShade" => "All blinds",
        "HeatIRoomController2" => "Room temperature",
        "PushButton" => "Switch",
        "PButtonT" => "Push button",
        "PulseAt" => "Time of day",
        "DayTimer" => "Schedule",
        "Memory" => "Flag",
        "NfcCodeTouch" => "Code Touch",
        "Intercom" => "Intercom",
        "Alarm" => "Burglar alarm",
        "SmokeAlarm" => "Fire and water alarm",
        "EFM" => "Energy monitor",
        "MeterDig" | "MeterAbsUni" | "MeterAbsBi" | "MeterAbsSt" | "MeterPUni" | "MeterPBi"
        | "MeterPSt" => "Meter",
        "TpfController" => "Display brightness",
        "State" | "StateV" => "Status",
        "Place" => "Room",
        "Category" => "Category",
        "Mode" => "Operating mode",
        "Constant" => "Constant",
        "Mailer" => "Mail",
        "Notification" => "Push message",
        "VirtualIn" => "Virtual input",
        "VirtualTextIn" => "Virtual text input",
        "VirtualHttpIn" => "Web request",
        "VirtualHttpInCmd" => "Value of a web request",
        "VirtualUdpIn" => "UDP receiver",
        "VirtualUdpInCmd" => "UDP value",
        "VirtualOut" => "Virtual output",
        "VirtualOutCmd" => "Command",
        "ModbusServer" => "Modbus connection",
        "ModbusDev" => "Modbus device",
        "ModbusASensor" => "Modbus value",
        "ModbusSensor" => "Modbus input",
        "ModbusAActor" | "ModbusActor" => "Modbus output",
        "LoxAIRsensor" => "Air input",
        "LoxAIRAsensor" => "Air measurement",
        "LoxAIRactor" | "LoxAIRAactor" => "Air output",
        "LoxAIRDevice" => "Air device",
        "LoxAIR" => "Air Base",
        "TreeSensor" => "Tree input",
        "TreeAsensor" => "Tree measurement",
        "TreeActor" | "TreeAactor" => "Tree output",
        "TreeDevice" => "Tree device",
        "LoxTree" => "Tree Extension",
        "DigitalIn" => "Input",
        "VoltageIn" => "Analog input",
        "Actor" => "Relay",
        "VoltageOut" => "Analog output",
        "Lox1wireAsensor" | "Lox1wireSensor" => "1-Wire input",
        "Lox1wireDevice" => "1-Wire device",
        "NetworkDevice" => "Network device",
        "Online" => "Is it online",
        "SysVar" => "System value",
        "WeatherData" => "Weather",
        "CalendarEntry" => "Calendar entry",
        "Logger" => "Log",
        "Tracker" => "Event list",
        "HourCounter" => "Hour counter",
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    match loxone_config::blockdoc::summary(typ).and_then(|s| s.split_once(": ")) {
        Some((name, _)) if name.chars().count() <= 32 => name.into(),
        _ => split(typ.trim_end_matches(|c: char| c.is_ascii_digit())),
    }
}

/// What a kind of block does, for somebody who never saw the program.
fn does(typ: &str) -> &'static str {
    match typ {
        "AutoJalousie" => "Moves a blind or an awning by key, by the sun and to safety.",
        "LightController2" => "The lights of a room: moods, keys, motion and brightness.",
        "CentralLight" => "Switches the lights of many rooms at once.",
        "CentralShade" => "Moves many blinds at once.",
        "HeatIRoomController2" => {
            "Heats and cools a room to a temperature, by schedule and presence."
        }
        "PushButton" => "Each press switches it on or off.",
        "PButtonT" => "A press switches it on for a while. With 0, it is on while it is held.",
        "Switch2Button" => "Turns a switch into a button: each change is a short pulse.",
        "Monoflop" => "Switches on for a set time.",
        "OnDelay" => "Switches on once its input has been on long enough.",
        "OffDelay" => "Stays on for a while after its input went off.",
        "PulseAt" => "Starts something at a time of day.",
        "PulseGen" => "Switches on and off again and again while it is allowed to.",
        "DayTimer" => "Switches by the time of day and the day of the week.",
        "AnalogThresholdTrigger" => "Switches on at one value and off at another.",
        "Equal" => "On while two values are the same.",
        "NotEqual" => "On while two values differ.",
        "Greater" => "On while the first value is above the second.",
        "GreaterEqual" => "On while the first value is at or above the second.",
        "Less" => "On while the first value is below the second.",
        "LessEqual" => "On while the first value is at or below the second.",
        "Formula" => "Calculates a value from up to four others.",
        "Memory" => "Holds a value that other blocks read.",
        "AMemory" => "Remembers a value until the next pulse.",
        "Code16" => "A program of its own, for what the other blocks cannot do.",
        "Alarm" => "Watches doors, windows and motion while it is armed.",
        "SmokeAlarm" => "Raises an alarm for smoke, heat and water.",
        "Irrigation" => "Waters up to eight zones, one after the other. Rain stops it.",
        "NfcCodeTouch" => "Opens a door with a code or an NFC tag.",
        "Intercom" => "The bell and the camera at the door.",
        "TpfController" => "How bright the display of a Touch Pure Flex is.",
        "EFM" => "Where the power of the house comes from and where it goes.",
        "MeterDig" => "Counts what something uses while it is on, from its rated power.",
        "MeterAbsUni" => "Counts what something uses.",
        "MeterAbsBi" => "Counts what comes in and what goes out.",
        "MeterAbsSt" => "Counts what a battery takes and gives, and how full it is.",
        "Mode" => "On while this operating mode is active. Schedules can follow it.",
        "CalendarEntry" => "Switches an operating mode on for some days.",
        "VirtualIn" => "A switch, a button or a value in the app. Other programs can set it too.",
        "VirtualTextIn" => "A text that the app or another program sets.",
        "VirtualHttpIn" => {
            "Asks a web address again and again. Its values are blocks of their own."
        }
        "VirtualHttpInCmd" => "One value from the answer of a web request.",
        "VirtualUdpIn" => "Listens on a port. Its values are blocks of their own.",
        "VirtualUdpInCmd" => "One value from what a UDP receiver hears.",
        "VirtualOut" => "Sends commands to a device in the network.",
        "VirtualOutCmd" => "One command to a device in the network.",
        "ModbusServer" => "A Modbus device or gateway in the network.",
        "ModbusDev" => "One device behind a Modbus connection.",
        "ModbusASensor" | "ModbusSensor" => "Reads a value from a Modbus device.",
        "ModbusAActor" | "ModbusActor" => "Writes a value to a Modbus device.",
        "Notification" => "A message to phones.",
        "Mailer" => "Whom a mail goes to, and its subject.",
        "Logger" => "Writes lines to a file on the Miniserver.",
        "CSysM" => "An own message in the list of the Miniserver.",
        _ => "",
    }
}

/// What a block does, in a sentence.
pub fn purpose(typ: &str) -> String {
    if let Some((_, help)) = super::kind_words::own(typ).filter(|(_, h)| !h.is_empty()) {
        return help.into();
    }
    let own = does(typ);
    if !own.is_empty() {
        return own.into();
    }
    let text = loxone_config::blockdoc::summary(typ).unwrap_or("");
    let rest = text.split_once(": ").map_or(text, |(_, r)| r);
    // what is about the source does not help here
    let kept: Vec<&str> = (rest.split_inclusive(['.', ';']))
        .filter(|s| !s.contains('`'))
        .map(str::trim)
        .collect();
    capital(kept.join(" ").trim_end_matches(';'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_becomes_words() {
        for (key, words) in [
            ("ExtendTime", "Extend time"),
            ("MaxCO2", "Max CO2"),
            ("PwmInterval", "Pwm interval"),
            ("In1", "In 1"),
            ("CO2", "CO2"),
            ("Kp", "Kp"),
        ] {
            assert_eq!(split(key), words);
        }
    }

    #[test]
    fn a_meaning_uses_the_names_that_people_see() {
        assert_eq!(
            port("LightController2", "Move").1,
            "Activates the presence mood; switches off \"Stays on after motion\" after it falls."
        );
        for k in loxone_config::kinds::kinds() {
            let typ = k.block_type;
            let all = connectors::builtin(typ).unwrap_or_default();
            for s in all {
                let help = port(typ, s.key).1;
                let key = (help.split(|c: char| !c.is_ascii_alphanumeric()))
                    .find(|w| is_key(w) && all.iter().any(|s| s.name == *w || s.key == *w));
                assert_eq!(key, None, "{typ}: {help}");
            }
        }
    }

    #[test]
    fn the_choices_say_their_numbers() {
        assert_eq!(without_numbers("0 none, 1 open."), "");
        assert_eq!(
            without_numbers("0 unchanged, 1 open. Needs a value."),
            "Needs a value."
        );
        assert_eq!(without_numbers("Keeps the state."), "Keeps the state.");
    }

    #[test]
    fn no_word_is_about_the_source() {
        for typ in loxone_config::blockdoc::search("") {
            let said = purpose(typ);
            assert!(!said.contains('`'), "{typ}: {said}");
        }
    }

    /// Every word in a table is of a setting there is.
    #[test]
    fn the_tables_are_about_known_blocks() {
        for typ in ["AutoJalousie", "LightController2", "HeatIRoomController2"] {
            let known: Vec<&str> = (loxone_config::connectors::builtin(typ).unwrap().iter())
                .map(|s| loxone_config::port_names::name_of(typ, s.key))
                .chain(loxone_config::connectors::attr_params(typ))
                .collect();
            for s in of_type(typ) {
                assert!(known.contains(&s.key), "{typ}: {}", s.key);
            }
        }
    }
}
