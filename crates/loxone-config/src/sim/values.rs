//! Models of the control and value batch: limits, comparisons, bits, the
//! dew point, and the flip-flops and switches around them. Each is written
//! from its KB page, named at the variant. What a page leaves open is
//! refused, as everywhere in [`super::model`].

use super::model::{EPS, Edge, Io};

#[derive(Debug, Clone)]
pub enum ValueBlock {
    /// `AMinmax`, *Analogue Limiter* (kb/analogue-min-max-limiter).
    Limit,
    /// `AnalogMultiplexer` (kb/analogue-multiplexer-4-way).
    Multiplexer,
    /// `AnalogComparator` (kb/comparator).
    Comparator { q: bool },
    /// `AnalogDiffTrigger` (kb/differential-threshold-switch).
    DiffTrigger { q: bool },
    /// `AnalogWatchdog`, *Analogue Value Monitor* (kb/analogue-watchdog).
    Watchdog,
    /// `Mod` (kb/modulo).
    Modulo,
    /// `BinDecoder` (kb/binary-decoder).
    Decoder,
    /// `BinEncoder` (kb/binary-encoder).
    Encoder,
    /// `DewPoint` (kb/dewpoint-calculator).
    DewPoint,
    /// `FlipFlop` (kb/flipflop) and `RSFlipFlop` (kb/flipflop-rs), which
    /// adds the toggle input.
    FlipFlop {
        toggles: bool,
        q: bool,
        s: Edge,
        tg: Edge,
    },
    /// `PushButton2`, *Switch (On/Off)* (kb/selection-switch-onoff).
    OnOff { q: bool, on: Edge, off: Edge },
    /// `RetOnDelay`, *Saving Switch-On Delay* (kb/saving-switch-on-delay).
    SavingDelay {
        q: bool,
        tr: Edge,
        since: Option<f64>,
    },
}

const BIT_INPUTS: &[&str] = &[
    "Input1", "Input2", "Input3", "Input4", "Input5", "Input6", "Input7", "Input8", "Input9",
    "Input10", "Input11", "Input12", "Input13", "Input14", "Input15", "Input16", "Input17",
    "Input18", "Input19", "Input20", "Input21", "Input22", "Input23", "Input24", "Input25",
    "Input26", "Input27", "Input28", "Input29", "Input30", "Input31", "Input32",
];

const BIT_OUTPUTS: &[&str] = &[
    "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7", "Q8", "Q9", "Q10", "Q11", "Q12", "Q13", "Q14", "Q15",
    "Q16", "Q17", "Q18", "Q19", "Q20", "Q21", "Q22", "Q23", "Q24", "Q25", "Q26", "Q27", "Q28",
    "Q29", "Q30", "Q31", "Q32",
];

impl ValueBlock {
    /// The model of `block_type`, if it is one of this module's.
    pub fn new(block_type: &str) -> Option<ValueBlock> {
        let flip_flop = |toggles| ValueBlock::FlipFlop {
            toggles,
            q: false,
            s: Edge::default(),
            tg: Edge::default(),
        };
        Some(match block_type {
            "AMinmax" => ValueBlock::Limit,
            "AnalogMultiplexer" => ValueBlock::Multiplexer,
            "AnalogComparator" => ValueBlock::Comparator { q: false },
            "AnalogDiffTrigger" => ValueBlock::DiffTrigger { q: false },
            "AnalogWatchdog" => ValueBlock::Watchdog,
            "Mod" => ValueBlock::Modulo,
            "BinDecoder" => ValueBlock::Decoder,
            "BinEncoder" => ValueBlock::Encoder,
            "DewPoint" => ValueBlock::DewPoint,
            "FlipFlop" => flip_flop(false),
            "RSFlipFlop" => flip_flop(true),
            "PushButton2" => ValueBlock::OnOff {
                q: false,
                on: Edge::default(),
                off: Edge::default(),
            },
            "RetOnDelay" => ValueBlock::SavingDelay {
                q: false,
                tr: Edge::default(),
                since: None,
            },
            _ => return None,
        })
    }

