//! What each port of a builtin block is for: one line per port, for
//! `loxl types` (and its JSON) and the LSP hover and completion.
//!
//! Source: the type's page in Loxone's knowledge base (reference
//! `kb-block-pages` in docs/references.json, the page `blockdoc::kb_page`
//! names). The page lists every input, output and parameter by its
//! abbreviation (`Tr`, `Lc1-18`) with a summary and a description. Each
//! entry here gives the port's abbreviation on that page and a line written
//! in our words from it. The key maps to the abbreviation by the canvas
//! label (`port_meta`), else by the label in Loxone's TechDoc (reference
//! `lox-cli-block-types`), else where the key spells it (`Lr`, `Mro`, `RtD`,
//! `OPf` for `Pf`, `Remanence` for `Rem`, `OutputAPI` for `API`), else by
//! the mapping the simulator models from the same page (`Reset` for `Off`,
//! docs/simulator.md).
//! `tools/check-port-docs.py` checks every abbreviation against the pages.
//!
//! `StepSel` has no page. Its lines come from *Display connections* on the
//! block in Loxone Config 17.3, which names every connector.
//!
//! A port the page does not document, or whose abbreviation cannot be tied
//! to its key, has no entry and no description.

/// A port key, the abbreviation on the knowledge-base page, the line.
///
/// A numbered family is one entry: `I1-8` with `Lc1-8` covers `I1`…`I8`,
/// and `#` in the line stands for the number.
type Entry = (&'static str, &'static str, &'static str);

const REM: &str = "Remanence: when on, the block keeps its state across a Miniserver reboot.";
const API: &str = "API connector: links the block to devices and other blocks.";
const OFF: &str = "Off: a short pulse switches the output off, a longer one locks the block.";
const RTD: &str = "Reset to default: resets the block's parameters and settings to its preset.";

/// The documented meaning of `port` on a builtin `block_type`, one line.
pub fn describe(block_type: &str, port: &str) -> Option<String> {
    // The source name or the connector key, either way.
    let port = crate::port_names::key_of(block_type, port).unwrap_or(port);
    entries(block_type)?.iter().find_map(|(key, _, text)| {
        let n = matches(key, port)?;
        Some(match n {
            Some(n) => text.replace('#', &n.to_string()),
            None => text.to_string(),
        })
    })
}

/// `Some(None)` for an exact key, `Some(Some(n))` for member `n` of a
/// family, `None` when `key` does not cover `port`.
fn matches(key: &str, port: &str) -> Option<Option<u32>> {
    if key == port {
        return Some(None);
    }
    let (prefix, range) = family(key)?;
    let n: u32 = port.strip_prefix(prefix)?.parse().ok()?;
    range.contains(&n).then_some(Some(n))
}

/// `I1-8` → (`I`, 1..=8).
fn family(key: &str) -> Option<(&str, std::ops::RangeInclusive<u32>)> {
    let (head, hi) = key.split_once('-')?;
    let digits = head.len() - head.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (prefix, lo) = head.split_at(head.len() - digits);
    Some((prefix, lo.parse().ok()?..=hi.parse().ok()?))
}

/// Every entry of a type, for the checks.
pub(crate) fn entries(block_type: &str) -> Option<&'static [Entry]> {
    Some(match block_type {
        "And" => &[
            (
                "I1",
                "I1",
                "Input 1: Q is on while every connected input is on.",
            ),
            (
                "I2",
                "I2",
                "Input 2: Q is on while every connected input is on.",
            ),
            ("Q", "O", "Output: on while all connected inputs are on."),
        ],
        "Or" => &[
            ("I1", "I1", "Input 1: Q is on while any input is on."),
            ("I2", "I2", "Input 2: Q is on while any input is on."),
            ("Q", "O", "Output: on while any input is on."),
        ],
        "Not" => &[
            ("I", "I", "Input."),
            ("Q", "O", "Output: the inverse of the input."),
        ],
        "Equal" => &[
            ("Input1", "V1", "Value 1, compared with value 2."),
            ("Input2", "V2", "Value 2, compared with value 1."),
            ("Q", "E", "On while value 1 equals value 2."),
        ],
        "NotEqual" => &[
            ("Input1", "V1", "Value 1, compared with value 2."),
            ("Input2", "V2", "Value 2, compared with value 1."),
            ("Q", "U", "On while value 1 differs from value 2."),
        ],
        "GreaterEqual" => &[
            ("Input1", "V1", "Value 1, compared with value 2."),
            ("Input2", "V2", "Value 2, compared with value 1."),
            (
                "Q",
                "Ge",
                "On while value 1 is greater than or equal to value 2.",
            ),
        ],
        "LessEqual" => &[
            ("Input1", "V1", "Value 1, compared with value 2."),
            ("Input2", "V2", "Value 2, compared with value 1."),
            (
                "Q",
                "Le",
                "On while value 1 is less than or equal to value 2.",
            ),
        ],
        "Formula" => &[
            (
                "Input1-4",
                "I1-4",
                "Value #, used in the formula as I#; a constant when unwired.",
            ),
            ("AQ", "R", "Result of the formula."),
            (
                "TQ",
                "E",
                "Error, such as an illegal mathematical operation.",
            ),
        ],
        "Monoflop" => &[
            (
                "InputTrigger",
                "Tr",
                "Trigger: a pulse switches Q on for Time.",
            ),
            ("Reset", "Off", OFF),
            ("Remanence", "Rem", REM),
            ("Time", "D", "Duration of the output pulse."),
            ("Q", "O", "Output."),
        ],
        "PulseGen" => &[
            ("InputInvert", "Inv", "Invert: inverts the pulse output."),
            ("Remanence", "Rem", REM),
            ("TimeHigh", "Don", "Duration on of each pulse."),
            ("TimeLow", "Doff", "Duration off between pulses."),
            ("Q", "P", "Pulse output."),
        ],
        "AnalogThresholdTrigger" => &[
            ("Input", "V", "Value compared with the thresholds."),
            ("Remanence", "Rem", REM),
            ("On", "Von", "Value at which the output turns on."),
            ("Off", "Voff", "Value at which the output turns off."),
            ("PulseTime", "Pd", "Pulse duration of the edge outputs."),
            ("Q", "O", "Output."),
            ("RisingEdge", "On", "Pulse when the output turns on."),
            ("FallingEdge", "Off", "Pulse when the output turns off."),
        ],
        "PushButton" => &[
            (
                "InputTrigger",
                "Tg",
                "Toggle: switches the output on or off.",
            ),
            ("On", "On", "Switches the output on."),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disable periphery control: locks every input; the app still works.",
            ),
            ("Remanence", "Rem", REM),
            ("Q", "O", "Output."),
            ("Qon", "On", "Pulse when the output switches on."),
            ("Qoff", "Off", "Pulse when the output switches off."),
            ("OutputAPI", "API", API),
        ],
        "PButtonT" => &[
            (
                "InputTrigger",
                "Tr",
                "Trigger: switches Q on for Time; another pulse extends it.",
            ),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disable periphery control: locks InputTrigger and Reset; the app still works.",
            ),
            ("Remanence", "Rem", REM),
            (
                "Time",
                "Don",
                "On-duration of the output; 0 keeps it on while the button is held.",
            ),
            ("Q", "O", "Output: on for Time."),
            ("OutputAPI", "API", API),
        ],
        "AutoJalousie" => AUTO_JALOUSIE,
        "PulseAt" => &[
            (
                "InputDisable",
                "Off",
                "Off: a pulse resets the output, held on it locks the block.",
            ),
            ("Remanence", "Rem", REM),
            ("Time", "Don", "On-duration of the output."),
            ("Q", "O", "Output: on at the set time, for Time."),
            ("OutputAPI", "API", API),
        ],
        "DayTimer" => &[
            (
                "InputTrigger",
                "Act",
                "Activate: starts an entry that needs activation, while it is active.",
            ),
            ("RtD", "Rtd", RTD),
            (
                "PulseTime",
                "Don",
                "On-duration of the output for entries that need activation; 0 = no limit.",
            ),
            ("Remanence", "Rem", REM),
            (
                "Manual",
                "Am",
                "Automatic mode: 0 = automatic, 1 = manual through Mode.",
            ),
            ("Mode", "Mm", "Manual mode: the operating mode set by hand."),
            (
                "AQ",
                "O",
                "Output: 0 or 1, or the analog value of the active entry.",
            ),
            ("Qon", "On", "Pulse when the output switches on."),
            ("Qoff", "Off", "Pulse when the output switches off."),
            ("AQm", "Om", "Number of the active operating mode."),
            (
                "AQmt",
                "Rt",
                "Remaining time of a timer started in the app.",
            ),
            ("OutputAPI", "API", API),
        ],
        "LightController2" => LIGHT_CONTROLLER2,
        "Switch2Button" => &[
            (
                "InputTrigger",
                "Tr",
                "Trigger: a pulse switches the output on for Time.",
            ),
            ("On", "On", "Switches the output on."),
            (
                "Reset",
                "Off",
                "Off: switches the output off; held on it locks the block.",
            ),
            (
                "InputDisable",
                "DisPc",
                "Disable periphery control: locks InputTrigger, Reset and On.",
            ),
            ("OutputAPI", "API", API),
        ],
        "CentralShade" => CENTRAL_SHADE,
        "CentralLight" => &[
            (
                "On",
                "On",
                "All on: activates mood 99, or every light at full alarm brightness.",
            ),
            ("Alarm", "Alarm", "Alarm: every light flashes while on."),
            ("RtD", "Rtd", RTD),
            ("OutActive", "Na", "Number of active lights."),
            ("OutputAPI", "API", API),
        ],
        "Code16" => &[
            ("TI1-3", "T1-3", "Text input #."),
            ("AI1-13", "I1-13", "Input #."),
            ("Remanence", "Rem", REM),
            ("TQ1-3", "Txt1-3", "Text output #, at most 4096 bytes."),
            ("AQ1-13", "O1-13", "Output #."),
            ("TeQ", "Etxt", "Error text of the program."),
        ],
        "OnPulseDelay" => &[
            ("InputTrigger", "P", "Pulse: starts the delay."),
            ("Remanence", "Rem", REM),
            (
                "Delay",
                "Dd",
                "Duration of the delay before the output pulse.",
            ),
            ("Time", "Dp", "Duration of the output pulse."),
            ("Q", "P", "Pulse output, after the delay."),
        ],
        "OnDelay" => &[
            (
                "InputTrigger",
                "Tr",
                "Trigger: the output follows it, switching on after the delay.",
            ),
            ("Reset", "Off", OFF),
            ("Remanence", "Rem", REM),
            (
                "Time",
                "Don",
                "Delay before the output switches on while the input is on.",
            ),
            ("Q", "O", "Output."),
        ],
        "StairwayLS" => &[
            ("InputTrigger", "Tr", "Trigger: switches Q on for TimeHigh."),
            ("On", "On", "Switches the output on."),
            ("Remanence", "Rem", REM),
            (
                "TimeHigh",
                "Don",
                "On-duration of Q when triggered by InputTrigger.",
            ),
            (
                "TimeWarn",
                "Tw",
                "Switch-off warning: how long before switching off it warns.",
            ),
            ("WarnTime", "Dw", "Switch-off warning duration."),
            ("Q", "O", "Output."),
            ("OutputAPI", "API", API),
        ],
        "EdgeDetection" => &[
            ("Input", "I", "Input whose edges are detected."),
            (
                "PulseTime",
                "Pd",
                "Pulse duration of the outputs when an edge is detected.",
            ),
            ("Edge", "P", "Pulse at every edge."),
            ("RisingEdge", "On", "Pulse at a rising edge."),
            ("FallingEdge", "Off", "Pulse at a falling edge."),
        ],
        "AnalogMultiplexer2" => &[
            ("Select", "Sel", "Select: which value goes to the output."),
            ("Input1", "V1", "Value 1."),
            ("Input2", "V2", "Value 2."),
            ("AQ", "V", "Value: the selected input."),
        ],
        "SRFlipFlop" => &[
            (
                "InputS",
                "S",
                "Set: a pulse switches the output on; it wins over Reset.",
            ),
            ("InputTrigger", "Tg", "Toggle: a pulse toggles the output."),
            ("InputR", "R", "Reset: a pulse switches the output off."),
            ("Remanence", "Rem", REM),
            ("Q", "O", "Output."),
        ],
        "State" => &[
            ("I1-8", "I1-8", "Input #, used by the status conditions."),
            (
                "TQ",
                "Txt",
                "Current status text, from the conditions set in the block.",
            ),
            (
                "AQ",
                "Val",
                "Current status value, from the conditions set in the block.",
            ),
            ("OutputAPI", "API", API),
        ],
        "Xor" => &[
            ("I1", "I1", "First input."),
            ("I2", "I2", "Second input."),
            ("Q", "O", "On when the two inputs differ."),
        ],
        "Add4" => &[
            ("Input1-4", "V1-4", "Value #."),
            ("AQ", "O", "Sum of the four values."),
        ],
        "Average" => &[
            ("Input1-4", "V1-4", "Value #."),
            ("AQ", "Avg", "Average of the values."),
        ],
        "Minmax" => &[
            (
                "Reset",
                "Off",
                "Off: a short pulse resets the block, a longer one locks it.",
            ),
            ("Input1-4", "V1-4", "Value #."),
            ("AQmin", "Min", "Lowest of the values."),
            ("AQmax", "Max", "Highest of the values."),
        ],
        "TimeMinmax" => &[
            ("Input", "V", "Value whose extremes are kept."),
            ("Reset", "R", "Sets both extremes to the current value."),
            ("Remanence", "Rem", REM),
            ("AQmin", "Min", "Lowest value since the last reset."),
            ("AQmax", "Max", "Highest value since the last reset."),
        ],
        "OnOffDelay" => &[
            ("InputTrigger", "Tr", "Trigger: the signal to delay."),
            (
                "Reset",
                "Off",
                "Off: a short pulse resets the block, a longer one locks it.",
            ),
            ("Remanence", "Rem", REM),
            (
                "TimeOn",
                "Don",
                "How long the trigger must be on before the output switches on.",
            ),
            (
                "TimeOff",
                "Doff",
                "How long the output stays on after the trigger went off.",
            ),
            ("Q", "O", "The delayed signal."),
        ],
        "AnalogScaler" => &[
            ("Input", "V", "Value to scale."),
            ("Src1", "V1", "First input value."),
            ("Dst1", "Sv1", "Output at the first input value."),
            ("Src2", "V2", "Second input value."),
            ("Dst2", "Sv2", "Output at the second input value."),
            ("AQ", "Sv", "The scaled value."),
        ],
        "AnalogStepper" => &[
            (
                "Trigger",
                "S",
                "Step: each pulse changes the output by the step size.",
            ),
            (
                "Reset",
                "Off",
                "Off: a short pulse resets the block, a longer one locks it.",
            ),
            ("Dir", "Dir", "Direction: 0 steps up, 1 steps down."),
            ("Step", "Sts", "Step size."),
            ("Max", "M", "Highest value of the output."),
            ("Remanence", "Rem", REM),
            ("AQ", "V", "The value."),
        ],
        "LongClick" => &[
            ("InputTrigger", "Tr", "Trigger: the button."),
            ("Reset", "R", "Reset."),
            (
                "Max",
                "TI",
                "Interval: each further one the button is held selects the next output.",
            ),
            ("Remanence", "Rem", REM),
            ("Time", "D", "Duration of the output pulse."),
            ("V1-4", "V1-4", "Value the output V takes for function #."),
            (
                "Q1",
                "O1",
                "Pulses when the button was held for up to one interval.",
            ),
            (
                "Q2",
                "O2",
                "Pulses when the button was held for one to two intervals.",
            ),
            (
                "Q3",
                "O3",
                "Pulses when the button was held for two to three intervals.",
            ),
            (
                "Q4",
                "O4",
                "Pulses when the button was held for more than three intervals.",
            ),
            ("AQ", "V", "Value of the function that was triggered last."),
        ],
        "MultiClick" => &[
            (
                "InputTrigger",
                "Tr",
                "Trigger: the button whose clicks are counted.",
            ),
            (
                "Reset",
                "Off",
                "Off: a short pulse resets the block, a longer one locks it.",
            ),
            ("Remanence", "Rem", REM),
            (
                "Max",
                "Tmc",
                "Longest time between two clicks that count as one multi-click.",
            ),
            ("Time", "On", "Duration of the output pulse."),
            ("V1", "V1c", "Value for a single click."),
            ("V2", "V2c", "Value for a double click."),
            ("V3", "V3c", "Value for a triple click."),
            ("V4", "V4c", "Value for a quadruple click."),
            ("Q1", "1C", "Pulses on a single click."),
            ("Q2", "2C", "Pulses on a double click."),
            ("Q3", "3C", "Pulses on a triple click."),
            ("Q4", "4C", "Pulses on a quadruple click."),
            ("AQ", "V", "Value of the click that was triggered last."),
        ],
        "Heatcurve" => &[
            ("Input", "Tt", "Target room temperature."),
            ("Outer", "Ct", "Current outdoor temperature."),
            (
                "InputDisable",
                "Dis",
                "Disables the target temperature input while on.",
            ),
            ("Min", "minFt", "Lowest flow temperature."),
            ("Max", "maxFt", "Highest flow temperature."),
            ("Transconductance", "S", "Slope of the curve."),
            (
                "Translate",
                "O",
                "Offset: raises the flow temperature when heating, lowers it when cooling.",
            ),
            ("AQ", "Ft", "Flow temperature."),
            (
                "Qe",
                "Iv",
                "On when the curve asks for more than the limits allow.",
            ),
        ],
        "Radio" => &[
            (
                "InputTrigger 1-8",
                "I1-8",
                "Input #: switches output # on and the others off.",
            ),
            ("InputTriggerP", "+", "Next output."),
            ("InputTriggerM", "-", "Previous output."),
            (
                "InputSel",
                "Sel",
                "Select: switches to the output with this number, 0 for none.",
            ),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disables the inputs while on (child lock, cleaning); the app still works.",
            ),
            ("Remanence", "Rem", REM),
            (
                "Max",
                "Max",
                "Highest output the inputs can select; the app can still select every named one.",
            ),
            (
                "Mode",
                "Sk0",
                "When on, + and - skip the state with no output on.",
            ),
            ("Q1-8", "O1-8", "Output #, on while it is the selected one."),
            ("AQ", "N", "Number of the active output, 0 for none."),
            ("OutputAPI", "API", API),
        ],
        "Radio2" => &[
            (
                "InputTrigger 1-16",
                "I1-16",
                "Input #: switches output # on and the others off.",
            ),
            ("InputTriggerP", "+", "Next output."),
            ("InputTriggerM", "-", "Previous output."),
            (
                "InputSel",
                "Sel",
                "Select: switches to the output with this number, 0 for none.",
            ),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disables the inputs while on (child lock, cleaning); the app still works.",
            ),
            ("Remanence", "Rem", REM),
            (
                "Max",
                "Max",
                "Highest output the inputs can select; the app can still select every named one.",
            ),
            (
                "Mode",
                "Sk0",
                "When on, + and - skip the state with no output on.",
            ),
            (
                "Q1-16",
                "O1-16",
                "Output #, on while it is the selected one.",
            ),
            ("AQ", "N", "Number of the active output, 0 for none."),
            ("OutputAPI", "API", API),
        ],
        "PushDimmer" => &[
            (
                "InputTrigger 1",
                "Tg",
                "Toggle: a click switches the output, a long click dims it up and down.",
            ),
            (
                "InputTriggerP",
                "+",
                "A click switches the output, a long click dims it up.",
            ),
            (
                "InputTriggerM",
                "-",
                "A click switches the output, a long click dims it down.",
            ),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disables the button inputs while on (child lock, cleaning); the app still works.",
            ),
            ("Pos", "Set", "Sets the output to this value."),
            ("Min", "MinD", "Lowest dim value."),
            ("Max", "MaxD", "Highest dim value."),
            ("Remanence", "Rem", REM),
            (
                "Switchtime",
                "Di",
                "How long a press must last to dim instead of switch.",
            ),
            ("Step", "Sts", "Step size of dimming."),
            ("Steptime", "Str", "Time between two dimming steps."),
            (
                "Wrap",
                "Dm",
                "1: a long click dims back and forth between the limits; 0: it stops at a limit.",
            ),
            (
                "NoLast",
                "Lv",
                "1: switching on sets the highest value; 0: the last value.",
            ),
            ("AQ", "D", "Dimmer output."),
            ("Q", "S", "Status: on while the output is above 0."),
            ("OutputAPI", "API", API),
        ],
        "AlarmClock" => &[
            ("Acknowledge", "Ca", "Confirms the alarm."),
            ("Snooze", "S", "Turns the buzzer off for the snooze time."),
            ("Deactivate", "DisA", "Disables all alarm entries while on."),
            (
                "TgMe",
                "Tg",
                "Toggles the entry \"Default alarm\"; ends a running alarm.",
            ),
            (
                "TMe",
                "Set",
                "Alarm time of the entry \"Default alarm\", in minutes since midnight.",
            ),
            ("RtD", "Rtd", RTD),
            ("Reset", "Off", OFF),
            ("Remanence", "Rem", REM),
            ("AlarmTime", "MaxA", "Longest time an alarm runs."),
            (
                "PrepTime",
                "Pat",
                "How long before the alarm the pre-alarm starts.",
            ),
            (
                "SnoozeTime",
                "Sd",
                "How long the buzzer pauses after a snooze.",
            ),
            (
                "BrightInact",
                "Bri",
                "Display brightness of a Touch Nightlight while inactive.",
            ),
            (
                "BrightAct",
                "Bra",
                "Display brightness of a Touch Nightlight while active.",
            ),
            (
                "ParWakeAlarmSound",
                "As",
                "Alarm sound of a Touch Nightlight, 1 to 5.",
            ),
            (
                "ParWakeAlarmVolume",
                "Asv",
                "Volume of the alarm sound of a Touch Nightlight.",
            ),
            (
                "ParWakeAlarmSloping",
                "Asf",
                "1: the alarm sound of a Touch Nightlight fades in.",
            ),
            ("QTa", "Aon", "Pulses when an alarm starts."),
            ("QTe", "Aoff", "Pulses when an alarm ends."),
            (
                "Qa",
                "Buzzer",
                "On while the alarm sounds, off while snoozing.",
            ),
            ("Qat", "A", "On while an alarm is active."),
            ("QTp", "Pa", "Pulses the pre-alarm time before an alarm."),
            (
                "QMe",
                "Da",
                "On while the entry \"Default alarm\" is enabled.",
            ),
            ("AQs", "Rst", "Snooze time left."),
            ("QTna", "Tna", "Date and time of the next alarm."),
            ("OutputAPI", "API", API),
        ],
        "Door" => &[
            (
                "Trigger",
                "Tg",
                "Toggles between open, stop and close, for control by one button.",
            ),
            ("Open", "Co", "Opens completely; stops a moving door."),
            ("Close", "Cc", "Closes completely; stops a moving door."),
            ("T5", "T5", "T5 control: button 1 opens, button 4 closes."),
            (
                "IsOpen",
                "Io",
                "Reports that the door is fully open, from a limit switch.",
            ),
            (
                "IsClosed",
                "Ic",
                "Reports that the door is fully closed, from a limit switch.",
            ),
            (
                "InputStop",
                "Off",
                "Off: a short pulse stops the door, a longer one locks the block.",
            ),
            (
                "InputPo",
                "Po",
                "Moves the door to the partly open position.",
            ),
            (
                "EndOpen",
                "Spo",
                "While on, the door does not open but can still close.",
            ),
            (
                "EndClose",
                "Spc",
                "While on, the door does not close but can still open.",
            ),
            (
                "InputDisable",
                "DisPc",
                "Disables Toggle, Open, Close and T5 while on (child lock, cleaning); the app still works.",
            ),
            (
                "Type",
                "Type",
                "Picture in the app: 0 garage door, 1 to 5 kinds of gate.",
            ),
            ("PulseOpen", "Opd", "How long the door takes to open."),
            ("PulseClose", "Cld", "How long the door takes to close."),
            (
                "PoPos",
                "PoPos",
                "The partly open position: 0.2 is 20 % open.",
            ),
            ("Remanence", "Rem", REM),
            (
                "PulseHigh",
                "Pd",
                "Duration of a pulse at the outputs Pulse, OpenOut and CloseOut.",
            ),
            (
                "PulseLow",
                "Ppd",
                "Pause between two pulses at these outputs.",
            ),
            (
                "TimeBlock",
                "Mld",
                "How long the motor is locked when the direction changes.",
            ),
            (
                "TimeHigh",
                "Wlon",
                "How long the warning light is on when it flashes.",
            ),
            (
                "TimeLow",
                "Wloff",
                "How long the warning light is off when it flashes.",
            ),
            ("OutputTrigger", "Tg", "Pulses to open, stop or close."),
            ("OutputOpen", "Op", "Opens the door."),
            ("OutputClose", "Cl", "Closes the door."),
            ("OutputActive", "Im", "On while the door moves."),
            ("OutputPos", "Pos", "Position: 0 is closed, 1 is open."),
            ("Light", "Wl", "Flashes while the door moves."),
            ("OutputAPI", "API", API),
        ],
        "WindowsMonitor" => &[
            ("Wh", "Hpos", "Handle positions of the doors and windows."),
            ("W", "Dwco", "Contacts that report an open door or window."),
            (
                "Wt",
                "Dwct",
                "Contacts that report a tilted door or window.",
            ),
            (
                "Wl",
                "Dwcs",
                "Contacts that report a secured door or window.",
            ),
            ("Remanence", "Rem", REM),
            ("AQo", "Open", "Number of open doors and windows."),
            ("AQt", "Tilt", "Number of tilted doors and windows."),
            ("AQc", "Closed", "Number of closed doors and windows."),
            ("AQof", "Offline", "Number of sensors that are offline."),
            ("AQl", "Secured", "Number of secured doors and windows."),
            ("AQu", "Unlocked", "Number of unlocked doors and windows."),
            ("TQ", "Txlt", "Name of the sensor that triggered last."),
            (
                "TQo",
                "Txu",
                "Names of the open, tilted and unlocked doors and windows.",
            ),
            ("OutputAPI", "API", API),
        ],
        "JoinWindowSensor" => &[
            ("W", "Open", "Contact that is on while the window is open."),
            (
                "Wt",
                "Tilt",
                "Contact that is on while the window is tilted.",
            ),
            (
                "Wl",
                "Secured",
                "Contact that is on while the window is secured.",
            ),
            (
                "AQ",
                "S",
                "Position: 1 closed, 2 tilted, 3 open, 4 closed and not locked, 5 closed and locked, 0 a sensor is offline.",
            ),
        ],
        "PresenceDetector" => &[
            (
                "InputActivate",
                "Act",
                "Starts presence; when it goes off, the extend time runs.",
            ),
            (
                "InputExtend",
                "Ext",
                "Extends a presence that is already on.",
            ),
            (
                "InputTrigger",
                "AE",
                "Each change starts or extends presence.",
            ),
            ("InputReset", "Off", OFF),
            (
                "ParamTOn",
                "Pet",
                "How long presence stays on after the inputs went off.",
            ),
            (
                "ParamTWarn",
                "Tw",
                "How long before its end the warning comes; 0 for none.",
            ),
            (
                "OutputPresence",
                "Pc",
                "For the presence inputs of other blocks.",
            ),
            ("OutputActive", "P", "On while someone is present."),
            ("OutputOn", "Pon", "Pulses when presence starts."),
            ("OutputOff", "Poff", "Pulses when presence ends."),
            (
                "OutputOnTime",
                "Pd",
                "How long the current presence has lasted.",
            ),
            ("OutputWarn", "Warn", "Pulses before presence ends."),
            ("OutputAPI", "API", API),
        ],
        "AcControl" => &[
            ("toggle", "Tg", "Toggles the unit on and off."),
            ("on", "On", "Switches the unit on."),
            (
                "off",
                "Off",
                "Off: a short pulse switches the unit off, a longer one locks the block.",
            ),
            ("inTempTarget", "ϑt", "Target temperature."),
            (
                "inTempCurr",
                "ϑc",
                "Current room temperature; when connected, the block regulates by it.",
            ),
            (
                "inMode",
                "Mode",
                "Mode: 1 auto, 2 heat, 3 cool, 4 dry, 5 fan.",
            ),
            (
                "inFan",
                "Fan",
                "Fan speed: 0 off, 1 auto, 2 silent, 3 to 7 very low to very high.",
            ),
            (
                "inAirDir",
                "ADir",
                "Air direction: 1 auto, 2 to 6 fixed positions, 7 swing, 8 no swing.",
            ),
            (
                "inWin",
                "Dwc",
                "Pauses the unit while a door or window is open.",
            ),
            ("inPause", "Pt", "Pauses the unit for the pause time."),
            (
                "inLoadS",
                "Ls",
                "Pauses the unit while on, to save grid power.",
            ),
            ("RtD", "Rtd", RTD),
            (
                "SilentMode",
                "Sm",
                "Sets the fan to the silent mode speed while on.",
            ),
            (
                "parHyst",
                "Hys",
                "Hysteresis for switching on and off when the block regulates.",
            ),
            (
                "parOff",
                "O",
                "Offset of the target the unit gets when the block regulates.",
            ),
            ("parPause", "Ptd", "How long a pause lasts."),
            (
                "minTemp",
                "minT",
                "Lowest target temperature the app offers.",
            ),
            (
                "maxTemp",
                "maxT",
                "Highest target temperature the app offers.",
            ),
            ("status", "Status", "On while the unit is on."),
            ("mode", "Mode", "Current mode, 1 to 5."),
            ("fan", "Fan", "Current fan speed, 0 to 7."),
            ("airDir", "Adir", "Current air direction."),
            ("tempTarget", "ϑt", "Target temperature of the unit."),
            ("tempCurr", "ϑc", "Current temperature."),
            ("OutputAPI", "API", API),
        ],
        "Ventilation" => &[
            ("IN_H_I", "Hi", "Indoor humidity."),
            ("IN_A_I", "CO2", "Indoor CO2."),
            (
                "IN_T_O",
                "Sat",
                "Supply air temperature, for temperature support and frost protection.",
            ),
            (
                "IN_W_C",
                "Dwc",
                "Stops the ventilation while a door or window is open.",
            ),
            ("IN_P", "P", "Presence: selects the presence fan speeds."),
            ("IN_S", "Off", "Stops and locks the control while on."),
            (
                "IN_SL",
                "Sm",
                "Switches the ventilation off for the sleep time.",
            ),
            ("IN_T", "B", "Runs all fans at 100 % while on."),
            ("IN_E", "Ex", "Runs the exhaust fan at 100 % while on."),
            ("RtD", "Rtd", RTD),
            (
                "IN_V_P_MAX",
                "Ivp",
                "Fan speed with presence when the humidity is too high.",
            ),
            ("IN_V_P_MIN", "Bvp", "Fan speed with presence."),
            ("IN_H_MAX", "Hmax", "Highest humidity."),
            ("IN_A_MAX", "CO2max", "Highest CO2."),
            (
                "IN_P_H",
                "Pet",
                "How long presence stays on after its input went off.",
            ),
            (
                "IN_S_H",
                "Smt",
                "How long the ventilation stays off in sleep mode.",
            ),
            (
                "IN_V_MAX",
                "Iva",
                "Fan speed in absence when the humidity is too high.",
            ),
            ("IN_V_MIN", "Bva", "Fan speed in absence."),
            (
                "IN_T_F",
                "Fpt",
                "Below this outdoor temperature the ventilation stops, to prevent frost damage.",
            ),
            ("OUT_V", "F", "Fan speed of supply and exhaust air."),
            ("OUT_VE", "Fea", "Speed of the exhaust air fan."),
            ("OUT_VI", "Fsa", "Speed of the supply air fan."),
            (
                "OUT_HE",
                "He",
                "Switches the heat exchanger; it is normally on.",
            ),
            (
                "OUT_R",
                "S",
                "Status: the reason for the current fan speed, as a number.",
            ),
            ("OutputAPI", "API", API),
        ],
        "PVProductionForecast" => &[
            (
                "Off",
                "Off",
                "While on, Ready is off and the forecasts are -1.",
            ),
            (
                "Period",
                "Period",
                "Hours the forecast EnergyPeriod covers, from the next full hour.",
            ),
            ("Ppwr", "Ppwr", "Power the system could produce now."),
            (
                "Pp",
                "Pp",
                "Energy forecast for the period; -1 without a forecast.",
            ),
            (
                "Ptd",
                "Ptd",
                "Energy forecast for today; -1 without a forecast.",
            ),
            (
                "Pnd",
                "Pnd",
                "Energy forecast for tomorrow; -1 without a forecast.",
            ),
            ("Ready", "Ready", "On while there is a forecast."),
            ("OutputAPI", "API", API),
        ],
        "MeterPUni" => &[
            (
                "P",
                "P",
                "Pulses, for a meter with pulse output (S0) on a digital input.",
            ),
            (
                "F",
                "F",
                "Frequency, for a meter with pulse output (S0) on a digital input used as a frequency counter.",
            ),
            (
                "R",
                "R",
                "Reset: a pulse resets the readings; held on it locks the block.",
            ),
            ("Np", "Np", "Pulses per unit."),
            ("Mro", "Mro", "Offset added to the reading."),
            (
                "OPf",
                "Pf",
                "Current power or flow, from the time between two pulses.",
            ),
            ("OMr", "Mr", "Meter reading."),
            ("ORd", "Rd", "Reading today."),
            ("ORld", "Rld", "Reading yesterday."),
            ("ORm", "Rm", "Reading this month."),
            ("ORlm", "Rlm", "Reading last month."),
            ("ORy", "Ry", "Reading this year."),
            ("ORly", "Rly", "Reading last year."),
            ("OutputAPI", "API", API),
        ],
        "MeterPBi" => &[
            (
                "P1",
                "Pc",
                "Pulses of consumption, for a meter with pulse output (S0) on a digital input.",
            ),
            (
                "F1",
                "Fc",
                "Frequency of consumption, for a meter with pulse output (S0) on a digital input used as a frequency counter.",
            ),
            (
                "P2",
                "Pd",
                "Pulses of delivery, for a meter with pulse output (S0) on a digital input.",
            ),
            (
                "F2",
                "Fd",
                "Frequency of delivery, for a meter with pulse output (S0) on a digital input used as a frequency counter.",
            ),
            (
                "R",
                "R",
                "Reset: a pulse resets the readings; held on it locks the block.",
            ),
            ("Np1", "Npc", "Pulses per unit of consumption."),
            ("Np2", "Npd", "Pulses per unit of delivery."),
            (
                "Mro1",
                "Mroc",
                "Offset added to the reading of consumption.",
            ),
            ("Mro2", "Mrod", "Offset added to the reading of delivery."),
            (
                "OPf",
                "Pf",
                "Current power or flow: consumption is positive, delivery negative.",
            ),
            ("OMr1", "Mrc", "Meter reading of consumption."),
            ("ORd1", "Rdc", "Reading of consumption today."),
            ("ORld1", "Rldc", "Reading of consumption yesterday."),
            ("ORm1", "Rmc", "Reading of consumption this month."),
            ("ORlm1", "Rlmc", "Reading of consumption last month."),
            ("ORy1", "Ryc", "Reading of consumption this year."),
            ("ORly1", "Rlyc", "Reading of consumption last year."),
            ("OMr2", "Mrd", "Meter reading of delivery."),
            ("ORd2", "Rdd", "Reading of delivery today."),
            ("ORld2", "Rldd", "Reading of delivery yesterday."),
            ("ORm2", "Rmd", "Reading of delivery this month."),
            ("ORlm2", "Rlmd", "Reading of delivery last month."),
            ("ORy2", "Ryd", "Reading of delivery this year."),
            ("ORly2", "Rlyd", "Reading of delivery last year."),
            ("OutputAPI", "API", API),
        ],
        "MeterPSt" => &[
            (
                "P1",
                "Pd",
                "Pulses of discharge, for a meter with pulse output (S0) on a digital input.",
            ),
            (
                "F1",
                "Fd",
                "Frequency of discharge, for a meter with pulse output (S0) on a digital input used as a frequency counter.",
            ),
            (
                "P2",
                "Pc",
                "Pulses of charge, for a meter with pulse output (S0) on a digital input.",
            ),
            (
                "F2",
                "Fc",
                "Frequency of charge, for a meter with pulse output (S0) on a digital input used as a frequency counter.",
            ),
            ("Slvl", "Slvl", "Storage level or state of charge."),
            (
                "R",
                "R",
                "Reset: a pulse resets the readings; held on it locks the block.",
            ),
            ("Np1", "Npd", "Pulses per unit of discharge."),
            ("Np2", "Npc", "Pulses per unit of charge."),
            ("Mro1", "Mrod", "Offset added to the reading of discharge."),
            ("Mro2", "Mroc", "Offset added to the reading of charge."),
            (
                "OPf",
                "Pf",
                "Current power or flow: discharge is positive, charge negative.",
            ),
            ("OMr1", "Mrd", "Meter reading of discharge."),
            ("ORd1", "Rdd", "Reading of discharge today."),
            ("ORld1", "Rldd", "Reading of discharge yesterday."),
            ("ORm1", "Rmd", "Reading of discharge this month."),
            ("ORlm1", "Rlmd", "Reading of discharge last month."),
            ("ORy1", "Ryd", "Reading of discharge this year."),
            ("ORly1", "Rlyd", "Reading of discharge last year."),
            ("OMr2", "Mrc", "Meter reading of charge."),
            ("ORd2", "Rdc", "Reading of charge today."),
            ("ORld2", "Rldc", "Reading of charge yesterday."),
            ("ORm2", "Rmc", "Reading of charge this month."),
            ("ORlm2", "Rlmc", "Reading of charge last month."),
            ("ORy2", "Ryc", "Reading of charge this year."),
            ("ORly2", "Rlyc", "Reading of charge last year."),
            ("OSlvl", "Slvl", "Storage level or state of charge."),
            ("OutputAPI", "API", API),
        ],
        "StatusMonitor" => &[
            (
                "Stat",
                "Stat",
                "Status inputs: one or more objects whose values are compared with Value1 to Value11.",
            ),
            ("Cs1", "Cs1", "How many objects have the value of state 1."),
            ("Cs2", "Cs2", "How many objects have the value of state 2."),
            ("Cs3", "Cs3", "How many objects have the value of state 3."),
            ("Cs4", "Cs4", "How many objects have the value of state 4."),
            ("Cs5", "Cs5", "How many objects have the value of state 5."),
            ("Cs6", "Cs6", "How many objects have the value of state 6."),
            ("Cs7", "Cs7", "How many objects have the value of state 7."),
            ("Cs8", "Cs8", "How many objects have the value of state 8."),
            ("Cs9", "Cs9", "How many objects have the value of state 9."),
            (
                "Cs10",
                "Cs10",
                "How many objects have the value of state 10.",
            ),
            ("Csr", "Csr", "How many objects match none of the states."),
            (
                "Txlc",
                "Txlc",
                "Room, name and state of the object that changed last.",
            ),
            ("API", "API", API),
        ],
        "LoadShed" => &[
            (
                "cP",
                "Gpwr",
                "Current power from the grid. Not in the mode \"peak\".",
            ),
            (
                "EV",
                "Gi",
                "Meter reading of the energy from the grid, for the peak modes.",
            ),
            (
                "Tr",
                "Tr",
                "A pulse starts a new averaging interval, for the peak modes; else every quarter of an hour.",
            ),
            (
                "Sl1",
                "S1",
                "Load 1 is on; for an analog load the power it uses.",
            ),
            (
                "Sl2",
                "S2",
                "Load 2 is on; for an analog load the power it uses.",
            ),
            (
                "Sl3",
                "S3",
                "Load 3 is on; for an analog load the power it uses.",
            ),
            (
                "Sl4",
                "S4",
                "Load 4 is on; for an analog load the power it uses.",
            ),
            (
                "Sl5",
                "S5",
                "Load 5 is on; for an analog load the power it uses.",
            ),
            (
                "Sl6",
                "S6",
                "Load 6 is on; for an analog load the power it uses.",
            ),
            (
                "Sl7",
                "S7",
                "Load 7 is on; for an analog load the power it uses.",
            ),
            (
                "Sl8",
                "S8",
                "Load 8 is on; for an analog load the power it uses.",
            ),
            (
                "Sl9",
                "S9",
                "Load 9 is on; for an analog load the power it uses.",
            ),
            (
                "Sl10",
                "S10",
                "Load 10 is on; for an analog load the power it uses.",
            ),
            (
                "Sl11",
                "S11",
                "Load 11 is on; for an analog load the power it uses.",
            ),
            (
                "Sl12",
                "S12",
                "Load 12 is on; for an analog load the power it uses.",
            ),
            ("Reset", "Off", OFF),
            (
                "maxP",
                "MaxP",
                "Most power allowed; in the peak modes the most on average per interval.",
            ),
            (
                "maxTp",
                "MaxTp",
                "Most power allowed at any time in the peak modes; 0: MaxPower.",
            ),
            (
                "Hysteresis",
                "Hys",
                "Loads come back when the average is this far below MaxPower, in the peak modes.",
            ),
            (
                "AQl1",
                "L1",
                "On locks load 1; for an analog load the power it may use.",
            ),
            (
                "AQl2",
                "L2",
                "On locks load 2; for an analog load the power it may use.",
            ),
            (
                "AQl3",
                "L3",
                "On locks load 3; for an analog load the power it may use.",
            ),
            (
                "AQl4",
                "L4",
                "On locks load 4; for an analog load the power it may use.",
            ),
            (
                "AQl5",
                "L5",
                "On locks load 5; for an analog load the power it may use.",
            ),
            (
                "AQl6",
                "L6",
                "On locks load 6; for an analog load the power it may use.",
            ),
            (
                "AQl7",
                "L7",
                "On locks load 7; for an analog load the power it may use.",
            ),
            (
                "AQl8",
                "L8",
                "On locks load 8; for an analog load the power it may use.",
            ),
            (
                "AQl9",
                "L9",
                "On locks load 9; for an analog load the power it may use.",
            ),
            (
                "AQl10",
                "L10",
                "On locks load 10; for an analog load the power it may use.",
            ),
            (
                "AQl11",
                "L11",
                "On locks load 11; for an analog load the power it may use.",
            ),
            (
                "AQl12",
                "L12",
                "On locks load 12; for an analog load the power it may use.",
            ),
            ("aP", "Ap", "Power still available."),
            (
                "aPPeak",
                "ApPeak",
                "Power available now in the peak modes, from MaxTechnicalPower down to MaxPower over the interval.",
            ),
            (
                "AvgP",
                "AvgP",
                "Average power in this interval, in the peak modes.",
            ),
            (
                "TsU",
                "TsU",
                "Time since this interval began, in the peak modes.",
            ),
            ("maxPe", "MaxPe", "The limit was exceeded for 30 seconds."),
            ("OutputAPI", "API", API),
        ],
        "EnergyManager2" => &[
            (
                "Gpwr",
                "Gpwr",
                "Power from the grid; negative while feeding in.",
            ),
            ("Ppwr", "Ppwr", "Production power, for the app only."),
            (
                "Spwr",
                "Spwr",
                "Power of the storage; negative while charging.",
            ),
            ("Soc", "Soc", "State of charge of the storage."),
            ("Prio", "Prio", "Starts the load with this number at once."),
            ("Recalc", "Recalc", "Recalculates at once."),
            (
                "IL1",
                "L1",
                "State of load 1; for an analog load the power it uses.",
            ),
            (
                "IL2",
                "L2",
                "State of load 2; for an analog load the power it uses.",
            ),
            (
                "IL3",
                "L3",
                "State of load 3; for an analog load the power it uses.",
            ),
            (
                "IL4",
                "L4",
                "State of load 4; for an analog load the power it uses.",
            ),
            (
                "IL5",
                "L5",
                "State of load 5; for an analog load the power it uses.",
            ),
            (
                "IL6",
                "L6",
                "State of load 6; for an analog load the power it uses.",
            ),
            (
                "IL7",
                "L7",
                "State of load 7; for an analog load the power it uses.",
            ),
            (
                "IL8",
                "L8",
                "State of load 8; for an analog load the power it uses.",
            ),
            (
                "IL9",
                "L9",
                "State of load 9; for an analog load the power it uses.",
            ),
            (
                "IL10",
                "L10",
                "State of load 10; for an analog load the power it uses.",
            ),
            (
                "IL11",
                "L11",
                "State of load 11; for an analog load the power it uses.",
            ),
            (
                "IL12",
                "L12",
                "State of load 12; for an analog load the power it uses.",
            ),
            ("Reset", "Off", OFF),
            (
                "O",
                "O",
                "Grid power to aim for; 0: neither import nor export.",
            ),
            (
                "MinSoc",
                "MinSoc",
                "Below this state of charge the storage charges first.",
            ),
            (
                "MaxSpwr",
                "MaxSpwr",
                "Power the storage charges with at most.",
            ),
            (
                "OL1",
                "L1",
                "Load 1 may run; for an analog load the power it may use.",
            ),
            (
                "OL2",
                "L2",
                "Load 2 may run; for an analog load the power it may use.",
            ),
            (
                "OL3",
                "L3",
                "Load 3 may run; for an analog load the power it may use.",
            ),
            (
                "OL4",
                "L4",
                "Load 4 may run; for an analog load the power it may use.",
            ),
            (
                "OL5",
                "L5",
                "Load 5 may run; for an analog load the power it may use.",
            ),
            (
                "OL6",
                "L6",
                "Load 6 may run; for an analog load the power it may use.",
            ),
            (
                "OL7",
                "L7",
                "Load 7 may run; for an analog load the power it may use.",
            ),
            (
                "OL8",
                "L8",
                "Load 8 may run; for an analog load the power it may use.",
            ),
            (
                "OL9",
                "L9",
                "Load 9 may run; for an analog load the power it may use.",
            ),
            (
                "OL10",
                "L10",
                "Load 10 may run; for an analog load the power it may use.",
            ),
            (
                "OL11",
                "L11",
                "Load 11 may run; for an analog load the power it may use.",
            ),
            (
                "OL12",
                "L12",
                "Load 12 may run; for an analog load the power it may use.",
            ),
            ("ONext", "Next", "Time until the next calculation."),
            ("OMinSoc", "MinSoc", "The minimum state of charge in use."),
            ("API", "API", API),
        ],
        "SpotOpt" => &[
            ("R", "Off", OFF),
            (
                "Tr",
                "Tr",
                "Starts the block: Active is on for Demand hours within Period.",
            ),
            (
                "U0",
                "+0",
                "Price in 0 hours, or from 0:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U1",
                "+1",
                "Price in 1 hours, or from 1:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U2",
                "+2",
                "Price in 2 hours, or from 2:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U3",
                "+3",
                "Price in 3 hours, or from 3:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U4",
                "+4",
                "Price in 4 hours, or from 4:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U5",
                "+5",
                "Price in 5 hours, or from 5:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U6",
                "+6",
                "Price in 6 hours, or from 6:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U7",
                "+7",
                "Price in 7 hours, or from 7:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U8",
                "+8",
                "Price in 8 hours, or from 8:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U9",
                "+9",
                "Price in 9 hours, or from 9:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U10",
                "+10",
                "Price in 10 hours, or from 10:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U11",
                "+11",
                "Price in 11 hours, or from 11:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U12",
                "+12",
                "Price in 12 hours, or from 12:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U13",
                "+13",
                "Price in 13 hours, or from 13:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U14",
                "+14",
                "Price in 14 hours, or from 14:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U15",
                "+15",
                "Price in 15 hours, or from 15:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U16",
                "+16",
                "Price in 16 hours, or from 16:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U17",
                "+17",
                "Price in 17 hours, or from 17:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U18",
                "+18",
                "Price in 18 hours, or from 18:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U19",
                "+19",
                "Price in 19 hours, or from 19:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U20",
                "+20",
                "Price in 20 hours, or from 20:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U21",
                "+21",
                "Price in 21 hours, or from 21:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U22",
                "+22",
                "Price in 22 hours, or from 22:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            (
                "U23",
                "+23",
                "Price in 23 hours, or from 23:00 on in the mode \"absolute\". Not in the mode \"spot market\".",
            ),
            ("Tn", "Demand", "How long Active is on within the period."),
            (
                "Ta",
                "Period",
                "Time after a trigger from which the cheapest hours are taken.",
            ),
            (
                "Mrt",
                "Minimum Runtime",
                "Active stays on at least this long.",
            ),
            ("Mvh", "Max", "Above this price VeryHigh is always on."),
            ("Var1", "I2", "The value of I2 in the price formula."),
            ("Var2", "I3", "The value of I3 in the price formula."),
            ("Act", "O", "On in the cheapest hours."),
            ("Uc", "Cv", "The price now."),
            (
                "vHigh",
                "vHigh",
                "The price now is in the highest quarter, or above VeryHighPrice.",
            ),
            (
                "High",
                "High",
                "The price now is in the second highest quarter.",
            ),
            (
                "Low",
                "Low",
                "The price now is in the second lowest quarter.",
            ),
            ("vLow", "vLow", "The price now is in the lowest quarter."),
            ("Max", "Max", "Highest price of the forecast."),
            ("Min", "Min", "Lowest price of the forecast."),
            ("Avg", "Avg", "Average price of the forecast."),
            ("Nv", "Nv", "Price of the next period."),
            ("OutputAPI", "API", API),
        ],
        "MailGen" => &[
            ("Trigger", "Tr", "Sends the email on a rising edge."),
            ("I1", "V1", "Value 1, for the placeholder <v1>."),
            ("I2", "V2", "Value 2, for the placeholder <v2>."),
            ("I3", "V3", "Value 3, for the placeholder <v3>."),
            ("I4", "V4", "Value 4, for the placeholder <v4>."),
            ("I5", "V5", "Value 5, for the placeholder <v5>."),
            ("I6", "V6", "Value 6, for the placeholder <v6>."),
            ("I7", "V7", "Value 7, for the placeholder <v7>."),
            ("I8", "V8", "Value 8, for the placeholder <v8>."),
            (
                "UserID",
                "Uid",
                "User ID: set before the trigger, the placeholders of this user can be used (<user.email>).",
            ),
            (
                "Td",
                "Td",
                "Waits this long after the trigger so that all inputs are set.",
            ),
            (
                "Tu",
                "Tu",
                "Repeats at this interval while the trigger is on; 0: once.",
            ),
            ("OutputAPI", "API", API),
        ],
        "CallGen" => &[
            ("Trigger", "Tr", "Calls the number on a rising edge."),
            ("I1", "V1", "Value 1, for the placeholder <v1>."),
            ("I2", "V2", "Value 2, for the placeholder <v2>."),
            ("I3", "V3", "Value 3, for the placeholder <v3>."),
            ("I4", "V4", "Value 4, for the placeholder <v4>."),
            ("I5", "V5", "Value 5, for the placeholder <v5>."),
            ("I6", "V6", "Value 6, for the placeholder <v6>."),
            ("I7", "V7", "Value 7, for the placeholder <v7>."),
            ("I8", "V8", "Value 8, for the placeholder <v8>."),
            (
                "UserID",
                "Uid",
                "User ID: set before the trigger, the placeholders of this user can be used (<user.email>).",
            ),
            (
                "Td",
                "Td",
                "Waits this long after the trigger so that all inputs are set.",
            ),
            (
                "Tu",
                "Tu",
                "Repeats at this interval while the trigger is on; 0: once.",
            ),
            ("Q0", "Dk0", "Pulse when key 0 is pressed during the call."),
            ("Q1", "Dk1", "Pulse when key 1 is pressed during the call."),
            ("Q2", "Dk2", "Pulse when key 2 is pressed during the call."),
            ("Q3", "Dk3", "Pulse when key 3 is pressed during the call."),
            ("Q4", "Dk4", "Pulse when key 4 is pressed during the call."),
            ("Q5", "Dk5", "Pulse when key 5 is pressed during the call."),
            ("Q6", "Dk6", "Pulse when key 6 is pressed during the call."),
            ("Q7", "Dk7", "Pulse when key 7 is pressed during the call."),
            ("Q8", "Dk8", "Pulse when key 8 is pressed during the call."),
            ("Q9", "Dk9", "Pulse when key 9 is pressed during the call."),
            ("OutputAPI", "API", API),
        ],
        "AMinmax" => &[
            ("Input", "V", "Value to limit."),
            ("Min", "Min", "Lowest output value."),
            ("Max", "Max", "Highest output value."),
            ("AQ", "V", "The limited value."),
        ],
        "AnalogMultiplexer" => &[
            ("Select", "Sel", "Which value to pass on: 1 to 4, 0 for 0."),
            ("Input1", "V1", "Value 1."),
            ("Input2", "V2", "Value 2."),
            ("Input3", "V3", "Value 3."),
            ("Input4", "V4", "Value 4."),
            (
                "InputDisable",
                "Off",
                "Off: a short pulse resets the output, a longer one locks the block.",
            ),
            ("AQ", "V", "The selected value."),
        ],
        "AnalogComparator" => &[
            ("Input1", "V1", "First value."),
            ("Input2", "V2", "Second value."),
            (
                "On",
                "Von",
                "The output switches on when the difference exceeds this.",
            ),
            (
                "Off",
                "Voff",
                "The output switches off when the difference falls below this.",
            ),
            ("Q", "De", "On while the two values differ enough."),
        ],
        "AnalogDiffTrigger" => &[
            ("Input", "V", "Value compared with the threshold."),
            ("Remanence", "Rem", REM),
            ("On", "T", "Threshold."),
            (
                "Delta",
                "D",
                "Second threshold relative to the first: positive, on between the two; negative, off again that far below.",
            ),
            ("Q", "T", "On or off by the two thresholds."),
            ("Qon", "Teon", "Pulse when the output switches on."),
            ("Qoff", "Teoff", "Pulse when the output switches off."),
        ],
        "AnalogWatchdog" => &[
            ("Input", "V", "Value to watch."),
            (
                "InputDisable",
                "Off",
                "Off: a short pulse resets the output, a longer one locks the block.",
            ),
            ("Remanence", "Rem", REM),
            ("Threshold", "TU", "Upper threshold."),
            ("Threshold2", "TL", "Lower threshold."),
            ("Q", "Te", "On when a threshold is exceeded."),
        ],
        "PWM" => &[
            (
                "Input",
                "V",
                "Value from 0 to 10: the share of the period the output is on.",
            ),
            (
                "InputEnable",
                "Off",
                "Off: a short pulse resets the output, a longer one locks the block.",
            ),
            ("PT", "P", "Length of one period."),
            ("Q", "PWM", "The pulsed output."),
        ],
        "Validator" => &[
            ("inval", "V", "Value to check."),
            (
                "enable",
                "En",
                "When used, the value is passed on only after the delay since this input switched on.",
            ),
            (
                "mintime",
                "Tmc",
                "The value must change within this interval; 0 turns the check off.",
            ),
            ("minval", "Min", "Smallest valid value."),
            ("maxval", "Max", "Largest valid value."),
            ("delay", "D", "Delay after Enable switches on."),
            ("outval", "V", "The last valid value."),
            (
                "error",
                "E",
                "On while the value is not valid or has not changed in time.",
            ),
        ],
        "PushButton2" => &[
            ("InputTriggerOn", "Son", "Switches the output on."),
            ("InputTriggerOff", "Soff", "Switches the output off."),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disables the inputs while on (child lock, cleaning); the app still works.",
            ),
            ("Remanence", "Rem", REM),
            ("Q", "O", "The switched output."),
            ("OutputAPI", "API", API),
        ],
        "PushButtonSel" => &[
            (
                "InputTrigger",
                "+",
                "Raises the value by a step; after Max it starts again at Min.",
            ),
            ("InputPos", "Val", "Sets the value directly."),
            (
                "Reset",
                "Off",
                "Off: a short pulse sets the default value, a longer one locks the block.",
            ),
            (
                "InputDisable",
                "DisPc",
                "Disables the inputs while on (child lock, cleaning); the app still works.",
            ),
            ("Min", "Vmin", "Lowest value."),
            ("Max", "Vmax", "Highest value."),
            ("Step", "Sts", "Step size."),
            ("Remanence", "Rem", REM),
            (
                "Repeat",
                "Rr",
                "Interval of the steps while the button is held.",
            ),
            ("Def", "Vdef", "Value after a reset."),
            ("AQ", "O", "The selected value."),
            ("OutputAPI", "API", API),
        ],
        "PushButton2Sel" => &[
            ("InputTrigger 1", "+", "Raises the value by a step."),
            ("InputTrigger 2", "-", "Lowers the value by a step."),
            ("InputPos", "V", "Sets the value directly."),
            (
                "Reset",
                "Off",
                "Off: a short pulse sets the default value, a longer one locks the block.",
            ),
            (
                "InputDisable",
                "DisPc",
                "Disables the inputs while on (child lock, cleaning); the app still works.",
            ),
            ("Min", "Vmin", "Lowest value."),
            ("Max", "Vmax", "Highest value."),
            ("Step", "Sts", "Step size."),
            ("Remanence", "Rem", REM),
            (
                "Repeat",
                "Rr",
                "Interval of the steps while the button is held.",
            ),
            ("Def", "Vdef", "Value after a reset."),
            ("AQ", "O", "The selected value."),
            ("OutputAPI", "API", API),
        ],
        "StepSel" => &[
            ("InputTrigger 1", "I1", "Selects output 1."),
            ("InputTrigger 2", "I2", "Selects output 2."),
            ("InputTrigger 3", "I3", "Selects output 3."),
            ("InputTrigger 4", "I4", "Selects output 4."),
            ("InputTrigger 5", "I5", "Selects output 5."),
            ("InputTrigger 6", "I6", "Selects output 6."),
            ("InputTrigger 7", "I7", "Selects output 7."),
            ("InputTrigger 8", "I8", "Selects output 8."),
            ("InputTrigger 9", "I9", "Selects output 9."),
            ("InputTrigger 10", "I10", "Selects output 10."),
            ("InputTrigger 11", "I11", "Selects output 11."),
            ("InputTrigger 12", "I12", "Selects output 12."),
            ("InputTrigger 13", "I13", "Selects output 13."),
            ("InputTrigger 14", "I14", "Selects output 14."),
            ("InputTrigger 15", "I15", "Selects output 15."),
            ("InputTrigger 16", "I16", "Selects output 16."),
            ("InputTriggerP", "+", "Selects the next output."),
            ("InputTriggerM", "-", "Selects the previous output."),
            ("InputSel", "Sel", "Selects the output with this number."),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disables the inputs while on (child lock, cleaning); the app still works.",
            ),
            ("Remanence", "Rem", REM),
            ("Max", "Max", "Number of outputs used."),
            (
                "Mode",
                "Sk0",
                "1: Next and Previous skip the state \"all off\".",
            ),
            ("Q1", "O1", "Output 1."),
            ("Q2", "O2", "Output 2."),
            ("Q3", "O3", "Output 3."),
            ("Q4", "O4", "Output 4."),
            ("Q5", "O5", "Output 5."),
            ("Q6", "O6", "Output 6."),
            ("Q7", "O7", "Output 7."),
            ("Q8", "O8", "Output 8."),
            ("Q9", "O9", "Output 9."),
            ("Q10", "O10", "Output 10."),
            ("Q11", "O11", "Output 11."),
            ("Q12", "O12", "Output 12."),
            ("Q13", "O13", "Output 13."),
            ("Q14", "O14", "Output 14."),
            ("Q15", "O15", "Output 15."),
            ("Q16", "O16", "Output 16."),
            ("AQ", "N", "Number of the selected output, 0 for none."),
            ("OutputAPI", "API", API),
        ],
        "MultiFuncSW" => &[
            (
                "InputTrigger",
                "Tg",
                "A pulse switches on for the set time, another one off; a long click switches on permanently.",
            ),
            ("On", "On", "Switches the output on."),
            ("Reset", "Off", OFF),
            (
                "InputDisable",
                "DisPc",
                "Disables the inputs while on (child lock, cleaning); the app still works.",
            ),
            (
                "TimeHigh",
                "Don",
                "How long the output stays on after a pulse.",
            ),
            (
                "TimeWarn",
                "Tw",
                "How long before switching off the warning comes.",
            ),
            ("Remanence", "Rem", REM),
            ("TimeTrigger", "Tlc", "Duration of a long click."),
            ("WarnTime", "Dw", "Duration of the warning."),
            ("Q", "O", "The switched output."),
            ("OutputAPI", "API", API),
        ],
        "PI" => &[
            (
                "Input",
                "PV",
                "Process value: the measured value to control.",
            ),
            (
                "InputAuto",
                "Auto",
                "1: automatic; 0: manual, the output is the manual value.",
            ),
            (
                "InputReset",
                "Off",
                "Off: a short pulse resets the output, a longer one locks the block.",
            ),
            ("Target", "SP", "Setpoint the process value should reach."),
            ("P", "Kp", "Proportional gain."),
            ("I", "Ki", "Integral gain."),
            ("Remanence", "Rem", REM),
            (
                "SampleTime",
                "St",
                "Interval at which the output is calculated.",
            ),
            (
                "Trigger",
                "Th",
                "A smaller difference between process value and setpoint is ignored.",
            ),
            ("MV", "Mv", "Manual value: the output while Auto is 0."),
            ("Min", "Min", "Lowest output value."),
            ("Max", "Max", "Highest output value."),
            ("AQ", "CO", "Controller output."),
        ],
        "PID" => &[
            (
                "Input",
                "PV",
                "Process value: the measured value to control.",
            ),
            (
                "InputAuto",
                "Auto",
                "1: automatic; 0: manual, the output is the manual value.",
            ),
            (
                "InputReset",
                "Off",
                "Off: a short pulse resets the output, a longer one locks the block.",
            ),
            ("Target", "SP", "Setpoint the process value should reach."),
            ("P", "Kp", "Proportional gain."),
            ("I", "Ki", "Integral gain."),
            ("D", "Kd", "Derivative gain."),
            ("Remanence", "Rem", REM),
            (
                "SampleTime",
                "St",
                "Interval at which the output is calculated.",
            ),
            (
                "Trigger",
                "Th",
                "A smaller difference between process value and setpoint is ignored.",
            ),
            ("MV", "Mv", "Manual value: the output while Auto is 0."),
            ("Min", "Min", "Lowest output value."),
            ("Max", "Max", "Highest output value."),
            ("AQ", "CO", "Controller output."),
        ],
        "Ramp" => &[
            (
                "InputEnable",
                "Off",
                "Off: a short pulse resets the output, a longer one locks the block.",
            ),
            ("InputSelect", "S", "Target: 0 is Level1, 1 is Level2."),
            (
                "InputStop",
                "St",
                "While on, the output is the start value.",
            ),
            ("Remanence", "Rem", REM),
            ("StartValue", "Sv", "Value while Stop is on."),
            ("Rate", "Sts", "Change of the value every 100 ms."),
            ("Level1", "L1", "First target value."),
            ("Level2", "L2", "Second target value."),
            ("AQ", "V", "The moving value."),
        ],
        "DewPoint" => &[
            ("Temp", "ϑ", "Air temperature."),
            ("Humid", "H", "Relative humidity of the air."),
            ("Baro", "Bp", "Air pressure."),
            ("Off", "O", "Offset added to the dew point."),
            ("DewP", "ϑd", "The dew point."),
        ],
        "BinDecoder" => &[
            ("Input", "V", "Number to split."),
            ("Q1", "Bit 0", "Bit 0, worth 1."),
            ("Q2", "Bit 1", "Bit 1, worth 2."),
            ("Q3", "Bit 2", "Bit 2, worth 4."),
            ("Q4", "Bit 3", "Bit 3, worth 8."),
            ("Q5", "Bit 4", "Bit 4, worth 16."),
            ("Q6", "Bit 5", "Bit 5, worth 32."),
            ("Q7", "Bit 6", "Bit 6, worth 64."),
            ("Q8", "Bit 7", "Bit 7, worth 128."),
            ("Q9", "Bit 8", "Bit 8, worth 256."),
            ("Q10", "Bit 9", "Bit 9, worth 512."),
            ("Q11", "Bit 10", "Bit 10, worth 1024."),
            ("Q12", "Bit 11", "Bit 11, worth 2048."),
            ("Q13", "Bit 12", "Bit 12, worth 4096."),
            ("Q14", "Bit 13", "Bit 13, worth 8192."),
            ("Q15", "Bit 14", "Bit 14, worth 16384."),
            ("Q16", "Bit 15", "Bit 15, worth 32768."),
            ("Q17", "Bit 16", "Bit 16, worth 65536."),
            ("Q18", "Bit 17", "Bit 17, worth 131072."),
            ("Q19", "Bit 18", "Bit 18, worth 262144."),
            ("Q20", "Bit 19", "Bit 19, worth 524288."),
            ("Q21", "Bit 20", "Bit 20, worth 1048576."),
            ("Q22", "Bit 21", "Bit 21, worth 2097152."),
            ("Q23", "Bit 22", "Bit 22, worth 4194304."),
            ("Q24", "Bit 23", "Bit 23, worth 8388608."),
            ("Q25", "Bit 24", "Bit 24, worth 16777216."),
            ("Q26", "Bit 25", "Bit 25, worth 33554432."),
            ("Q27", "Bit 26", "Bit 26, worth 67108864."),
            ("Q28", "Bit 27", "Bit 27, worth 134217728."),
            ("Q29", "Bit 28", "Bit 28, worth 268435456."),
            ("Q30", "Bit 29", "Bit 29, worth 536870912."),
            ("Q31", "Bit 30", "Bit 30, worth 1073741824."),
            ("Q32", "Bit 31", "Bit 31, worth 2147483648."),
        ],
        "BinEncoder" => &[
            ("Input1", "Bit 0", "Bit 0, worth 1."),
            ("Input2", "Bit 1", "Bit 1, worth 2."),
            ("Input3", "Bit 2", "Bit 2, worth 4."),
            ("Input4", "Bit 3", "Bit 3, worth 8."),
            ("Input5", "Bit 4", "Bit 4, worth 16."),
            ("Input6", "Bit 5", "Bit 5, worth 32."),
            ("Input7", "Bit 6", "Bit 6, worth 64."),
            ("Input8", "Bit 7", "Bit 7, worth 128."),
            ("Input9", "Bit 8", "Bit 8, worth 256."),
            ("Input10", "Bit 9", "Bit 9, worth 512."),
            ("Input11", "Bit 10", "Bit 10, worth 1024."),
            ("Input12", "Bit 11", "Bit 11, worth 2048."),
            ("Input13", "Bit 12", "Bit 12, worth 4096."),
            ("Input14", "Bit 13", "Bit 13, worth 8192."),
            ("Input15", "Bit 14", "Bit 14, worth 16384."),
            ("Input16", "Bit 15", "Bit 15, worth 32768."),
            ("Input17", "Bit 16", "Bit 16, worth 65536."),
            ("Input18", "Bit 17", "Bit 17, worth 131072."),
            ("Input19", "Bit 18", "Bit 18, worth 262144."),
            ("Input20", "Bit 19", "Bit 19, worth 524288."),
            ("Input21", "Bit 20", "Bit 20, worth 1048576."),
            ("Input22", "Bit 21", "Bit 21, worth 2097152."),
            ("Input23", "Bit 22", "Bit 22, worth 4194304."),
            ("Input24", "Bit 23", "Bit 23, worth 8388608."),
            ("Input25", "Bit 24", "Bit 24, worth 16777216."),
            ("Input26", "Bit 25", "Bit 25, worth 33554432."),
            ("Input27", "Bit 26", "Bit 26, worth 67108864."),
            ("Input28", "Bit 27", "Bit 27, worth 134217728."),
            ("Input29", "Bit 28", "Bit 28, worth 268435456."),
            ("Input30", "Bit 29", "Bit 29, worth 536870912."),
            ("Input31", "Bit 30", "Bit 30, worth 1073741824."),
            ("Input32", "Bit 31", "Bit 31, worth 2147483648."),
            ("Value", "V", "The number."),
        ],
        "Shift" => &[
            (
                "Trigger",
                "Tr",
                "A pulse stores Data and shifts the register.",
            ),
            ("InputData", "D", "Bit to store."),
            ("InputDir", "Dir", "Direction of the shift."),
            ("Bit", "Rb", "Register bit the output shows."),
            ("Q", "O", "The selected register bit."),
        ],
        "Sequencer" => &[
            ("InputTrigger", "Tr", "A pulse switches the next output on."),
            ("InputPos", "P", "Selects an output by number, 0 to 8."),
            ("Reset", "R", "While on, the default output is selected."),
            (
                "InputDisable",
                "DisPc",
                "Disables Trigger and Position while on.",
            ),
            ("Remanence", "Rem", REM),
            ("Max", "Max", "Number of outputs used."),
            ("Def", "Dv", "Output after a reset, 0 for none."),
            ("Q1", "O1", "Output 1."),
            ("Q2", "O2", "Output 2."),
            ("Q3", "O3", "Output 3."),
            ("Q4", "O4", "Output 4."),
            ("Q5", "O5", "Output 5."),
            ("Q6", "O6", "Output 6."),
            ("Q7", "O7", "Output 7."),
            ("Q8", "O8", "Output 8."),
            ("AQ", "Sel", "Number of the selected output, 0 for none."),
        ],
        "FlipFlop" => &[
            ("InputS", "S", "Switches the output on."),
            ("InputR", "R", "Switches the output off; it wins over Set."),
            ("Remanence", "Rem", REM),
            ("Q", "Q", "The stored state."),
        ],
        "RSFlipFlop" => &[
            ("InputS", "S", "A pulse switches the output on."),
            ("InputTrigger", "Tg", "A pulse toggles the output."),
            (
                "InputR",
                "R",
                "A pulse switches the output off; it wins over the other inputs.",
            ),
            ("Remanence", "Rem", REM),
            ("Q", "O", "The stored state."),
        ],
        "Mod" => &[
            ("Input1", "V1", "Value to divide."),
            ("Input2", "V2", "Value to divide by."),
            (
                "AQ",
                "Int",
                "Remainder of the integer division: 13 and 5 give 3.",
            ),
            (
                "AQ2",
                "Dec",
                "Remainder of the decimal division: 13.3 and 5.2 give 2.9.",
            ),
        ],
        "RandomGen" => &[
            (
                "InputEnable",
                "En",
                "The output switches at random while this is on.",
            ),
            ("Remanence", "Rem", REM),
            (
                "TimeOn",
                "Son",
                "Longest time until the output switches on.",
            ),
            (
                "TimeOff",
                "Soff",
                "Longest time until the output switches off.",
            ),
            ("Q", "Ran", "The random output."),
        ],
        "Rand" => &[
            ("Input", "C", "A pulse creates a new number."),
            ("InputEnable", "DisPc", "Locks Trigger while on."),
            ("Minimum", "Min", "Smallest number."),
            ("Maximum", "Max", "Largest number."),
            (
                "Factor",
                "Sts",
                "Distance between two possible numbers, counted from Min.",
            ),
            ("AQ", "Ran", "The random number."),
        ],
        "RetOnDelay" => &[
            ("InputTrigger", "Tr", "Starts the delay."),
            ("Reset", "Off", OFF),
            ("Remanence", "Rem", REM),
            ("Time", "Don", "How long until the output switches on."),
            ("Q", "O", "On after the delay."),
        ],
        "TextGenerator" => &[
            (
                "Trigger",
                "Tr",
                "Creates the texts on a rising edge and clears them on a falling edge.",
            ),
            ("I1", "V1", "Value 1: `<v1>` in a text."),
            ("I2", "V2", "Value 2: `<v2>` in a text."),
            ("I3", "V3", "Value 3: `<v3>` in a text."),
            ("I4", "V4", "Value 4: `<v4>` in a text."),
            ("I5", "V5", "Value 5: `<v5>` in a text."),
            ("I6", "V6", "Value 6: `<v6>` in a text."),
            ("I7", "V7", "Value 7: `<v7>` in a text."),
            ("I8", "V8", "Value 8: `<v8>` in a text."),
            ("UserID", "Uid", "User whose fields the texts can use."),
            (
                "Td",
                "Td",
                "Delay in ms between the trigger and the texts, so that every input is set.",
            ),
            (
                "Tu",
                "Tu",
                "Interval at which the texts are updated while Trigger is on.",
            ),
            ("TQ", "Txt", "The text of the setting Text."),
            ("TQ1", "Txt1", "The text of the setting Text1."),
            ("TQ2", "Txt2", "The text of the setting Text2."),
            ("TQ3", "Txt3", "The text of the setting Text3."),
            ("TQ4", "Txt4", "The text of the setting Text4."),
            ("OutputAPI", "API", API),
        ],
        "StateV" => &[("I", "I", "Input: the value the app shows.")],
        "Mult" => &[
            ("Input1-2", "V1-2", "Value #."),
            ("AQ", "O", "Value 1 times value 2."),
        ],
        "Add" => &[
            ("Input1-2", "V1-2", "Value #."),
            ("AQ", "O", "Value 1 plus value 2."),
        ],
        "Sub" => &[
            ("Input1-2", "V1-2", "Value #."),
            ("AQ", "O", "Value 1 minus value 2."),
        ],
        "Div" => &[
            ("Input1", "V1", "Value 1, the dividend."),
            ("Input2", "V2", "Value 2, the divisor."),
            ("AQ", "O", "Value 1 divided by value 2."),
        ],
        "Avg" => &[
            ("Input", "V", "Value whose moving average is taken."),
            (
                "Reset",
                "R",
                "Reset: stops averaging; the output follows the input.",
            ),
            ("Remanence", "Rem", REM),
            ("Time", "C", "Polling cycle: how often the input is read."),
            ("Max", "N", "Number of readings averaged."),
            ("AQ", "Avg", "Average of the readings."),
        ],
        "Int" => &[
            ("Input", "V", "Value to round."),
            (
                "Mode",
                "Ro",
                "Rounding: 0 always rounds down, 1 rounds to the nearest whole number.",
            ),
            ("AQ", "R", "Result: the value as a whole number."),
        ],
        "UpDownCounter" => &[
            ("Trigger", "C", "Count: each pulse counts up or down by 1."),
            ("InputDir", "Dir", "Direction: 0 counts up, 1 counts down."),
            (
                "Reset",
                "R",
                "Reset: the output goes off and the count returns to the start value.",
            ),
            ("OnValue", "Von", "On-value of the output."),
            ("OffValue", "Voff", "Off-value of the output."),
            ("Remanence", "Rem", REM),
            ("StartValue", "Sv", "Start value of the count."),
            (
                "Q",
                "O",
                "Output: switches at the on-value and the off-value.",
            ),
            ("AQ", "V", "Counter value."),
        ],
        "HourCounter" => &[
            (
                "InputEnable",
                "En",
                "Enable: the counters run while it is on.",
            ),
            (
                "Reset",
                "Rmc",
                "Resets the maintenance counter to the maintenance interval.",
            ),
            ("InputResetAll", "Off", OFF),
            (
                "Unit",
                "Tu",
                "Time unit of the analog outputs: 0 s, 1 min, 2 h, 3 days.",
            ),
            (
                "Maintenance",
                "Mi",
                "Maintenance interval in seconds; 0 leaves the output unused.",
            ),
            ("Q", "Me", "On when the maintenance interval is exceeded."),
            ("AQ", "To", "Total operating time."),
            ("AQl", "Lst", "Last start time."),
            (
                "AQr",
                "Rtm",
                "Time remaining until the maintenance interval.",
            ),
            ("OutputAPI", "API", API),
        ],
        "Counter" => &[
            ("Trigger", "C", "Count: each pulse counts up by 1."),
            ("Reset", "Off", OFF),
            ("Remanence", "Rem", REM),
            ("EndValue", "L", "Limit; 0 is the largest count."),
            (
                "Mode",
                "M",
                "0 starts over at the limit, 1 stops there until a reset.",
            ),
            ("Q", "Lr", "On when the count reaches the limit."),
            ("AQ", "V", "Counter value."),
        ],
        "PulseBy" => &[
            (
                "Text",
                "T",
                "Text searched for the block's search patterns.",
            ),
            ("Time", "Pd", "Pulse duration."),
            ("Pulse", "P", "Pulse when a search pattern is found."),
        ],
        "AMemory" => &[
            ("Input", "V", "Value stored on a rising edge at Set."),
            ("Trigger", "Set", "Set: a rising edge stores the value."),
            ("Reset", "Off", "Off: a pulse resets the output."),
            ("Remanence", "Rem", REM),
            ("AQ", "V", "The stored value."),
        ],
        "HeatIRoomController2" => HEAT_I_ROOM_CONTROLLER2,
        "Irrigation" => &[
            (
                "A",
                "Act",
                "Activation: starts irrigation unless enough rain fell or is forecast.",
            ),
            (
                "AIv",
                "Sel",
                "Select valve: 1–8 turns on that valve, 0 all off, 9 all on.",
            ),
            (
                "Rf",
                "Raf",
                "Rain forecast: expected precipitation in the next hours.",
            ),
            (
                "Ra",
                "Ra",
                "Rain: a rain sensor, used to measure how long it rained.",
            ),
            (
                "MaxP",
                "MaxR",
                "Maximum forecast precipitation above which A does not start.",
            ),
            (
                "MaxR",
                "MaxRa",
                "Maximum rain duration in the last 24 hours above which A does not start.",
            ),
            (
                "Tv1-8",
                "Tv1-8",
                "Valve time #: how long valve # runs before the next one.",
            ),
            ("Qp", "P", "Pump output."),
            ("Qv1-8", "V1-8", "Valve # output."),
            ("AQv", "Av", "Active valve: 0 all off, 9 all on."),
            ("OutputAPI", "API", API),
        ],
        "Alarm" => ALARM,
        "SmokeAlarm" => SMOKE_ALARM,
        "EFM" => &[
            ("Pre", "Pre", "Price per kWh exported."),
            ("Pri", "Pri", "Price per kWh imported."),
            ("CO2", "CO2", "Kilograms of CO2 saved per kWh produced."),
            ("OGpwr", "Gpwr", "Grid power."),
            ("OPpwr", "Ppwr", "Production power."),
            ("OCpwr", "Cpwr", "Consumption power."),
            ("OSpwr", "Spwr", "Energy storage power."),
            ("OEd", "Ed", "Energy exported today."),
            ("OId", "Id", "Energy imported today."),
            ("OPd", "Pd", "Energy produced today."),
            ("OCd", "Cd", "Energy consumed today."),
            ("OScd", "Scd", "Self-consumption today."),
            ("OCo2d", "Co2d", "CO2 saved today: OPd × CO2."),
            (
                "OYd",
                "Yd",
                "Yield today: production used at the import price plus export at the export price.",
            ),
            ("Rest", "Rest", "Remaining power of the top group."),
            ("OutputAPI", "API", API),
        ],
        "TpfController" => TPF_CONTROLLER,
        "NfcCodeTouch" => NFC_CODE_TOUCH,
        "Intercom" => &[
            (
                "Ib",
                "Bell",
                "Activate bell: rings the bell output and the assigned audio players.",
            ),
            (
                "Mute",
                "Mute",
                "Mute bell: silences the bell output and audio players while on.",
            ),
            (
                "TTS",
                "TTS",
                "Text to speech: a message played over the intercom speakers.",
            ),
            ("Lon", "Bbl", "Turns the bell button light on."),
            (
                "Timeout",
                "maxB",
                "Maximum bell duration of the Qb and Qmute outputs.",
            ),
            ("Lbr", "Bbr", "Brightness of the bell button light."),
            ("Tp", "Qon", "On-duration of the custom outputs Q1–Q3."),
            ("Qb", "Bell", "Bell output, for a doorbell."),
            (
                "Qmute",
                "Mute",
                "Bell muted: on when the bell rings while muted, for an alternative signal.",
            ),
            (
                "Q1-3",
                "O1-3",
                "Custom output #, named in the settings and triggered from the app.",
            ),
            ("API", "API", API),
        ],
        "MeterDig" => &[
            (
                "A",
                "S",
                "State: while 1, the meter runs at the power Ppwr.",
            ),
            (
                "R",
                "R",
                "Reset: a pulse resets the readings; held on it locks the block.",
            ),
            (
                "Ppwr",
                "Pf",
                "Power rating or nominal flow, used while A is on.",
            ),
            (
                "Mro",
                "Mro",
                "Meter reading offset, added to the reading OMr.",
            ),
            ("OPf", "Pf", "Current power or flow."),
            ("OMr", "Mr", METER_MR),
            ("ORd", "Rd", "Reading today."),
            ("ORld", "Rld", "Reading yesterday."),
            ("ORm", "Rm", "Reading this month."),
            ("ORlm", "Rlm", "Reading last month."),
            ("ORy", "Ry", "Reading this year."),
            ("ORly", "Rly", "Reading last year."),
            ("OutputAPI", "API", API),
        ],
        "MeterAbsUni" => &[
            (
                "Pf",
                "Pf",
                "Power or flow; alone, the reading is computed from it.",
            ),
            (
                "Mr",
                "Mr",
                "Meter reading, for meters that send their reading as a value.",
            ),
            (
                "R",
                "R",
                "Reset: a pulse resets the readings; held on it locks the block.",
            ),
            (
                "Mro",
                "Mro",
                "Meter reading offset, added to the reading OMr.",
            ),
            ("OPf", "Pf", "Current power or flow."),
            ("OMr", "Mr", METER_MR),
            ("ORd", "Rd", "Reading today."),
            ("ORld", "Rld", "Reading yesterday."),
            ("ORm", "Rm", "Reading this month."),
            ("ORlm", "Rlm", "Reading last month."),
            ("ORy", "Ry", "Reading this year."),
            ("ORly", "Rly", "Reading last year."),
            ("OutputAPI", "API", API),
        ],
        "MeterAbsBi" => &[
            (
                "Pf",
                "Pf",
                "Power or flow; alone, the readings are computed from it.",
            ),
            (
                "Mr1",
                "Mrc",
                "Meter reading of consumption, for meters that send their reading.",
            ),
            (
                "Mr2",
                "Mrd",
                "Meter reading of delivery, for meters that send their reading.",
            ),
            (
                "R",
                "R",
                "Reset: a pulse resets the readings; held on it locks the block.",
            ),
            ("OPf", "Pf", "Current power or flow."),
            ("OutputAPI", "API", API),
        ],
        "MeterAbsSt" => &[
            (
                "Pf",
                "Pf",
                "Power or flow; alone, the readings are computed from it.",
            ),
            ("Slvl", "Slvl", "Storage level or state of charge."),
            (
                "R",
                "R",
                "Reset: a pulse resets the readings; held on it locks the block.",
            ),
            ("OPf", "Pf", "Current power or flow."),
            ("OutputAPI", "API", API),
        ],
        _ => return None,
    })
}

