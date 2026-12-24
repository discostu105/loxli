//! What each builtin block type is for: one line per type, for agents
//! choosing a type (`loxli logic types`, `loxli logic types --search`) and for the LSP
//! hover. Written for Lox Logic, not copied from Loxone's documentation; the
//! knowledge-base page is named where it is documented in this repo
//! (docs/simulator.md), at `https://www.loxone.com/enen/kb/<page>/`.

/// The type's purpose, its main inputs and outputs, in one line.
pub fn summary(ty: &str) -> Option<&'static str> {
    Some(match ty {
        "And" => "Logic AND: Q on while every connected input is on.",
        "Or" => "Logic OR: Q on while any input is on.",
        "Not" => "Logic NOT: Q is the inverse of I.",
        "Equal" => "Comparator: Q on while Input1 equals Input2.",
        "NotEqual" => "Comparator: Q on while Input1 differs from Input2.",
        "Greater" => "Comparator: Q on while Input1 is above Input2 (a threshold, a sensor).",
        "GreaterEqual" => "Comparator: Q on while Input1 is at or above Input2.",
        "Less" => "Comparator: Q on while Input1 is below Input2 (darkness, frost).",
        "LessEqual" => "Comparator: Q on while Input1 is at or below Input2.",
        "Formula" => {
            "Formula: computes AQ from up to four analog inputs (I1–I4) with arithmetic, \
             comparisons and functions."
        }
        "Monoflop" => {
            "Monoflop: a rising edge at InputTrigger switches Q on for Time, a new edge \
             restarts it; Reset ends it."
        }
        "PulseGen" => {
            "Pulse generator: while enabled, Q is on for TimeHigh and off for TimeLow, \
             repeating (blinking, periodic tasks)."
        }
        "AnalogThresholdTrigger" => {
            "Threshold switch: Q switches on when the input reaches On and off when it \
             reaches Off, a hysteresis (heating, humidity)."
        }
        "Memory" => {
            "Memory flag: holds a value other blocks read; AQ is the input while wired, \
             Q on while it is non-zero."
        }
        "PushButton" => {
            "Switch: each pulse at InputTrigger toggles Q (a light on a push-button); \
             On and Off set and reset it."
        }
        "PButtonT" => {
            "Push-button: each pulse switches Q on for a set duration from the latest \
             pulse; with duration 0 Q follows the input."
        }
        "AutoJalousie" => {
            "Automatic shading: drives a blind or awning with up/down buttons, end \
             positions, automatic sun shading (AutoShade), safety (wind, rain), target \
             position."
        }
        "PulseAt" => "Pulse at: Q pulses at a configured point in time, for its duration.",
        "DayTimer" => {
            "Schedule: on/off or an analog value by time of day, per operating mode \
             (weekdays, holidays, user modes); write it with `schedule … end`."
        }
        "LightController2" => {
            "Lighting controller: a room's light circuits with moods, buttons, motion \
             and brightness inputs; moods with `moods … end`."
        }
        "Switch2Button" => {
            "Push switch: Q pulses for its duration on each edge at InputTrigger (Qon \
             on the rising, Qoff on the falling one); On latches Q until Reset."
        }
        "CentralShade" => {
            "Central shading: one command (up, down, shade, safety) to many automatic \
             shading blocks."
        }
        "CentralLight" => {
            "Central lighting: moods, on and off to many lighting controllers at once \
             (all off when leaving)."
        }
        "Code16" => {
            "Program: a PicoC program with 13 analog and 3 text inputs and outputs, for \
             logic the blocks do not cover."
        }
        "OnPulseDelay" => {
            "Switch-on pulse delay: a rising edge at InputTrigger yields a pulse of \
             length Time after Delay."
        }
        "OffDelay" => {
            "Switch-off delay: Q on with the input, off Time after the input went off \
             (light after motion, run-on)."
        }
        "OnDelay" => {
            "Switch-on delay: Q on once the input has been on for Time without a break \
             (door open too long, CO2 high for minutes)."
        }
        "StairwayLS" => {
            "Stairwell light switch: each pulse switches on for a set time, with a \
             warning before it switches off."
        }
        "EdgeDetection" => {
            "Edge detection: pulses at every change of the input, on its rising and on \
             its falling edge."
        }
        "AnalogMultiplexer2" => "Analog multiplexer: AQ is Input1 or Input2, chosen by Select.",
        "SRFlipFlop" => {
            "SR flip-flop: S (InputS) sets Q, R (InputR) resets it, a pulse at the \
             toggle input toggles; S wins (latching alarms, hysteresis)."
        }
        "State" => {
            "Status: up to eight inputs map to a status text (TQ) and value (AQ) for \
             the app."
        }
        "StateV" => {
            "Virtual status: shows the value at I in the app, with statistics if \
             enabled."
        }
        "WipingRelay" => {
            "Wiping relay: a rising edge at InputTrigger switches Q on for TimeOn, a new \
             edge restarts it."
        }
        "Mult" => "Multiply: AQ is Input1 times Input2.",
        "Add" => "Add: AQ is Input1 plus Input2.",
        "Sub" => "Subtract: AQ is Input1 minus Input2.",
        "Div" => "Divide: AQ is Input1 divided by Input2.",
        "Avg" => {
            "Moving average: AQ averages the last Max readings of Input, one taken \
             every Time; Reset passes Input through."
        }
        "Int" => {
            "Integer: AQ is Input rounded down (Mode 0) or rounded to the nearest \
             whole number (Mode 1)."
        }
        "UpDownCounter" => {
            "Up-down counter: each pulse at Trigger counts AQ up, or down while \
             InputDir is on; Q switches at OnValue and OffValue."
        }
        "HourCounter" => {
            "Runtime counter: counts the time InputEnable is on (AQ), with a \
             maintenance interval and its remaining time."
        }
        "Counter" => {
            "Up counter: each pulse at Trigger counts AQ up; Q is on when AQ reaches \
             EndValue; Reset clears it."
        }
        "PulseBy" => {
            "Pulse by text: Pulse pulses for Time when the text at Text matches one \
             of the block's search patterns."
        }
        "AMemory" => {
            "Analog memory: a rising edge at Trigger stores Input in AQ and holds it; \
             Reset sets AQ to 0."
        }
        "Xor" => "Exclusive or: Q is on when exactly one of I1 and I2 is on.",
        "Add4" => "Add up to four values: AQ is the sum of Input1 to Input4.",
        "Average" => "Average: AQ is the average of the values at Input1 to Input4.",
        "Minmax" => {
            "Lowest and highest: AQmin and AQmax are the lowest and highest of the values at Input1 to Input4."
        }
        "TimeMinmax" => {
            "Lowest and highest since the last reset: AQmin and AQmax follow the extremes of Input until Reset."
        }
        "OnOffDelay" => {
            "Switch-on and switch-off delay: Q follows InputTrigger, on after TimeOn and off after TimeOff."
        }
        "AnalogScaler" => {
            "Scaler: maps Input linearly so that Src1 gives Dst1 and Src2 gives Dst2."
        }
        "AnalogStepper" => {
            "Stepper: each pulse at Trigger moves AQ by Step, up or down by Dir, up to Max."
        }
        "LongClick" => {
            "Long click: a button with up to four functions; Q1 to Q4 pulse by how long InputTrigger was held."
        }
        "MultiClick" => {
            "Multi-click: Q1 to Q4 pulse for a single, double, triple or quadruple click at InputTrigger."
        }
        "Heatcurve" => {
            "Heating curve: AQ is the flow temperature for the room target at Input and the outdoor temperature at Outer."
        }
        "Radio" => {
            "Radio buttons: one of eight outputs is on at a time; AQ is its number. Names show in the app."
        }
        "Radio2" => {
            "Radio buttons with 16 outputs: one is on at a time; AQ is its number. Names show in the app."
        }
        "PushDimmer" => {
            "Dimmer: a click switches AQ on or off, a long click dims it between Min and Max."
        }
        "AlarmClock" => {
            "Alarm clock: Buzzer sounds at the alarm times set in the app until it is confirmed or snoozed."
        }
        "Door" => {
            "Garage door or gate: opens, stops and closes a door by buttons or the app and knows its position."
        }
        "WindowsMonitor" => {
            "Doors and windows: counts and names the open, tilted and unlocked ones among the connected sensors."
        }
        "JoinWindowSensor" => {
            "Window contacts combined: up to three contacts of one window become one position."
        }
        "PresenceDetector" => {
            "Presence in a room: on while a sensor or an input reports someone, and for the extend time after that."
        }
        "AcControl" => {
            "Air conditioner: sets the power, mode, fan speed, air direction and target temperature of an AC unit."
        }
        "Ventilation" => {
            "Room ventilation: sets the fan speed by presence, humidity, CO2 and temperature."
        }
        "PVProductionForecast" => {
            "Solar forecast: the power and energy a PV system can produce, from the weather service."
        }
        "MeterPUni" => {
            "Pulse meter: counts the pulses of a meter into power, a reading and period totals."
        }
        "MeterPBi" => {
            "Pulse meter, bidirectional: consumption and delivery from two pulse inputs, with period totals."
        }
        "MeterPSt" => {
            "Pulse meter, storage: discharge and charge of a battery from two pulse inputs, with period totals."
        }
        "StatusMonitor" => {
            "Status monitor: shows the state of several objects and counts them per state."
        }
        "LoadShed" => "Load manager: locks loads by priority when the power exceeds MaxPower.",
        "EnergyManager2" => {
            "Energy manager: switches loads on by priority while there is surplus power."
        }
        "SpotOpt" => "Spot price optimizer: turns Active on in the cheapest hours of the period.",
        "MailGen" => "Mail generator: sends an email on a rising edge of Trigger.",
        "CallGen" => {
            "Call generator: calls a phone number on a rising edge of Trigger and speaks a message (Caller Service)."
        }
        "AMinmax" => "Limits a value to the range from Min to Max.",
        "AnalogMultiplexer" => "Multiplexer: passes on one of four values, picked by Select.",
        "AnalogComparator" => {
            "Comparator: on when two values differ by more than OnValue, off again below OffValue."
        }
        "AnalogDiffTrigger" => {
            "Threshold switch whose second threshold is a difference: positive makes a window, negative a hysteresis."
        }
        "AnalogWatchdog" => "Watches a value: on when it leaves the range between two thresholds.",
        "PWM" => "Pulse width modulation: turns a value from 0 to 10 into on and off times.",
        "Validator" => {
            "Passes on a value only while it is valid: within Min and Max, and not stuck."
        }
        "PushButton2" => "Switch with one input for on and one for off.",
        "PushButtonSel" => {
            "Value switch with one button: each pulse raises the value by a step, then it starts again at Min."
        }
        "PushButton2Sel" => "Value switch with two buttons: raises and lowers a value by a step.",
        "StepSel" => "Step selector: picks one of up to 16 steps by button, value or app.",
        "MultiFuncSW" => {
            "Comfort switch: a short click switches on for a set time, a long click permanently."
        }
        "PI" => "PI controller: moves its output until the measured value reaches the setpoint.",
        "PID" => "PID controller: moves its output until the measured value reaches the setpoint.",
        "Ramp" => "Ramp: moves a value in small steps to one of two targets.",
        "DewPoint" => "Dew point from temperature and relative humidity.",
        "BinDecoder" => "Splits a number into its 32 bits.",
        "BinEncoder" => "Combines 32 bits into a number.",
        "Shift" => "Shift register: each pulse stores Data and shifts the stored bits.",
        "Sequencer" => "Sequencer: each pulse switches to the next of up to eight outputs.",
        "FlipFlop" => "Flip-flop: Set switches on, Reset switches off and wins.",
        "RSFlipFlop" => "Flip-flop with toggle: Set switches on, Reset off, and Reset wins.",
        "Mod" => "Modulo: the remainder of In1 divided by In2, as an integer and with decimals.",
        "RandomGen" => "Random switch: switches its output on and off after random times.",
        "Rand" => "Random number: each pulse gives a new number between Min and Max.",
        "RetOnDelay" => "Switch-on delay that keeps its output on until a reset.",
        "TextGenerator" => {
            "Builds up to five texts from values, for example for a display or a notification."
        }
        "RoofWindow" => {
            "Window: opens and closes a motorized window or skylight, with weather protection and position."
        }
        "Wallbox" => {
            "Wallbox: allows charging, limits the power by charging mode and counts the energy per session."
        }
        "WBEM" => {
            "Wallbox manager: shares the available power among several wallboxes \
             (`<manager>.wallboxes = (…)`)."
        }
        "ToiletFan" => {
            "Toilet fan: starts after a delay when the room is used and runs on afterwards."
        }
        "MailBox" => "Mail and parcel box: shows whether mail or a package is waiting.",
        "Ping" => "Ping: on while a device in the network answers.",
        "AlarmChain" => "Alarm chain: alerts one person after the other until somebody confirms.",
        "EdgeWipingRelay" => {
            "Pulse train: a rising edge gives a set number of pulses, even when the trigger ends."
        }
        "Leaf" => "Leaf ventilation: drives a Loxone Leaf by humidity, CO2 and presence.",
        "Wind" => "Wind gauge: wind speed from the pulses of an anemometer, with an alarm.",
        "Heatmixer" => "Mixing valve: moves a valve until the flow has its target temperature.",
        "Heatmixer2" => {
            "Flow temperature: calculates it from the outdoor temperature and the demand of the rooms."
        }
        "CentralAlarm" => "Central burglar alarm: arms and disarms several burglar alarms at once.",
        "CentralGate" => "Central garage and gate: opens and closes several gates at once.",
        "CentralPresence" => "Central presence: on while anybody is in one of the rooms.",
        "CentralRoofwindow" => "Central window: opens and closes several window blocks at once.",
        "HvacAC" => {
            "Central AC: switches the outdoor unit of several AC blocks between heating and cooling."
        }
        "VirtualIn" => {
            "Virtual input: a switch, button or value in the app or set over the API; \
             Q is its value."
        }
        "HeatIRoomController2" => {
            "Intelligent room controller: a room's heating and cooling by temperature, \
             comfort and eco setpoints, presence and schedule."
        }
        "Irrigation" => {
            "Irrigation: waters up to eight zones in turn for their durations; rain \
             stops it."
        }
        "Alarm" => {
            "Burglar alarm: arming, motion and contact inputs, delays, alarm levels \
             and outputs (siren, light)."
        }
        "SmokeAlarm" => {
            "Fire and water alarm: smoke, heat and water sensors raise an alarm with \
             acoustic and visual outputs."
        }
        "EFM" => {
            "Energy flow monitor: grid, production, storage and consumption of a \
             house, from the meters in its tree (`<monitor>.meters = (…)`)."
        }
        "TpfController" => {
            "Touch Pure Flex controller: presence, do-not-disturb, setpoints, \
             brightness and the display of a Touch Pure Flex."
        }
        "NfcCodeTouch" => {
            "NFC Code Touch: access by code or NFC tag per user and schedule; outputs \
             open the door and ring the bell."
        }
        "Intercom" => {
            "Intercom: doorbell, call and door-opener outputs of an intercom with \
             camera."
        }
        "MeterDig" => {
            "Fixed value meter: while A is on, power is the rating Ppwr and the meter \
             reading counts its on-time, with day, week, month and year totals."
        }
        "MeterAbsUni" => {
            "Meter, absolute reading: power and a meter reading in one direction \
             (consumption), with period totals."
        }
        "MeterAbsBi" => {
            "Meter, bidirectional: power and two meter readings (consumption and \
             feed-in), with period totals."
        }
        "MeterAbsSt" => {
            "Meter, storage: charge and discharge readings and the state of charge of \
             a battery, with period totals."
        }
        "VirtualHttpIn" => {
            "Virtual HTTP input: polls a URL; its commands (VirtualHttpInCmd) read \
             values from the response."
        }
        "VirtualHttpInCmd" => {
            "Virtual HTTP input command: one value parsed from the response of its \
             VirtualHttpIn."
        }
        "VirtualUdpIn" => {
            "Virtual UDP input: receives UDP packets on a port; its commands \
             (VirtualUdpInCmd) read values from them."
        }
        "VirtualUdpInCmd" => {
            "Virtual UDP input command: one value parsed from its VirtualUdpIn's packets."
        }
        "VirtualTextIn" => {
            "Virtual text input: a text set in the app or over the API (TQ). `Def:` sets its first \
             value; a later change of it does not reach the Miniserver."
        }
        "VirtualOut" => {
            "Virtual output: the address of a device spoken to over HTTP or UDP; its \
             commands (VirtualOutCmd) send to it."
        }
        "VirtualOutCmd" => {
            "Virtual output command: sends CmdOn when I switches on and CmdOff when it \
             switches off, to its VirtualOut."
        }
        "ModbusServer" => {
            "Modbus server: a Modbus TCP device at an address; its devices hang in it."
        }
        "ModbusDev" => {
            "Modbus device: a unit address on a Modbus server; its sensors and actuators hang in it."
        }
        "ModbusASensor" => "Modbus analog sensor: reads a register of its Modbus device.",
        "ModbusSensor" => {
            "Modbus digital sensor: reads a coil or register bit of its Modbus device."
        }
        "ModbusAActor" => {
            "Modbus analog actuator: writes its input to a register of its Modbus device."
        }
        "Mode" => {
            "Operating mode: Q on while the mode is active; schedules name modes by \
             title. A `Mode(\"…\")` declaration creates a user-defined one."
        }
        "Constant" => {
            "Constant: always gives the same value, a number or on/off. For an input that \
             ignores a value and needs a wire."
        }
        "Notification" => {
            "Push notification: what an `OutputRefLM` sends to phones; a `recipients` set \
             says whose."
        }
        "Tracker" => {
            "Tracker: a list of the latest messages in the app; an `OutputRefLM` adds to it."
        }
        "Mailer" => {
            "Mailer: the recipient and subject of the mail an `OutputRefLM` sends. A new one \
             is a LOXONE Cloud Mailer, which must be registered in Loxone Config."
        }
        "Logger" => "Logger: a log file on the Miniserver an `OutputRefLM` writes to.",
        "CSysM" => {
            "System message: an entry of the project's own in the Miniserver's message center, \
             sent by an `OutputRefLM`."
        }
        _ => return None,
    })
}