    pub fn reads(&self) -> &'static [&'static str] {
        match self {
            ValueBlock::Limit => &["Input", "Min", "Max"],
            ValueBlock::Multiplexer => &[
                "Select",
                "InputDisable",
                "Input1",
                "Input2",
                "Input3",
                "Input4",
            ],
            ValueBlock::Comparator { .. } => &["Input1", "Input2", "On", "Off"],
            ValueBlock::DiffTrigger { .. } => &["Input", "On", "Delta"],
            ValueBlock::Watchdog => &["Input", "InputDisable", "Threshold", "Threshold2"],
            ValueBlock::Modulo => &["Input1", "Input2"],
            ValueBlock::Decoder => &["Input"],
            ValueBlock::Encoder => BIT_INPUTS,
            ValueBlock::DewPoint => &["Temp", "Humid", "Baro", "Off"],
            ValueBlock::FlipFlop { toggles: false, .. } => &["InputS", "InputR"],
            ValueBlock::FlipFlop { toggles: true, .. } => &["InputS", "InputR", "InputTrigger"],
            ValueBlock::OnOff { .. } => {
                &["InputTriggerOn", "InputTriggerOff", "Reset", "InputDisable"]
            }
            ValueBlock::SavingDelay { .. } => &["InputTrigger", "Reset", "Time"],
        }
    }

    pub fn writes(&self) -> &'static [&'static str] {
        match self {
            ValueBlock::Limit | ValueBlock::Multiplexer => &["AQ"],
            ValueBlock::DiffTrigger { .. } => &["Q", "Qon", "Qoff"],
            ValueBlock::Modulo => &["AQ", "AQ2"],
            ValueBlock::Decoder => BIT_OUTPUTS,
            ValueBlock::Encoder => &["Value"],
            ValueBlock::DewPoint => &["DewP"],
            ValueBlock::Comparator { .. }
            | ValueBlock::Watchdog
            | ValueBlock::FlipFlop { .. }
            | ValueBlock::OnOff { .. }
            | ValueBlock::SavingDelay { .. } => &["Q"],
        }
    }

    pub fn step(&mut self, io: &mut Io) -> Result<(), String> {
        match self {
            ValueBlock::Limit => {
                let (v, min, max) = (io.i(0).v, io.i(1).v, io.i(2).v);
                if min > max {
                    return Err(format!("Min {min} is above Max {max}"));
                }
                io.set("AQ", v.clamp(min, max));
            }
            // Sel 0 puts out 0, 1 to 4 that value; Off resets and dominates.
            ValueBlock::Multiplexer => {
                let sel = io.i(0).v;
                let v = match sel {
                    _ if io.i(1).on() => 0.0,
                    0.0 => 0.0,
                    s if (1.0..=4.0).contains(&s) && s.fract() == 0.0 => io.i(1 + s as usize).v,
                    s => return Err(format!("Sel {s} is undocumented (0 to 4)")),
                };
                io.set("AQ", v);
            }
            // On when V1 − V2 exceeds Von, off when it falls below Voff. The
            // page does not say whether the sign of the difference counts.
            ValueBlock::Comparator { q } => {
                let (diff, on, off) = (io.i(0).v - io.i(1).v, io.i(2).v, io.i(3).v);
                if diff < 0.0 {
                    return Err("whether a negative difference counts is undocumented".into());
                }
                if off > on {
                    return Err(format!("Voff {off} above Von {on} is undocumented"));
                }
                if diff > on {
                    *q = true;
                } else if diff < off {
                    *q = false;
                }
                io.set_bool("Q", *q);
            }
            // A positive D makes a window: on between T and T+D. A negative
            // one a hysteresis: on above T, off below T−|D|.
            ValueBlock::DiffTrigger { q } => {
                let (v, t, d) = (io.i(0).v, io.i(1).v, io.i(2).v);
                let was = *q;
                if d > 0.0 {
                    if v == t || v == t + d {
                        return Err(format!("a value on the edge of the window ({v})"));
                    }
                    *q = v > t && v < t + d;
                } else if d < 0.0 {
                    if v > t {
                        *q = true;
                    } else if v < t + d {
                        *q = false;
                    }
                } else {
                    return Err("a difference of 0 is undocumented".into());
                }
                let q = *q;
                io.set_bool("Q", q);
                io.set_bool("Qon", q && !was);
                io.set_bool("Qoff", was && !q);
            }
            // On while V is outside the range TL to TU; Off resets.
            ValueBlock::Watchdog => {
                let (v, tu, tl) = (io.i(0).v, io.i(2).v, io.i(3).v);
                if tl > tu {
                    return Err(format!("the lower threshold {tl} is above the upper {tu}"));
                }
                let outside = v > tu || v < tl;
                io.set_bool("Q", outside && !io.i(1).on());
            }
            // "13 mod 5 = 3", "13.3 mod 5.2 = 2.9". How Int treats decimals
            // and either output a negative value is not said.
            ValueBlock::Modulo => {
                let (a, b) = (io.i(0).v, io.i(1).v);
                if a < 0.0 || b <= 0.0 {
                    return Err(format!("{a} mod {b} is undocumented"));
                }
                // 0.3 mod 0.1 is 0, but 0.09999999999999998 in binary.
                if b - a % b < EPS {
                    return Err(format!("how {a} mod {b} is rounded is undocumented"));
                }
                io.set("AQ2", a % b);
                if a.fract() == 0.0 && b.fract() == 0.0 {
                    io.set("AQ", a % b);
                } else {
                    io.refuse(
                        "AQ",
                        format!("the integer result of {a} mod {b} is undocumented"),
                    );
                }
            }
            ValueBlock::Decoder => {
                let v = io.i(0).v;
                if v < 0.0 || v > f64::from(u32::MAX) || v.fract() != 0.0 {
                    return Err(format!("{v} is no whole number from 0 to {}", u32::MAX));
                }
                let bits = v as u32;
                for (k, key) in BIT_OUTPUTS.iter().enumerate() {
                    io.set_bool(key, bits >> k & 1 == 1);
                }
            }
            ValueBlock::Encoder => {
                let bits = (0..32).fold(0u32, |n, k| n | u32::from(io.i(k).on()) << k);
                io.set("Value", f64::from(bits));
            }
            // The Magnus formula of the page, with its two sets of
            // constants, for −65 to 60 °C and 1 to 100 %.
            ValueBlock::DewPoint => {
                let (t, h) = (io.i(0).v, io.i(1).v);
                if io.i(2).connected || io.i(2).is_fixed() {
                    return Err("how the air pressure counts is undocumented".into());
                }
                if !(-65.0..=60.0).contains(&t) || !(1.0..=100.0).contains(&h) {
                    return Err(format!("{t} °C at {h} % is outside the documented range"));
                }
                let (k2, k3) = match t {
                    t if t > 0.0 => (17.62, 243.12),
                    t if t < 0.0 => (22.46, 272.62),
                    _ => return Err("which constants apply at 0 °C is undocumented".into()),
                };
                let ln = (h / 100.0).ln();
                let dew = k3 * ((k2 * t) / (k3 + t) + ln) / ((k2 * k3) / (k3 + t) - ln);
                io.set("DewP", dew + io.i(3).v);
            }
            // A rising edge at S switches on, R switches off and wins; on
            // the RS block a rising edge at Tg toggles.
            ValueBlock::FlipFlop { toggles, q, s, tg } => {
                let set = s.update(io.i(0).on()).0;
                let toggle = *toggles && tg.update(io.i(2).on()).0;
                if io.i(1).on() {
                    *q = false;
                } else if set && toggle {
                    return Err("S and Tg in the same cycle are undocumented".into());
                } else if set {
                    *q = true;
                } else if toggle {
                    *q = !*q;
                }
                io.set_bool("Q", *q);
            }
            // A pulse at Son or Soff switches; Off switches off and
            // dominates; DisPc disables the inputs.
            ValueBlock::OnOff { q, on, off } => {
                let (son, soff) = (on.update(io.i(0).on()).0, off.update(io.i(1).on()).0);
                match (io.i(2).on(), io.i(3).on()) {
                    (true, true) => return Err("Off while DisPc is on is undocumented".into()),
                    (true, false) => *q = false,
                    (false, true) => {}
                    (false, false) if son && soff => {
                        return Err("Son and Soff in the same cycle are undocumented".into());
                    }
                    (false, false) => *q = (*q || son) && !soff,
                }
                io.set_bool("Q", *q);
            }
            // "Following a pulse at the input the output switches ON with a
            // delay until reset."
            ValueBlock::SavingDelay { q, tr, since } => {
                let rising = tr.update(io.i(0).on()).0;
                if io.i(1).on() {
                    *q = false;
                    *since = None;
                } else if !*q {
                    if rising && since.is_some() {
                        return Err("a second pulse during the delay is undocumented".into());
                    }
                    if rising {
                        *since = Some(io.now);
                    }
                    if since.is_some_and(|start| io.now - start + EPS >= io.i(2).v) {
                        *q = true;
                        *since = None;
                    }
                }
                io.set_bool("Q", *q);
            }
        }
        Ok(())
    }
}