const METER_MR: &str = "Meter reading.";

const AUTO_JALOUSIE: &[Entry] = &[
    (
        "InputTrigger",
        "Tg",
        "Toggle: open, stop, close in turn, for a single button.",
    ),
    (
        "InputTriggerUp",
        "Po",
        "Partial open while held; a long or double click opens fully.",
    ),
    (
        "InputTriggerDown",
        "Pc",
        "Partial close while held; a long or double click closes fully.",
    ),
    (
        "EndUp",
        "Co",
        "Complete open; stops when the shade is moving.",
    ),
    (
        "EndDown",
        "Cc",
        "Complete close; stops when the shade is moving.",
    ),
    (
        "Shade",
        "So",
        "Slightly open: closes, then sets the slats or position by Back.",
    ),
    ("AutoShade", "Sps", "Starts the sun position automatic."),
    (
        "EnAutoShade",
        "DisSp",
        "Disables the sun position automatic while on.",
    ),
    (
        "ReactAutoShade",
        "Spr",
        "Restarts the sun position automatic.",
    ),
    (
        "Safety",
        "Wa",
        "Wind alarm: moves to the wind alarm position SO and locks the block.",
    ),
    (
        "Window",
        "Dwc",
        "Door/window contact: open (1) opens the shade fully and locks it.",
    ),
    (
        "Stop",
        "Off",
        "Off: a short pulse stops, a longer one locks the block.",
    ),
    ("ManualPosition", "Pos", "Moves the shade to this position."),
    ("ManualLamelle", "Slat", "Moves the slats to this position."),
    (
        "Gesture",
        "T5",
        "T5 control: button 1 opens, button 4 closes.",
    ),
    (
        "InputDisable",
        "DisPc",
        "Disable periphery control: locks the push-button inputs; the app still works.",
    ),
    (
        "Type",
        "Type",
        "Shading type: 0 venetian blinds, 1 roller blinds, 2–5 curtains, 6 awning.",
    ),
    (
        "Dir",
        "Dir",
        "Compass direction of the window: 0 north, 90 east, 180 south; −1 not set.",
    ),
    ("TimeEnd", "Opd", "Opening duration."),
    ("TimeEndDown", "Cld", "Closing duration."),
    (
        "SO",
        "Wap",
        "Wind alarm position: 0 completely open, 1 completely closed.",
    ),
    (
        "AutoShadeEnd",
        "Spe",
        "End action of the sun position automatic: 0 none, 1 open, 2 close, 3 slats level.",
    ),
    (
        "AutMode",
        "Spm",
        "Sun position automatic mode, such as optimal brightness or cooling.",
    ),
    (
        "MinPulse",
        "Tlc",
        "Long-click time on InputTriggerUp/Down for a complete open or close.",
    ),
    (
        "DblClk",
        "Tdc",
        "Double-click time on InputTriggerUp/Down for a complete open or close; 0 = off.",
    ),
    (
        "DirTol",
        "Dts",
        "Direction tolerance when the sun enters the shading area.",
    ),
    (
        "DirTol2",
        "Dte",
        "Direction tolerance when the sun leaves the shading area.",
    ),
    (
        "AutoShadeTime",
        "Spi",
        "How often the slats may adjust during the sun position automatic.",
    ),
    (
        "SRoff",
        "Spos",
        "Start offset of the sun position automatic, relative to sunrise.",
    ),
    (
        "SSoff",
        "Spoe",
        "End offset of the sun position automatic, relative to sunset.",
    ),
    ("Width", "Sw", "Slat width."),
    ("Space", "Sd", "Distance between two slats."),
    (
        "Rdd",
        "Rdd",
        "Reference drive down: every close command drives the full closing duration.",
    ),
    (
        "TimeBlock",
        "Mld",
        "Motor lock duration between direction changes.",
    ),
    (
        "TurnOffset",
        "Bldo",
        "Backlash duration when moving in the opposite direction.",
    ),
    (
        "Deadtime",
        "Bld",
        "Backlash duration when moving in the same direction.",
    ),
    (
        "MinMove",
        "minTd",
        "Minimum travel time on a pulse at InputTriggerUp or InputTriggerDown.",
    ),
    (
        "Back",
        "Rd",
        "Return duration until the slats are level; for other shades the Shade position.",
    ),
    ("OutputUp", "Op", "Open: drives the motor up."),
    ("OutputDown", "Cl", "Close: drives the motor down."),
    (
        "OutputPos",
        "Pos",
        "Position of the shade: 0 open, 1 closed.",
    ),
    (
        "OutputLPos",
        "Slat",
        "Position of the slats: 0 horizontal, 1 vertical.",
    ),
    (
        "OutputAutoShade",
        "Sp",
        "On while the sun position automatic is active.",
    ),
    (
        "OutputSafety",
        "Wds",
        "On while the wind alarm or the door/window contact is active.",
    ),
    ("OutputLock", "Off", "On while Stop is on."),
    (
        "OutputCombined",
        "AQpp",
        "Command output for specific devices: command, position and slat angle.",
    ),
    ("TargetPos", "TPos", "Target position of the shade."),
    ("OutputAPI", "API", API),
];