/// The knowledge-base page of a type, where this repo documents it.
///
/// Greater and Less have no page: the KB lists Equal, Unequal, Greater or
/// Equal and Less or Equal, and its `comparator` page is a block with an
/// on and an off value.
pub fn kb_page(ty: &str) -> Option<&'static str> {
    Some(match ty {
        "And" => "and",
        "Or" => "or",
        "Not" => "not",
        "Equal" => "equal",
        "NotEqual" => "unequal",
        "GreaterEqual" => "greater-or-equal",
        "LessEqual" => "less-or-equal",
        "Formula" => "formula",
        "Memory" => "memory-flags",
        "Monoflop" => "monoflop",
        "PulseGen" => "pulse-generator",
        "OnDelay" => "switch-on-delay",
        "OffDelay" => "switch-off-delay",
        "OnPulseDelay" => "delayed-pulse",
        "StairwayLS" => "stairwell-light-switch",
        "PushButton" => "switch",
        "PButtonT" => "push-button",
        "Switch2Button" => "push-switch",
        "SRFlipFlop" => "flipflop-sr",
        "EdgeDetection" => "edge-detection",
        "AnalogThresholdTrigger" => "threshold-switch",
        "AnalogMultiplexer2" => "analogue-multiplexer-2-way",
        "DayTimer" => "timerscheduler",
        "PulseAt" => "pulse-at",
        "State" => "status",
        "StateV" => "virtual-status",
        "WipingRelay" => "wiping-relay",
        "Mult" => "multiply",
        "Add" => "add-2-way",
        "Sub" => "subtract",
        "Div" => "divide",
        "Avg" => "moving-average",
        "Int" => "integer",
        "UpDownCounter" => "up-down-counter",
        "HourCounter" => "maintenance-counter",
        "Counter" => "counter",
        "PulseBy" => "pulse-by",
        "AMemory" => "analogue-memory",
        "Xor" => "exclusive-or",
        "Add4" => "add-4-way",
        "Average" => "average",
        "Minmax" => "minmax",
        "TimeMinmax" => "minmax-since-reset",
        "OnOffDelay" => "switch-on-and-off-delay",
        "AnalogScaler" => "scaler",
        "AnalogStepper" => "stepper",
        "LongClick" => "long-click",
        "MultiClick" => "multiclick",
        "Heatcurve" => "heating-curve",
        "Radio" => "radio-buttons",
        "Radio2" => "radio-buttons-16x",
        "PushDimmer" => "dimmer",
        "AlarmClock" => "alarm-clock",
        "Door" => "garagegate",
        "WindowsMonitor" => "door-window-monitor",
        "JoinWindowSensor" => "combined-window-contact",
        "PresenceDetector" => "presence",
        "AcControl" => "ac-control",
        "Ventilation" => "ventilation",
        "PVProductionForecast" => "pv-production-forecast",
        "MeterPUni" => "pulse-meter",
        "MeterPBi" => "pulse-meter-bidirectional",
        "MeterPSt" => "pulse-meter-storage",
        "StatusMonitor" => "status-monitor",
        "LoadShed" => "load-manager",
        "EnergyManager2" => "energy-manager-2",
        "SpotOpt" => "spot-price-optimizer",
        "MailGen" => "mail-generator",
        "CallGen" => "call-generator",
        "AMinmax" => "analogue-min-max-limiter",
        "AnalogMultiplexer" => "analogue-multiplexer-4-way",
        "AnalogComparator" => "comparator",
        "AnalogDiffTrigger" => "differential-threshold-switch",
        "AnalogWatchdog" => "analogue-watchdog",
        "PWM" => "pulse-width-modulation",
        "Validator" => "value-validator",
        "PushButton2" => "selection-switch-onoff",
        "PushButtonSel" => "selection-switch-plus",
        "PushButton2Sel" => "selection-switch-plus-minus",
        "MultiFuncSW" => "multifunction-switch",
        "PI" => "pi-controller",
        "PID" => "pid-controller",
        "Ramp" => "ramp-controller",
        "DewPoint" => "dewpoint-calculator",
        "BinDecoder" => "binary-decoder",
        "BinEncoder" => "binary-encoder",
        "Shift" => "shift-register",
        "Sequencer" => "sequencer",
        "FlipFlop" => "flipflop",
        "RSFlipFlop" => "flipflop-rs",
        "Mod" => "modulo",
        "RandomGen" => "random-controller",
        "Rand" => "random-number-generator",
        "RetOnDelay" => "saving-switch-on-delay",
        "TextGenerator" => "text-generator",
        "Wallbox" => "wallbox-block",
        "WBEM" => "wallbox-manager",
        "ToiletFan" => "toilet-ventilation-controller",
        "MailBox" => "mail-and-parcel-box",
        "Ping" => "ping-function-block",
        "AlarmChain" => "alarm-chain",
        "EdgeWipingRelay" => "edge-triggered-wiping-relay",
        "Leaf" => "leaf-ventilation",
        "Wind" => "wind-gauge",
        "Heatmixer" => "mixing-valve-controller",
        "CentralRoofwindow" => "window-central",
        "HvacAC" => "ac-central-controller",
        "Code16" => "custom-script-programming",
        "AutoJalousie" => "automatic-blinds",
        "CentralShade" => "shading-overview",
        "LightController2" => "lighting-controller",
        "CentralLight" => "lighting-overview",
        "HeatIRoomController2" => "intelligent-room-controller",
        "Irrigation" => "irrigation",
        "Alarm" => "burglar-alarm",
        "SmokeAlarm" => "fire-water-alarm",
        "EFM" => "energy-flow-monitor",
        "TpfController" => "touch-pure-flex-controller",
        "NfcCodeTouch" => "authentication-nfc-code-touch",
        "Intercom" => "intercom-2",
        "MeterDig" => "fixed-value-meter",
        "MeterAbsUni" => "meter",
        "MeterAbsBi" => "meter-bidirectional",
        "MeterAbsSt" => "meter-storage",
        _ => return None,
    })
}