const CENTRAL_SHADE: &[Entry] = &[
    (
        "InputTrigger",
        "Tg",
        "Toggle: open, stop, close in turn, for a single button.",
    ),
    ("InputTriggerUp", "Po", "Partial open while held."),
    ("InputTriggerDown", "Pc", "Partial close while held."),
    ("EndUp", "Co", "Complete open; cannot be stopped."),
    ("EndDown", "Cc", "Complete close; cannot be stopped."),
    (
        "Shade",
        "So",
        "Slightly open: closes, then sets the slats or position.",
    ),
    ("AutoShade", "Sps", "Starts the sun position automatic."),
    (
        "EnAutoShade",
        "DisSp",
        "Disables the sun position automatic while on.",
    ),
    (
        "ReactAutoShade",
        "Spr",
        "Restarts the sun position automatic.",
    ),
    (
        "Safety",
        "Wa",
        "Wind alarm: moves to the wind alarm position and locks the shades.",
    ),
    (
        "Stop",
        "Off",
        "Off: a short pulse stops, a longer one locks the block.",
    ),
    (
        "ManualPosition",
        "Pos",
        "Moves the shades to this position.",
    ),
    ("ManualLamelle", "Slat", "Moves the slats to this position."),
    (
        "Gesture",
        "T5",
        "T5 control: button 1 opens, button 4 closes.",
    ),
    (
        "InputDisable",
        "DisPc",
        "Disable periphery control: locks the push-button inputs; the app still works.",
    ),
    ("OutOpen", "No", "Number of open shades."),
    ("OutClose", "Nc", "Number of closed shades."),
    ("OutputAPI", "API", API),
];

const LIGHT_CONTROLLER2: &[Entry] = &[
    (
        "I1-8",
        "Lc1-8",
        "Light circuit #: a pulse switches it, a long click dims it.",
    ),
    (
        "InputTriggerUp",
        "M+",
        "Next mood; a double click switches off and pulses OutputReset.",
    ),
    (
        "InputTriggerDown",
        "M-",
        "Previous mood; a double click switches off and pulses OutputReset.",
    ),
    ("Select", "Mood", "Selects a mood by its ID."),
    (
        "Reset",
        "Off",
        "Off: a short pulse switches off, a longer one locks the block.",
    ),
    (
        "Sel1-8",
        "T5/1-8",
        "T5 control #: selects the assigned mood, further pulses the next ones.",
    ),
    ("EnMove", "DisP", "Disables Presence and Move while on."),
    (
        "Move",
        "Mo",
        "Motion: activates the presence mood; switches off MoveOn after it falls.",
    ),
    ("On", "On", "All on: activates mood 99, or every light."),
    ("Alarm", "Alarm", "Alarm: every light flashes while on."),
    (
        "AlarmClock",
        "Buzzer",
        "Buzzer: activates the alarm clock mood (98).",
    ),
    (
        "Brightness",
        "Br",
        "Current brightness; above BrightnessLimit, presence and motion are ignored.",
    ),
    (
        "InputDisable",
        "DisPc",
        "Disable periphery control: locks the push-button inputs; the app still works.",
    ),
    (
        "Presence",
        "P",
        "Presence: activates the presence mood while on.",
    ),
    ("RtD", "Rtd", RTD),
    (
        "MasterBr",
        "MBr",
        "Master brightness: scales every light circuit by this value.",
    ),
    ("Remanence", "Rem", REM),
    (
        "BrightnessLimit",
        "Brt",
        "Brightness threshold above which presence and motion are ignored.",
    ),
    (
        "MoveOn",
        "Moet",
        "Motion extend time after the motion input falls.",
    ),
    (
        "MoveIgnore",
        "Pto",
        "Presence timeout: presence is ignored this long after switching off by hand.",
    ),
    ("Step", "Sts", "Step size of the brightness when dimming."),
    (
        "Steptime",
        "Str",
        "Step rate when dimming: one Step every Steptime seconds.",
    ),
    (
        "Min",
        "MinBr",
        "Minimum brightness when dimming a circuit directly (0–50%).",
    ),
    (
        "Max",
        "MaxBr",
        "Maximum brightness when dimming a circuit directly (50–100%).",
    ),
    (
        "Wrap",
        "Dm",
        "Dim mode: on, a long click dims back and forth between Min and Max.",
    ),
    (
        "NoLast",
        "Lv",
        "Last value: off, circuits 1–4 switch on at their last brightness, on at Max.",
    ),
    (
        "MoveScene",
        "Pm",
        "Presence mood: the mood ID that Presence and Move start; 0 = the automatic's.",
    ),
    ("MaxP", "Tdc", "Time for a double click."),
    (
        "MoveTimeout",
        "Met",
        "Manual operation extend time: lights switch off after it, even if set by hand.",
    ),
    (
        "RGBalt",
        "Ao",
        "Alternative operation of circuits 1–4: a pulse cycles the RGB primary colors.",
    ),
    (
        "SceneMixTime",
        "Mmd",
        "Long-click time on Sel1–Sel8 to mix in a mood; 0 = no mixing.",
    ),
    ("FadingTime", "Ft", "Fading time when moods change."),
    (
        "AlarmClockPeriod",
        "Fbu",
        "Fading time of the alarm clock mood.",
    ),
    (
        "DayMinTemp",
        "MinCt",
        "Minimum (warm) color temperature for daylight control.",
    ),
    (
        "DayMaxTemp",
        "MaxCt",
        "Maximum (cool) color temperature for daylight control.",
    ),
    (
        "AlarmPeriod",
        "Afi",
        "Flashing interval of the lights during an alarm.",
    ),
    (
        "AlarmBrightness",
        "MaxAbr",
        "Maximum brightness of the lights during an alarm or all on.",
    ),
    ("AQ1-18", "Lc1-18", "Light circuit # output."),
    (
        "Scene",
        "M",
        "Current mood ID: 0 off, 98 buzzer, 99 all on, −1 user-defined.",
    ),
    (
        "OutputReset",
        "2C",
        "Pulse on a double or triple click, or on Reset.",
    ),
    ("OutputResetAll", "3C", "Pulse on a triple click."),
    ("OutputAPI", "API", API),
];