/// The knowledge-base URL of a type, where known.
pub fn kb_url(ty: &str) -> Option<String> {
    kb_page(ty).map(|p| format!("https://www.loxone.com/enen/kb/{p}/"))
}

/// The builtin types whose name or summary contains `query`, ignoring case.
pub fn search(query: &str) -> Vec<&'static str> {
    let q = query.to_lowercase();
    crate::connectors::BUILTIN_TYPES
        .iter()
        .copied()
        .filter(|t| {
            t.to_lowercase().contains(&q)
                || summary(t).is_some_and(|s| s.to_lowercase().contains(&q))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_type_is_described() {
        for t in crate::connectors::BUILTIN_TYPES {
            let s = summary(t).unwrap_or_else(|| panic!("{t} has no summary"));
            assert!(s.ends_with('.') && s.len() < 200, "{t}: {s}");
        }
    }

    #[test]
    fn search_finds_by_purpose() {
        assert!(search("hysteresis").contains(&"AnalogThresholdTrigger"));
        assert!(search("run-on").contains(&"OffDelay"));
        assert_eq!(search("monoflop"), ["Monoflop"]);
        assert_eq!(
            kb_url("OnDelay").as_deref(),
            Some("https://www.loxone.com/enen/kb/switch-on-delay/")
        );
        assert_eq!(kb_page("Greater"), None);
        assert_eq!(kb_page("Less"), None);
    }
}