const HEAT_I_ROOM_CONTROLLER2: &[Entry] = &[
    (
        "AMode",
        "Mode",
        "Mode: −1 off, 0–2 automatic by schedule, 3–5 fixed setpoint (Input).",
    ),
    ("Input", "ϑt", "Target temperature in fixed setpoint mode."),
    ("Temp", "ϑc", "Current room temperature."),
    ("Window", "Dwc", "Door/window contact: 0 closed, 1 open."),
    (
        "Comfort",
        "C",
        "Comfort: starts comfort mode; when it falls, TimeC keeps it.",
    ),
    (
        "Save",
        "E",
        "Eco: starts eco mode; when it falls, TimeS keeps it.",
    ),
    (
        "Save2",
        "Bp",
        "Building protection: starts it; when it falls, TimeS keeps it.",
    ),
    (
        "Move",
        "P",
        "Presence: extends comfort mode while on, then for TimeMv.",
    ),
    (
        "Reset",
        "Off",
        "Off: a short pulse cancels the input timers, a longer one locks the block.",
    ),
    ("DisMv", "DisP", "Disables the presence input while on."),
    ("RtD", "Rtd", RTD),
    (
        "TempO",
        "ϑo",
        "Outdoor temperature, used with the door/window contact.",
    ),
    (
        "InCo2",
        "CO2",
        "CO2 level, passed on to the app and targets; not used for control.",
    ),
    (
        "InHumid",
        "H",
        "Relative humidity, passed on to the app and targets; not used for control.",
    ),
    (
        "inFan",
        "Fan",
        "Fan speed: 0 off, 1 auto, 2–7 silent to very high.",
    ),
    (
        "inAirDir",
        "ADir",
        "Airflow direction: 1 auto, 2–6 positions, 7 swing, 8 no swing.",
    ),
    ("TComfort", "ϑch", "Comfort temperature when heating."),
    ("TComfortC", "ϑcc", "Comfort temperature when cooling."),
    (
        "TComfortHC",
        "ϑchc",
        "Comfort temperature for heating and cooling.",
    ),
    (
        "TDiff",
        "ϑd",
        "Allowed deviation from the target in comfort mode.",
    ),
    (
        "TShadeHeat",
        "ϑsh",
        "Temperature above which shading starts while heating.",
    ),
    (
        "TShadeCool",
        "ϑsc",
        "Temperature above which shading starts while cooling.",
    ),
    (
        "TSaveL",
        "ϑeh",
        "Eco heating temperature, below the comfort heating temperature.",
    ),
    (
        "TSaveU",
        "ϑec",
        "Eco cooling temperature, above the comfort cooling temperature.",
    ),
    ("TSave", "ϑe", "Allowed deviation from comfort in eco mode."),
    ("TDeepSleep", "ϑfp", "Frost protection temperature."),
    ("TMax", "ϑhp", "Heat protection temperature."),
    (
        "TimeMove",
        "Vs",
        "Valve standstill: days after which an unused valve is moved.",
    ),
    ("TimeC", "Cet", "Comfort extend time after Comfort falls."),
    (
        "TimeS",
        "EBpet",
        "Eco and building protection extend time after Save or Save2 falls.",
    ),
    ("TimeMv", "Pet", "Presence extend time after Move falls."),
    (
        "THCelvin",
        "Hs",
        "Heating-up speed: time to raise the room by 1 °C; 0 = learned.",
    ),
    (
        "TCCelvin",
        "Cs",
        "Cooling-down speed: time to lower the room by 1 °C; 0 = learned.",
    ),
    (
        "TPWM",
        "Pwm",
        "PWM interval of outputs configured as PWM; 0 = automatic.",
    ),
    (
        "TWin",
        "Ddwc",
        "Delay before building protection after a door or window opens.",
    ),
    (
        "TExcess",
        "ϑExc",
        "Target offset while surplus heating or cooling is signalled.",
    ),
    (
        "AQh",
        "H",
        "Heating: output for valves or actuators that can only heat.",
    ),
    (
        "AQc",
        "C",
        "Cooling: output for valves or actuators that can only cool.",
    ),
    (
        "AQhc",
        "HC",
        "Heating/cooling: output for valves or actuators that do both.",
    ),
    (
        "AQh1-3",
        "H1-3",
        "Heating source # output, for a heating and cooling controller's source.",
    ),
    (
        "AQc1-3",
        "C1-3",
        "Cooling source # output, for a heating and cooling controller's source.",
    ),
    (
        "AQhc1-3",
        "HC1-3",
        "Heating/cooling source # output, for a heating and cooling controller's source.",
    ),
    (
        "Qs",
        "Shd",
        "Shading demand, for the AutoShade input of automatic shading.",
    ),
    (
        "AQs",
        "HCm",
        "Heating/cooling mode: 1 heating, −1 cooling, 0 off.",
    ),
    (
        "Qe",
        "Error",
        "Error: past frost or heat protection, or far from the target after heating.",
    ),
    ("Qa", "TxErr", "Error text."),
    ("AQt", "ϑt", "Target temperature."),
    ("AQhm", "Om", "Current operating mode ID of the schedule."),
    (
        "AQtm",
        "Os",
        "Temperature mode: −1 off, 0 eco, 1 comfort, 2 building protection, 3–4 manual.",
    ),
    (
        "Qb",
        "Boost",
        "Boost: on while preheating or far from the target temperature.",
    ),
    ("OutputAPI", "API", API),
];

const ALARM: &[Entry] = &[
    ("Remanence", "Rem", REM),
    ("Delay", "Ard", "Arming delay."),
    ("TQ1", "Sad", "Silent alarm delay."),
    ("TQ2", "Aad", "Audible alarm delay."),
    ("TQ3", "Vad", "Visual alarm delay."),
    ("TQ4", "Iad", "Internal alarm delay."),
    ("TQ5", "Ead", "External alarm delay."),
    ("TQ6", "Rad", "Remote alarm delay."),
    (
        "TI",
        "Eip",
        "Minimum time an alarm input pulse stays active, for counting sensors.",
    ),
    (
        "WI2",
        "Spt",
        "Time window in which a second presence sensor must trigger.",
    ),
    (
        "TM",
        "Atm",
        "Alarm test mode: 1 = only the test output QT fires.",
    ),
    (
        "MaxDurOut",
        "MaxA",
        "Maximum alarm duration, then a silent alarm; 0 = no limit.",
    ),
    (
        "AutoConfirm",
        "Sac",
        "Silent alarm confirmation: 1 confirms it when MaxDurOut is reached.",
    ),
    (
        "IInit",
        "Aoc",
        "Arm open contact: 1 = an open window only alarms when its state changes.",
    ),
    (
        "Q",
        "S",
        "Status: 0 disarmed, 1 armed with, 2 armed without motion sensors.",
    ),
    ("Q1", "Sa", "Silent alarm."),
    ("Q2", "Aa", "Audible alarm."),
    ("Q3", "Va", "Visual alarm."),
    ("Q4", "Ia", "Internal alarm."),
    ("Q5", "Ea", "External alarm."),
    ("Q6", "Ra", "Remote alarm."),
    ("AQ", "N", "Number of active sensors."),
    ("QT", "At", "Alarm test: used when TM is 1."),
    ("AQr", "Rtad", "Remaining time of the arming delay."),
    ("TQ", "Ca", "Cause of the last alarm."),
    ("OutTime", "Ta", "Date and time of the last alarm."),
    (
        "Qo",
        "WDs",
        "Window/door state: on while any window or door is open.",
    ),
    (
        "TTS",
        "WDot",
        "Names of the windows and doors open while arming, for text to speech.",
    ),
    ("OutputAPI", "API", API),
];

const SMOKE_ALARM: &[Entry] = &[
    ("Confirm", "Ca", "Confirms the alarm."),
    (
        "Mute",
        "Cs",
        "Confirms the alarm signals: OutSilent and OutHorn go off, the alarms stay.",
    ),
    (
        "InputAlarm",
        "S",
        "Alarm input for an external smoke detector.",
    ),
    (
        "InputAlarmW",
        "W",
        "Alarm input for an external water detector.",
    ),
    (
        "InputAlarmS",
        "F",
        "Input for an arc-fault circuit interrupter (AFCI).",
    ),
    ("InputTemp", "T", "Input for external temperature sensors."),
    ("AlarmDelay", "Mad", "Main alarm delay after the pre-alarm."),
    (
        "MaxTemp",
        "Maxϑ",
        "Maximum temperature: T at or above it raises the alarm.",
    ),
    (
        "MaxDuration",
        "MaxA",
        "Maximum alarm duration, then the main alarm is confirmed; 0 = no limit.",
    ),
    ("Remanence", "Rem", REM),
    (
        "Autoconfirm",
        "Pac",
        "Pre-alarm confirmation: 1 confirms the pre-alarm at MaxDuration too.",
    ),
    (
        "Servicemode",
        "Sm",
        "Service mode: suppresses the alarm, only OutAlarmTest fires; 1 always, above 1 for that time.",
    ),
    ("OutAlarm1", "Pa", "Pre-alarm."),
    ("OutAlarm2", "Ma", "Main alarm."),
    ("OutSilent", "Pas", "Pre-alarm signal."),
    ("OutHorn", "Mas", "Main alarm signal."),
    ("OutNumAlarms", "N", "Number of active sensors."),
    ("OutAlarmTest", "At", "Alarm test."),
    ("OutText", "Ca", "Cause of the last alarm."),
    ("OutTime", "Ta", "Date and time of the last alarm."),
    ("OutputAPI", "API", API),
];

const TPF_CONTROLLER: &[Entry] = &[
    ("inpres", "P", "Presence: activates the display."),
    (
        "indnd",
        "DnD",
        "Do not disturb: display and backlight stay off when idle.",
    ),
    (
        "inlbt",
        "LbT",
        "Light by touch: the first touch only wakes the display.",
    ),
    (
        "inroomlight",
        "L",
        "Lighting active: the room is lit artificially.",
    ),
    ("inbrightness", "Br", "Current room brightness."),
    (
        "insetpoint",
        "Set",
        "Sets the display brightness until presence or light changes.",
    ),
    ("inoff", "Off", "Off: locks the block."),
    (
        "indisplay",
        "Don",
        "Display on, at the brightness outsetpointdisplay.",
    ),
    ("inbacklight", "Bl", "Backlight on."),
    ("inText", "Txt", "Custom display text."),
    (
        "maxbrightness",
        "Brt",
        "Brightness threshold above which the daylight settings apply.",
    ),
    (
        "parsetpoint1",
        "BrDP",
        "Brightness when dark, with presence.",
    ),
    (
        "parsetpoint2",
        "BrDnP",
        "Brightness when dark, without presence.",
    ),
    (
        "parsetpoint3",
        "BrLP",
        "Brightness with artificial light below maxbrightness, with presence.",
    ),
    (
        "parsetpoint4",
        "BrLnP",
        "Brightness with artificial light below maxbrightness, without presence.",
    ),
    (
        "parsetpoint5",
        "BrBP",
        "Brightness when the room is above maxbrightness, with presence.",
    ),
    (
        "parsetpoint6",
        "BrBnP",
        "Brightness when the room is above maxbrightness, without presence.",
    ),
    (
        "parsetpointFB",
        "BrDef",
        "Default brightness, used when the calculated one is 0.",
    ),
    (
        "outsetpoint",
        "CBrB",
        "Current backlight brightness for connected devices.",
    ),
    (
        "outsetpointdisplay",
        "BrD",
        "Brightness of the display and status LEDs.",
    ),
    ("outpresence", "P", "Presence is active."),
    ("outroomlight", "L", "Lighting is active."),
    (
        "outdaylight",
        "B",
        "Bright: on while the room is above the brightness threshold.",
    ),
    ("outbrightness", "Br", "Current room brightness."),
    ("OutputAPI", "API", API),
];

const NFC_CODE_TOUCH: &[Entry] = &[
    ("Lr", "Lr", "Turns the status LEDs red."),
    ("Lg", "Lg", "Turns the status LEDs green."),
    ("Lb", "Lb", "Turns the status LEDs blue."),
    ("Lw", "Lw", "Turns the status LEDs white."),
    (
        "Au",
        "Au",
        "Authentication: 0 two-factor, 1 code or NFC, 2 NFC, 3 code, 4 OCPP or NFC.",
    ),
    (
        "La",
        "Blan",
        "Turns the button light on at night (Gen. 1 devices).",
    ),
    (
        "Lon",
        "Bl",
        "Turns the button light on permanently (not on battery devices).",
    ),
    (
        "Bg",
        "Bbl",
        "Turns the bell button's green light on (not on battery devices).",
    ),
    (
        "Lbr",
        "Bbr",
        "Brightness of the keypad light (not on battery devices).",
    ),
    (
        "PulseTime",
        "Don",
        "On-duration of the outputs Q1–Q6, Qd and Qa.",
    ),
    (
        "Q1-6",
        "O1-6",
        "Output #: on for PulseTime when an authentication for it succeeds.",
    ),
    (
        "TQ",
        "Cla",
        "Last authorization: date, time, user and output.",
    ),
    (
        "TQU",
        "Ula",
        "User of the last authorization: the NFC Code Touch ID, tag or code name.",
    ),
    ("TQU2", "Unla", "User name of the last authorization."),
    ("TQU3", "Uidla", "User ID of the last authorization."),
    ("TQo", "Nlo", "Name or number of the last output."),
    ("TQt", "Tla", "Date and time of the last authorization."),
    ("Qd", "Ad", "Authentication denied: on for PulseTime."),
    ("Qa", "As", "Authentication successful: on for PulseTime."),
    ("Qn", "Nco", "Number of the current output; −1 = denied."),
    ("Be", "Bell", "Doorbell output."),
    (
        "BeSel",
        "Bsel",
        "Doorbell pre-select: a number entered before ringing; −1 = none.",
    ),
    ("OutputAPI", "API", API),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectors::{BUILTIN_TYPES, builtin};

    #[test]
    fn every_entry_names_a_real_port_and_cites_a_page() {
        for t in BUILTIN_TYPES {
            let Some(entries) = entries(t) else { continue };
            assert!(
                crate::blockdoc::kb_page(t).is_some() || *t == "StepSel",
                "{t}: no knowledge-base page"
            );
            let ports = builtin(t).unwrap();
            for (key, abbr, text) in entries {
                assert!(
                    ports.iter().any(|p| matches(key, p.key).is_some()),
                    "{t}.{key} is not a port"
                );
                assert!(text.ends_with('.') && text.len() < 110, "{t}.{key}: {text}");
                assert_eq!(
                    family(key).is_some(),
                    family(abbr).is_some(),
                    "{t}.{key}: {abbr}"
                );
            }
        }
    }

    /// Where the canvas label is known, the entry's abbreviation is that label.
    #[test]
    fn abbreviations_agree_with_canvas_labels() {
        for t in BUILTIN_TYPES {
            let Some(entries) = entries(t) else { continue };
            for spec in builtin(t).unwrap() {
                let Some(label) = crate::port_meta::port_meta(t, spec.key).and_then(|m| m.label)
                else {
                    continue;
                };
                let Some((key, abbr, _)) = entries
                    .iter()
                    .find(|(k, _, _)| matches(k, spec.key).is_some())
                else {
                    continue;
                };
                let abbr = match matches(key, spec.key).unwrap() {
                    Some(n) => format!("{}{n}", family(abbr).unwrap().0),
                    None => abbr.to_string(),
                };
                let label = label.replace('−', "-");
                assert_eq!(abbr, label, "{t}.{}", spec.key);
            }
        }
    }

    #[test]
    fn families_expand() {
        assert_eq!(
            describe("LightController2", "I3").as_deref(),
            Some("Light circuit 3: a pulse switches it, a long click dims it.")
        );
        assert!(describe("LightController2", "AQ18").is_some());
        assert_eq!(describe("LightController2", "AQ19"), None);
        assert_eq!(
            describe("NfcCodeTouch", "Lr").as_deref(),
            Some("Turns the status LEDs red.")
        );
        assert_eq!(describe("PulseGen", "InputEnable"), None);
    }
}
