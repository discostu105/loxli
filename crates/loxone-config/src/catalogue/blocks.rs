//! The app entries of the function blocks: per block type the app's control
//! type, the states and the details, as Loxone Config 17.3 writes them.
//!
//! The states are a table ([`BLOCKS`]). The details follow from the block's
//! settings and from which of its connectors are wired. The evidence is
//! oracle sessions 134 and 135: each block saved to a stand-in Miniserver
//! with one thing changed at a time (docs/loxone-format.md, *LoxAPP3.json*).

use super::{Objects, float, history, json_str, locked, value_format, view};
use crate::xml::Element;

mod energy;
mod entrance;

/// A block type and its control in the app.
pub(super) struct Block {
    pub ty: &'static str,
    pub app: &'static str,
    /// Whether the entry has a `defaultIcon`.
    pub icon: bool,
    /// How many special states (`SpStates=`) the block has at block version
    /// 179. A block with another number was written by another release,
    /// whose states have other places.
    pub special: usize,
    /// `name=source`, in the entry's order. A source is a connector's key,
    /// `~key` for the connector's lock (see [`locked`]), `#n` for the n-th
    /// special state, `@` for the block itself.
    states: &'static str,
    /// The states of each node on the top level of the block's tree
    /// (`<root>`): their names, which get the node's number, and one more
    /// special state each.
    node_states: &'static [&'static str],
}

const fn b(
    ty: &'static str,
    app: &'static str,
    icon: bool,
    special: usize,
    states: &'static str,
) -> Block {
    Block {
        ty,
        app,
        icon,
        special,
        states,
        node_states: &[],
    }
}

const TIMED: &str = "jLocked=~Reset deactivationDelay=@ deactivationDelayTotal=TimeHigh";
const VALUE: &str = "jLocked=~Reset min=Min max=Max step=Step value=AQ";
const RADIO: &str = "jLocked=~Reset activeOutput=AQ";
const FAN: &str = "jLocked=~IN_S ventReason=OUT_R speed=OUT_V absenceMax=IN_V_MAX \
    absenceMin=IN_V_MIN presenceMax=IN_V_P_MAX presenceMin=IN_V_P_MIN humidityIndoor=IN_H_I \
    humidityMax=IN_H_MAX airQualityMax=IN_A_MAX airQualityIndoor=IN_A_I stoppedBy=#0 \
    controlInfo=#1 activeTimerProfile=#2 presence=#5 overwriteUntil=#3 mode=#4 \
    temperatureIndoor=#6 temperatureOutdoor=#7 temperatureTarget=#8 temperatureSupport=#9 \
    frostTemp=#10 activeMode=#11 heatExchanger=OUT_HE";

pub(super) const BLOCKS: &[Block] = &[
    b(
        "AcControl",
        "AcControl",
        false,
        7,
        "jLocked=~off status=status mode=mode fan=fan ventMode=airDir targetTemperature=tempTarget \
         temperature=tempCurr pauseTime=parPause silentMode=SilentMode minTemp=minTemp \
         maxTemp=maxTemp operatingModes=#0 fanspeeds=#2 airflows=#1 override=#3 pauseUntil=#4 \
         pauseReason=#5 settings=#6",
    ),
    b(
        "Alarm",
        "Alarm",
        false,
        9,
        "jLocked=~Inactive armed=Q nextLevel=#0 nextLevelDelay=#1 nextLevelDelayTotal=#2 level=#3 \
         startTime=#4 armedAt=#7 nextLevelAt=#8 armedDelay=AQr armedDelayTotal=Delay sensors=@ \
         disabledMove=#5 events=#6",
    ),
    b(
        "AlarmClock",
        "AlarmClock",
        false,
        14,
        "jLocked=~Reset isEnabled=#8 isAlarmActive=Qa confirmationNeeded=#0 entryList=#1 \
         currentEntry=#2 nextEntry=#3 nextEntryMode=#9 ringingTime=#4 ringDuration=#5 \
         prepareDuration=#6 snoozeTime=AQs snoozeDuration=#7 nextEntryTime=#10 deviceState=#11 \
         deviceSettings=#12 wakeAlarmSoundSettings=#13",
    ),
    b(
        "CentralAlarm",
        "CentralAlarm",
        false,
        1,
        "jLocked=~Inactive events=#0",
    ),
    b(
        "CentralGate",
        "CentralGate",
        false,
        1,
        "jLocked=~InputStop events=#0",
    ),
    b(
        "CentralPresence",
        "CentralPresence",
        false,
        0,
        "jLocked=~InputReset",
    ),
    b(
        "CentralRoofwindow",
        "CentralWindow",
        false,
        1,
        "jLocked=~Reset events=#0",
    ),
    b(
        "Door",
        "Gate",
        false,
        2,
        "jLocked=~InputStop position=OutputPos active=OutputActive preventOpen=#0 preventClose=#1",
    ),
    b(
        "Doorcontroller",
        "Intercom",
        false,
        3,
        "jLocked=~Reset bell=Qb lastBellEvents=#0 lastBellTimestamp=#2",
    ),
    Block {
        node_states: &["actual"],
        ..b(
            "EFM",
            "EFM",
            true,
            0,
            "jLocked=~R Ppwr=OPpwr Gpwr=OGpwr Spwr=OSpwr selfConsumption=OScpwr \
             storageChargeFromProduction=OScfppwr Pre=Pre Pri=Pri CO2=CO2 \
             totalSelfConsumption=OSc totalStorageChargeFromProduction=OScfp",
        )
    },
    b(
        "EnergyManager2",
        "EnergyManager2",
        true,
        1,
        "jLocked=~Reset Gpwr=Gpwr Spwr=Spwr Ppwr=Ppwr Ssoc=Soc MinSoc=MinSoc MaxSpwr=MaxSpwr \
         loads=#0",
    ),
    b(
        "HeatIRoomController2",
        "IRoomControllerV2",
        false,
        21,
        "jLocked=~Reset tempActual=Temp tempTarget=AQt comfortTemperature=TComfort \
         comfortTemperatureCool=TComfortC comfortTolerance=TDiff absentMinOffset=TSaveL \
         absentMaxOffset=TSaveU frostProtectTemperature=TDeepSleep heatProtectTemperature=TMax \
         shadingCoolTemp=TShadeCool shadingHeatTemp=TShadeHeat co2=InCo2 humidityActual=InHumid \
         actualOutdoorTemp=TempO currentMode=AQs shadingOut=Qs active=AQhc activeMode=#4 \
         comfortTemperatureOffset=#0 overrideEntries=#1 prepareState=#2 useOutdoor=#3 \
         operatingMode=#5 overrideReason=#7 excessEnergyTempOffset=#8 averageOutdoorTemp=#9 \
         temperatureBoundaryInfo=#10 capabilities=#12 fan=#14 ventMode=#15 co2Target=#16 \
         airDeviceState=#17 openWindow=Window",
    ),
    b(
        "Heatmixer",
        "Heatmixer",
        false,
        0,
        "jLocked=~Stop tempActual=Temp tempTarget=Input",
    ),
    b(
        "HourCounter",
        "Hourcounter",
        false,
        2,
        "total=AQ remaining=AQr lastActivation=AQl overdue=Q maintenanceInterval=Maintenance \
         stateUnit=Unit totalTime=AQs active=#0 overdueSince=#1",
    ),
    b(
        "HvacAC",
        "ClimateControllerUS",
        false,
        15,
        "jLocked=~Stop controls=#0 currentStatus=#1 demandCool=#4 demandHeat=#5 mode=Mode \
         maximumTempHeating=TempLimitC minimumTempCooling=TempLimitH actualOutdoorTemp=Temp \
         modeTimerUntil=#6 emergencyTimerUntil=#8 fanTimerUntil=#7 fan=#10 emergencyOverride=#11 \
         humidity=#12 threshold=#13 stage=#9 outdoorTempInfo=#14 outdoorTempMode=TOm",
    ),
    b(
        "Intercom",
        "IntercomV2",
        false,
        8,
        "jLocked=~Reset muted=Mute bell=#1 version=#0 address=#2 answers=#3 deviceState=#4 \
         videoSettingsIntern=#5 videoSettingsExtern=#6 bellPreviewMode=#7",
    ),
    b(
        "Irrigation",
        "Irrigation",
        false,
        3,
        "jLocked=~Reset expectedPrecipitation=Rf rainActive=Ra maxExpectedPrecipitation=MaxP \
         active=Qp currentZone=AQv zones=#1 rainTime=#2",
    ),
    b("Leaf", "Ventilation", false, 12, FAN),
    b("Ventilation", "Ventilation", false, 12, FAN),
    b(
        "LoadShed",
        "LoadManager",
        false,
        5,
        "jLocked=~Reset currentPower=#2 peakOverloadPower=#3 maxPower=maxP maxTp=maxTp \
         maxPowerExceeded=maxPe availablePower=aP availablePowerPeak=aPPeak lockedLoads=#0 \
         statusLoads=#1 reducedLoads=#4",
    ),
    b(
        "MailBox",
        "MailBox",
        false,
        3,
        "notificationsDisabledInput=IDisNot packetReceived=Qp mailReceived=Qm disableEndTime=#1",
    ),
    b("MultiFuncSW", "TimedSwitch", true, 2, TIMED),
    b("StairwayLS", "TimedSwitch", true, 2, TIMED),
    b(
        "NfcCodeTouch",
        "NfcCodeTouch",
        false,
        10,
        "jLocked=~Disable historyDate=#0 codeDate=#1 deviceState=#2 nfcLearnResult=#3 \
         events=#4 lastid=#5 lastuser=#6 lasttag=#7 lastcode=#8 keyPadAuthType=#9",
    ),
    b(
        "PVProductionForecast",
        "PvProductionForecast",
        false,
        5,
        "jLocked=~Off inputperiod=Period period=Pp today=Ptd tomorrow=Pnd ready=Ready \
         timestamp=#0 cycleFrom=#1 cycleUntil=#2 after=#3 errorInfo=#4",
    ),
    b(
        "Ping",
        "InfoOnlyDigital",
        true,
        0,
        "jLocked=~InputDisable active=@",
    ),
    b(
        "PresenceDetector",
        "PresenceDetector",
        false,
        5,
        "jLocked=~InputReset active=OutputActive locked=InputReset events=OutputPresence \
         time=ParamTOn activeSince=#1 infoText=#2 lockedUntil=#3 activeUntil=#4",
    ),
    b("PushButton2", "Switch", true, 0, "jLocked=~Reset active=Q"),
    b("PushButton2Sel", "ValueSelector", true, 0, VALUE),
    b("PushButtonSel", "ValueSelector", true, 0, VALUE),
    b(
        "PushDimmer",
        "Dimmer",
        false,
        2,
        "jLocked=~Reset position=AQ min=Min max=Max step=Step",
    ),
    b("Radio", "Radio", true, 0, RADIO),
    b("Radio2", "Radio", true, 0, RADIO),
    b("StepSel", "Radio", true, 0, RADIO),
    b(
        "RoofWindow",
        "Window",
        false,
        1,
        "jLocked=~Reset position=Position direction=Direction lockedReason=ProtectionOut \
         targetPosition=#0",
    ),
    b(
        "SmokeAlarm",
        "SmokeAlarm",
        false,
        9,
        "jLocked=~Reset sensors=@ testAlarm=OutAlarmTest acousticAlarm=OutHorn level=#0 \
         nextLevel=#1 nextLevelDelay=#2 nextLevelDelayTotal=#3 timeServiceMode=#4 alarmCause=#5 \
         startTime=#6 areAlarmSignalsOff=#7 spdPendingAcknowledge=#8",
    ),
    b(
        "SpotOpt",
        "SpotPriceOptimizer",
        true,
        4,
        "jLocked=~R active=Act current=Uc veryHigh=vHigh high=High low=Low veryLow=vLow demand=Tn \
         period=Ta minRuntime=Mrt manualMax=Mvh forecastsTimestamp=#0 cycleFrom=#1 cycleUntil=#2 \
         currentPriceCategory=#3",
    ),
    b(
        "State",
        "TextState",
        true,
        0,
        "textAndIcon=@ iconAndColor=I1",
    ),
    b("StateV", "InfoOnlyDigital", true, 0, "active=@"),
    b(
        "StatusMonitor",
        "StatusMonitor",
        true,
        1,
        "numState0=Cs1 numState1=Cs2 numState2=Cs3 numState3=Cs4 numState4=Cs5 numState5=Cs6 \
         numState6=Cs7 numState7=Cs8 numState8=Cs9 numState9=Cs10 numDef=Csr inputStates=#0",
    ),
    Block {
        node_states: &["actual", "limitedBy"],
        ..b(
            "WBEM",
            "WallboxManager",
            true,
            1,
            "jLocked=~Off priceEco=PrEco pricePrio=PrPrio priceHour=PrHour Peco=Peco Pmax=Pmax \
             Cp=Cp Ap=Ap limitedBy=#0",
        )
    },
    b(
        "Wallbox",
        "Wallbox2",
        true,
        15,
        "jLocked=~off actual=outPower total=outMeterReading totalDay=outConsDay \
         totalWeek=outConsWeek totalMonth=outConsMonth totalYear=outConsYear \
         connected=outConnected enabled=outAllow loadshed=#12 active=outActive \
         stateOfCharge=outStateOfCharge mode=outMode limit=outLimit modeUnplug=modeUnplug \
         priority=prio pricePerHour=priceHour session=#1 modes=#2 phaseSwitching=#3 \
         temporaryLimitation=#6 pricePerkWh=#4 vehicleLearnResult=#11 vehicleLearned=#13",
    ),
    b(
        "WindowsMonitor",
        "WindowMonitor",
        false,
        2,
        "numOpen=AQo numClosed=AQc numTilted=AQt numOffline=AQof numLocked=AQl numUnlocked=AQu \
         windowStates=#0",
    ),
];

/// The row of [`BLOCKS`] for a block type.
pub(super) fn of(ty: &str) -> Option<&'static Block> {
    BLOCKS.iter().find(|b| b.ty == ty)
}

/// Whether the entry of a block has no icon, whatever the block's own is
/// (`IconV=`). Of the other types without a `defaultIcon` that is not known.
pub(super) fn ignores_icon(ty: &str) -> bool {
    matches!(ty, "Doorcontroller" | "Intercom" | "NfcCodeTouch")
}

/// What the entry of a block holds beyond its name and place.
pub(super) struct Parts {
    /// Whether the app gets the details only with the visualization
    /// password (`securedDetails`).
    pub secured_details: bool,
    /// Empty for an entry without `details`.
    pub details: String,
    pub states: String,
    /// The groups it records into, for a block with a `statisticV2`
    /// instead of a `statistic`.
    pub groups: Option<String>,
    /// `subControls` with its value, or nothing.
    pub sub_controls: Option<String>,
}

/// The entry of `el`, a block of type `b`. `None` for a block with a
/// setting whose entry is not known.
pub(super) fn parts(b: &Block, el: &Element, objs: &Objects) -> Option<Parts> {
    let cx = Cx {
        el,
        objs,
        special: el
            .attr("SpStates")
            .filter(|s| !s.is_empty())
            .map_or_else(Vec::new, |s| s.split(',').collect()),
    };
    if cx.special.len() != b.special + b.node_states.len() * cx.top_nodes() {
        return None;
    }
    Some(Parts {
        secured_details: b.ty == "Doorcontroller",
        details: cx.details()?,
        states: cx.states(b)?,
        groups: match (b.ty, el.attr("StatsType")) {
            ("EFM", Some("8")) => Some(cx.flow_groups()?),
            ("Wallbox", Some("8")) => Some(cx.wallbox_groups()?),
            ("EFM" | "Wallbox", Some(_)) => return None,
            _ => None,
        },
        sub_controls: cx.sub_controls()?,
    })
}

/// A block whose entry is being written.
struct Cx<'a, 'd> {
    el: &'a Element,
    objs: &'a Objects<'d>,
    special: Vec<&'a str>,
}

impl Cx<'_, '_> {
    fn connector(&self, key: &str) -> Option<&Element> {
        self.el
            .child_elements()
            .find(|c| c.name == "Co" && c.attr("K") == Some(key))
    }

    /// The UUID of a state's source ([`Block::states`]).
    fn state(&self, source: &str) -> Option<String> {
        if source == "@" {
            return self.el.attr("U").map(str::to_string);
        }
        if let Some(n) = source.strip_prefix('#') {
            return Some(self.special.get(n.parse::<usize>().ok()?)?.to_string());
        }
        match source.strip_prefix('~') {
            Some(key) => locked(self.connector(key)?.attr("U")?),
            None => self.connector(source)?.attr("U").map(str::to_string),
        }
    }

    fn states(&self, b: &Block) -> Option<String> {
        let mut states = b
            .states
            .split_whitespace()
            .map(|s| {
                let (name, source) = s.split_once('=')?;
                Some(format!(r#""{name}":{}"#, json_str(&self.state(source)?)))
            })
            .collect::<Option<Vec<_>>>()?;
        if !b.node_states.is_empty() {
            let nodes = self.special[b.special..].chunks(b.node_states.len());
            for (i, node) in nodes.enumerate() {
                for (name, uuid) in b.node_states.iter().zip(node) {
                    states.push(format!(r#""{name}{i}":{}"#, json_str(uuid)));
                }
            }
        }
        if self.manager().is_some() {
            states.push(format!(r#""limitedBy":{}"#, json_str(&self.state("#5")?)));
        }
        Some(format!("{{{}}}", states.join(",")))
    }

    /// The manager of a wallbox (`WBEM=`).
    fn manager(&self) -> Option<&str> {
        let wallbox = self.el.attr("Type") == Some("Wallbox");
        self.el.attr("WBEM").filter(|m| wallbox && !m.is_empty())
    }

    /// Whether a wire ends at the connector.
    fn wired(&self, key: &str) -> bool {
        super::wired(self.el, key)
    }

    /// The bits of the wired connectors.
    fn mask(&self, bits: &[(&str, u32)]) -> u32 {
        bits.iter()
            .filter(|(k, _)| self.wired(k))
            .fold(0, |m, (_, bit)| m | bit)
    }

    /// The value set at a parameter, 0 without one.
    fn value(&self, key: &str) -> Option<f64> {
        self.connector(key)?
            .attr("Def")
            .map_or(Some(0.0), |d| d.parse().ok())
    }

    /// The block's rows with the element name.
    fn rows(&self, name: &str) -> Vec<&Element> {
        self.el
            .child_elements()
            .filter(|c| c.name == name)
            .collect()
    }

    fn display(&self) -> Option<&Element> {
        self.el
            .child_elements()
            .filter(|c| c.name == "Display")
            .last()
    }

    /// A unit setting as the app's format, `""` without one.
    fn unit(&self, attr: &str) -> Option<String> {
        match self.el.attr_decoded(attr).filter(|u| !u.is_empty()) {
            Some(u) => Some(value_format(&u)?.0),
            None => Some(String::new()),
        }
    }

    /// A unit setting as [`stat_format`](super::stat_format) takes it.
    fn plain_unit(&self, attr: &str) -> Option<String> {
        match self.el.attr_decoded(attr).filter(|u| !u.is_empty()) {
            Some(u) => Some(value_format(&u)?.1),
            None => Some(String::new()),
        }
    }

    /// One of Loxone Config's own texts, in the catalogue's language.
    fn text(&self, de: &'static str) -> Option<&'static str> {
        self.objs.lang.text(de)
    }

    /// An attribute whose other values have an unknown entry.
    fn only(&self, attr: &str, known: &[&str]) -> Option<()> {
        let v = self.el.attr(attr).unwrap_or("");
        (v.is_empty() || known.contains(&v)).then_some(())
    }

    /// The `details` of the entry.
    fn details(&self) -> Option<String> {
        let history = history(self.el)?;
        let lock = |rest: String| format!(r#"{{"jLockable":true{history}{rest}}}"#);
        let open = |rest: String| format!(r#"{{"jLockable":false{history}{rest}}}"#);
        let ty = self.el.attr("Type")?;
        Some(match ty {
            "Heatmixer" | "Irrigation" | "PushButton2" | "PushDimmer" => lock(String::new()),
            "HourCounter" | "State" => String::new(),
            "AcControl" => lock(self.ac_control()?),
            "Alarm" => lock(format!(
                r#","alert":true,"presenceConnected":{}"#,
                self.wired("I1") || self.wired("HI1")
            )),
            "AlarmClock" => lock(self.alarm_clock()?),
            "CentralAlarm" | "CentralGate" | "CentralPresence" | "CentralRoofwindow" => {
                lock(format!(
                    r#","controls":{},"parameterConnections":{}"#,
                    super::central_controls(self.el.attr("rec").unwrap_or("")),
                    self.mask(&[("ParamTAbsence", 1)])
                ))
            }
            "Door" => lock(format!(r#","animation":{}"#, self.value("Type")?)),
            "Doorcontroller" => lock(self.custom_intercom()?),
            "EFM" => lock(self.energy_flow()?),
            "EnergyManager2" => lock(format!(
                r#","MinSocLocked":{},"MaxSpwrLocked":{},"HasSpwr":{},"HasSsoc":{}"#,
                self.wired("MinSoc"),
                self.wired("MaxSpwr"),
                self.wired("Spwr"),
                self.wired("Soc")
            )),
            "HeatIRoomController2" => lock(self.room_controller()?),
            "HvacAC" => lock(self.hvac()),
            "Intercom" => lock(self.intercom()?),
            "Leaf" | "Ventilation" => lock(self.ventilation(ty == "Leaf")?),
            "LoadShed" => lock(self.load_shed()?),
            "MailBox" => open(r#","deviceType":0"#.to_string()),
            "MultiFuncSW" => lock(r#","isStairwayLs":false"#.to_string()),
            "NfcCodeTouch" => lock(self.code_touch()?),
            "StairwayLS" => lock(r#","isStairwayLs":true"#.to_string()),
            "PVProductionForecast" => lock(format!(
                concat!(
                    r#","periodByLogic":{},"hasPeriodAutomation":false,"#,
                    r#""hasTodayAutomation":false,"hasTomorrowAutomation":false,"#,
                    r#""hasReadyAutomation":false,"maxPower":{}"#
                ),
                self.wired("Period"),
                self.number("Pwr")?
            )),
            "Ping" => lock(self.digital("8")?),
            "StateV" if self.el.attr("Analog") != Some("true") => open(self.digital("0")?),
            "PresenceDetector" => lock(format!(
                r#","parameterConnections":{}"#,
                self.mask(&[("ParamTOn", 1), ("ParamTWarn", 2)])
            )),
            "PushButtonSel" | "PushButton2Sel" => {
                let unit = self.display().and_then(|d| d.attr_decoded("Unit"));
                lock(format!(
                    r#","increaseOnly":{},"format":{}"#,
                    ty == "PushButtonSel",
                    json_str(&match unit {
                        Some(u) => value_format(&u)?.0,
                        None => "%.0f".to_string(),
                    })
                ))
            }
            "Radio" => lock(self.radio(8)),
            "Radio2" | "StepSel" => lock(self.radio(16)),
            "RoofWindow" => lock(r#","type":0"#.to_string()),
            "SmokeAlarm" => lock(format!(
                r#","hasAcousticAlarm":false,"availableAlarms":{}"#,
                self.mask(&[
                    ("InputAlarm", 1),
                    ("InputAirDigitalS", 1),
                    ("InputAlarmW", 2),
                    ("InputAirDigitalW", 2),
                    ("InputAirAnalog", 4),
                    ("InputTemp", 4),
                    ("InputAlarmS", 8),
                ])
            )),
            "SpotOpt" => lock(format!(
                concat!(
                    r#","format":{},"demandByLogic":{},"periodByLogic":{},"#,
                    r#""minRuntimeByLogic":{},"hasAutomation":false"#
                ),
                json_str(&self.unit("Un")?),
                self.wired("Tn"),
                self.wired("Ta"),
                self.wired("Mrt")
            )),
            "StatusMonitor" => open(self.status_monitor()?),
            "WBEM" => lock(self.wallbox_manager()?),
            "Wallbox" => open(self.wallbox()?),
            "WindowsMonitor" => open(format!(
                r#","windows":{}"#,
                self.sources(&["Wh", "W", "Wt", "Wl", "HI1", "HI2", "HI3"])?
            )),
            _ => return None,
        })
    }

    /// The controls within the entry: a list of events ("Tracker"), a room
    /// controller's schedule, an intercom's buttons.
    fn sub_controls(&self) -> Option<Option<String>> {
        let uuid = self.el.attr("U")?;
        let first = self.special.first().copied();
        let (list, name, len) = match self.el.attr("Type")? {
            // A block no save has written yet gets 40.
            "Alarm" | "SmokeAlarm" => (uuid, "sensors", self.el.attr("Entries").unwrap_or("40")),
            "PresenceDetector" => (first?, "sensors", self.kept()),
            "MailBox" => (first?, "events", self.el.attr("TE").unwrap_or("0")),
            "Irrigation" => (first?, "activities", self.kept()),
            "Wallbox" => (first?, "history", self.kept()),
            "HeatIRoomController2" => {
                return Some(Some(self.schedule()?));
            }
            "EFM" => return Some(Some("{}".to_string())),
            "Intercom" => return Some(Some(self.buttons(true)?)),
            "Doorcontroller" => return Some(Some(self.buttons(false)?)),
            _ => return Some(None),
        };
        let len: u32 = len.parse().ok()?;
        let action = json_str(&format!("{list}/{name}"));
        let icon = match name {
            "history" => r#""defaultIcon":null,"#,
            _ => "",
        };
        Some(Some(format!(
            concat!(
                r#"{{{}:{{"name":"{}","type":"Tracker","uuidAction":{},"defaultRating":0,"#,
                r#""isFavorite":false,"isSecured":false,{}"restrictions":0,"#,
                r#""details":{{"maxEntries":{}}},"states":{{"entries":{}}}}}}}"#
            ),
            action,
            name,
            action,
            icon,
            len,
            json_str(list)
        )))
    }

    /// How many entries the block's list keeps.
    fn kept(&self) -> &str {
        self.el.attr("TRK_NE").unwrap_or("0")
    }

    fn ac_control(&self) -> Option<String> {
        // The names of the modes are on the block, the entry has only
        // their numbers. A mode taken out of use is not known.
        let list = |name: &str, first: usize, count: usize| {
            let rows = self.rows(name);
            let all = rows.iter().all(|r| r.attr("U") == Some("true"));
            if !(rows.is_empty() || rows.len() == count && all) {
                return None;
            }
            let ids: Vec<String> = (first..first + count)
                .map(|id| format!(r#"{{"id":{id},"used":true}}"#))
                .collect();
            Some(ids.join(","))
        };
        Some(format!(
            concat!(
                r#","modes":[{}],"airflow":[{}],"fanspeed":[{}],"connectedInputs":{},"#,
                r#""connectedParameters":{},"externalControlled":false"#
            ),
            list("MO", 1, 5)?,
            list("AF", 1, 8)?,
            list("FS", 0, 8)?,
            self.mask(&[
                ("toggle", 1),
                ("on", 2),
                ("off", 4),
                ("inTempTarget", 8),
                ("inTempCurr", 16),
                ("inMode", 32),
                ("inFan", 64),
                ("inAirDir", 128),
                ("inWin", 256),
                ("inPause", 512),
                ("inLoadS", 1024),
                ("RtD", 2048),
                ("SilentMode", 4096),
            ]),
            self.mask(&[
                ("parHyst", 1),
                ("parOff", 2),
                ("parPause", 4),
                ("minTemp", 8),
                ("maxTemp", 16),
            ]),
        ))
    }

    fn alarm_clock(&self) -> Option<String> {
        // Loxone Config drops the wires of these five on a block without a
        // night light.
        for key in [
            "BrightInact",
            "BrightAct",
            "ParWakeAlarmSound",
            "ParWakeAlarmVolume",
            "ParWakeAlarmSloping",
        ] {
            if self.wired(key) {
                return None;
            }
        }
        let sounds = [
            "Tiefer 4-fach Piep",
            "Hoher 4-fach Piep",
            "Tiefer 2-fach Piep",
            "Hoher 2-fach Piep",
            "Sirene",
        ]
        .into_iter()
        .zip(1..)
        .map(|(name, id)| Some(format!(r#"{{"id":{id},"name":"{}"}}"#, self.text(name)?)))
        .collect::<Option<Vec<_>>>()?;
        Some(format!(
            concat!(
                r#","hasNightLight":false,"snoozeDurationConnected":{},"#,
                r#""brightInactiveConnected":false,"brightActiveConnected":false,"#,
                r#""wakeAlarmSoundConnected":false,"wakeAlarmVolumeConnected":false,"#,
                r#""wakeAlarmSlopingConnected":false,"wakeAlarmSounds":["#,
                r#"{}]"#
            ),
            self.wired("SnoozeTime"),
            sounds.join(",")
        ))
    }

    fn room_controller(&self) -> Option<String> {
        self.only("SourceCap", &["3"])?;
        Some(format!(
            concat!(
                r#","timerModes":[{{"name":"{}","description":"{}","id":1}},"#,
                r#"{{"name":"{}","description":"{}","id":0}},"#,
                r#"{{"name":"{}","description":"{}","id":2}}],"#,
                r#""format":"%.1f°","connectedInputs":{},"possibleCapabilities":3,"#,
                r#""singleComfortTemperature":{},"sources":[],"linkedAcControls":[]"#
            ),
            self.text("Komfort-Temperatur")?,
            self.text("Komfortbetrieb")?,
            self.text("Eco-Temperatur")?,
            self.text("Sparbetrieb")?,
            self.text("Gebäudeschutz")?,
            self.text("Gebäudeschutz")?,
            self.mask(&[
                ("TComfort", 1),
                ("TComfortC", 2),
                ("TComfortHC", 7),
                ("TDiff", 8),
                ("TSaveL", 16),
                ("TSaveU", 32),
                ("TSave", 64),
                ("TShadeHeat", 128),
                ("TShadeCool", 256),
                ("TDeepSleep", 512),
                ("TMax", 1024),
                ("AMode", 2048),
                ("InCo2", 4096),
                ("InHumid", 8192),
                ("Input", 16384),
            ]),
            self.el.attr("ComfHC") == Some("true")
        ))
    }

    /// A room controller's schedule, a control of its own (`UUIDTimer=`).
    fn schedule(&self) -> Option<String> {
        let secured = view(self.el).secured;
        let notes = if view(self.el).hint {
            r#""hasControlNotes":true,"#
        } else {
            ""
        };
        let timer = json_str(self.el.attr("UUIDTimer").filter(|u| !u.is_empty())?);
        Some(format!(
            concat!(
                r#"{{{}:{{"name":"Heating and Cooling","type":"IRCV2Daytimer","uuidAction":{},"#,
                r#""defaultRating":0,"isFavorite":false,"isSecured":{},{}"restrictions":0,"#,
                r#""details":{{"analog":true,"format":"%.1f°"}},"states":{{"#,
                r#""entriesAndDefaultValue":{},"mode":{},"modeList":{},"value":{},"end":{},"#,
                r#""needsActivation":{}}}}}}}"#
            ),
            timer,
            timer,
            secured,
            notes,
            timer,
            json_str(&self.state("AQhm")?),
            json_str(&self.state("#6")?),
            json_str(&self.state("#13")?),
            json_str(&self.state("#18")?),
            json_str(&self.state("#11")?),
        ))
    }

    fn hvac(&self) -> String {
        let used = |key: &str| {
            self.connector(key)
                .and_then(|c| c.attr("U"))
                .is_some_and(|u| self.objs.taken.contains(&u.to_ascii_lowercase()))
        };
        format!(
            concat!(
                r#","type":0,"ctype":536,"capabilities":3,"connectedInputs":{},"#,
                r#""connectedParameters":{},"connectedOutputs":{}"#
            ),
            self.mask(&[("Mode", 1), ("Temp", 2), ("Stop", 8)]),
            self.mask(&[("TempLimitC", 32), ("TempLimitH", 64)]),
            u32::from(used("OutHeat1")) + 4 * u32::from(used("OutCool1"))
        )
    }

    fn ventilation(&self, leaf: bool) -> Option<String> {
        let exhaust = self.el.attr("Exh") == Some("true");
        let (ids, modes) = match exhaust {
            true => (
                "[2,3,0,1]",
                format!(
                    r#",{{"name":"{}","id":0}},{{"name":"{}","id":1}}"#,
                    self.text("Abluft")?,
                    self.text("Zuluft")?
                ),
            ),
            false => ("[2,3]", String::new()),
        };
        let profile = |name, what, interval: u32, speed: u32, mode: u32| {
            Some(format!(
                concat!(
                    r#"{{"name":"{}","useCase":"{}","interval":{},"#,
                    r#""speed":{{"value":{},"enabled":true}},"defaultModeId":{},"modes":{}}}"#
                ),
                self.text(name)?,
                self.text(what)?,
                interval,
                speed,
                mode,
                ids
            ))
        };
        let mut profiles = vec![
            profile(
                "Ruhepause",
                "Schaltet den Lüfter aus, um die Geräuschbelastung zu minimieren",
                7200,
                0,
                2,
            )?,
            profile(
                "Stoßlüften",
                "Lüftet den Wohnraum für die angegebene Zeitspanne durch",
                900,
                100,
                2,
            )?,
        ];
        if exhaust {
            profiles.extend([
                profile("Abluft", "Bläst die Innenluft nach Aussen", 900, 100, 0)?,
                profile(
                    "Zuluft",
                    "Bläst untemperierte Aussenluft in den Wohnraum ein",
                    900,
                    100,
                    1,
                )?,
            ]);
        }
        Some(format!(
            concat!(
                r#","hasPresence":{},"hasIndoorHumidity":{},"hasAirQuality":{},"#,
                r#""hasHumidityMax":{},"hasAbsenceMin":{},"hasAbsenceMax":{},"#,
                r#""hasPresenceMin":{},"hasPresenceMax":{},"modes":["#,
                r#"{{"name":"{}","id":2}},{{"name":"{}","id":3}}{}],"timerProfiles":[{}],"#,
                r#""type":"{}","hasHeatExchanger":{}"#
            ),
            self.wired("IN_P"),
            self.wired("IN_H_I"),
            self.wired("IN_A_I"),
            self.wired("IN_H_MAX"),
            self.wired("IN_V_MIN"),
            self.wired("IN_V_MAX"),
            self.wired("IN_V_P_MIN"),
            self.wired("IN_V_P_MAX"),
            self.text("Wärmetauscher aktiviert")?,
            self.text("Wärmetauscher deaktiviert")?,
            modes,
            profiles.join(","),
            if leaf { "Leaf" } else { "Generic" },
            leaf
        ))
    }

    fn load_shed(&self) -> Option<String> {
        let mut loads = Vec::new();
        for row in self.rows("Load") {
            let Some(name) = row.attr_decoded("nm").filter(|n| !n.is_empty()) else {
                continue;
            };
            let id: usize = row.attr("ioIdx").unwrap_or("0").parse().ok()?;
            let seconds = |k: &str| row.attr(k).unwrap_or("0").parse::<u32>().ok();
            loads.push(format!(
                concat!(
                    r#"{{"id":{},"name":{},"power":{},"maxOff":{},"minOn":{},"#,
                    r#""hasStatus":{},"isAnalog":{}}}"#
                ),
                id,
                json_str(&name),
                float(row.attr("pwr").unwrap_or("0"))?,
                seconds("maxOff")?,
                seconds("minOn")?,
                self.wired(&format!("Sl{}", id + 1)),
                row.attr("an") == Some("true")
            ));
        }
        let mode: u32 = self.el.attr("opMode").unwrap_or("0").parse().ok()?;
        Some(format!(r#","loads":[{}],"mode":{mode}"#, loads.join(",")))
    }

    /// The names a radio button gives its outputs (`T1=`…) and the state
    /// with all of them off (the number after the last output).
    fn radio(&self, outputs: usize) -> String {
        let name = |i: usize| {
            self.el
                .attr_decoded(&format!("T{i}"))
                .filter(|n| !n.is_empty())
        };
        let named: Vec<String> = (1..=outputs)
            .filter_map(|i| Some(format!(r#""{i}":{}"#, json_str(&name(i)?))))
            .collect();
        format!(
            r#","allOff":{},"outputs":{{{}}}"#,
            json_str(&name(outputs + 1).unwrap_or_default()),
            named.join(",")
        )
    }

    /// The states a status monitor names, and always the last one, "the
    /// rest".
    fn status_monitor(&self) -> Option<String> {
        let mut rows = Vec::new();
        for row in self.rows("State") {
            let i: u32 = row.attr("OIdx").unwrap_or("0").parse().ok()?;
            let name = row.attr_decoded("Na").unwrap_or_default();
            // One without a value never applies.
            if i != 10 && row.attr("Val").is_none() {
                continue;
            }
            if i != 10 && name.is_empty() {
                return None;
            }
            let rgb = row
                .attr("Cl")?
                .split(',')
                .map(|c| c.parse::<u8>().ok())
                .collect::<Option<Vec<u8>>>()?;
            let [r, g, b] = rgb[..] else { return None };
            rows.push(format!(
                concat!(
                    r##""status{}":{{"prio":{},"uuid":{},"id":{},"name":{},"##,
                    r##""color":"#{:02X}{:02X}{:02X}"}}"##
                ),
                i,
                i,
                json_str(row.attr("Id")?),
                i,
                json_str(&name),
                r,
                g,
                b
            ));
        }
        Some(format!(
            r#","inputs":{},"status":{{{}}}"#,
            self.sources(&["Stat"])?,
            rows.join(",")
        ))
    }

    /// The objects wired to the inputs, in the inputs' order.
    fn sources(&self, inputs: &[&str]) -> Option<String> {
        let mut out = Vec::new();
        for co in self
            .el
            .child_elements()
            .filter(|c| c.name == "Co" && c.attr("K").is_some_and(|k| inputs.contains(&k)))
        {
            for wire in co.child_elements().filter(|i| i.name == "In") {
                let source = self
                    .objs
                    .owner
                    .get(&wire.attr("Input")?.to_ascii_lowercase())?;
                let v = view(source);
                out.push(format!(
                    r#"{{"name":{},"installPlace":"","uuid":{},"room":{}}}"#,
                    json_str(&v.name),
                    json_str(source.attr("U")?),
                    json_str(&v.room.unwrap_or_default())
                ));
            }
        }
        Some(format!("[{}]", out.join(",")))
    }

    fn wallbox(&self) -> Option<String> {
        // Its manager sets the mode of a managed one.
        let (manager, modes) = match self.manager() {
            Some(m) => (format!(r#""manager":{},"#, json_str(m)), vec![(1, false)]),
            None => {
                let own = (1..=5).map(|i| (i, self.wired(&format!("valmode{i}"))));
                (String::new(), own.chain([(99, false)]).collect())
            }
        };
        let modes: Vec<String> = modes
            .into_iter()
            .map(|(id, by)| format!(r#"{{"id":{id},"setByLogic":{by}}}"#))
            .collect();
        Some(format!(
            concat!(
                r#","type":"unidirectional","displayType":0,"actualFormat":{},"totalFormat":{},"#,
                r#""powerName":{},"min":{},"max":{},"hasVehicleLearning":false,{}"modes":[{}],"#,
                r#""connectedInputs":{}"#
            ),
            json_str(&self.unit("Un1")?),
            json_str(&self.unit("Un2")?),
            json_str(&self.el.attr_decoded("PwrN").unwrap_or_default()),
            self.number("P1")?,
            self.number("P2")?,
            manager,
            modes.join(","),
            self.mask(&[
                ("allow", 1),
                ("connected", 2),
                ("power", 4),
                ("energy", 8),
                ("active", 16),
            ])
        ))
    }

    /// The groups a wallbox records into: those of a meter.
    fn wallbox_groups(&self) -> Option<String> {
        super::meter_groups(
            self.el,
            "unidirectional",
            &self.el.attr_decoded("PwrN").unwrap_or_default(),
            (&self.plain_unit("Un1")?, &self.plain_unit("Un2")?, None),
            self.objs.lang,
        )
    }

    /// The texts of a digital state, by their number in Loxone Config's
    /// list (`<Display IxText=>`), and its colours. `new` is the number of
    /// a block without display settings.
    fn digital(&self, new: &str) -> Option<String> {
        let ix = match self.display() {
            Some(d) => {
                let known = ["Type", "Unit", "StateOnly", "IxText"];
                if !d.attrs.iter().all(|a| known.contains(&a.name.as_str())) {
                    return None;
                }
                d.attr("IxText").unwrap_or("0")
            }
            None => new,
        };
        let (off, on) = match ix {
            "0" => ("Aus", "Ein"),
            "2" => ("Offen", "Geschlossen"),
            "8" => ("Offline", "Online"),
            _ => return None,
        };
        let (off, on) = (self.text(off)?, self.text(on)?);
        Some(format!(
            r##","text":{{"off":"{off}","on":"{on}"}},"color":{{"off":"#FF0054","on":"#8DFF70"}}"##
        ))
    }

    /// A number setting as Loxone Config writes it, `0.000` without one.
    fn number(&self, attr: &str) -> Option<String> {
        float(self.el.attr(attr).unwrap_or("0"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{KNOWN, entry, texts::Lang};
    use super::*;
    use crate::doc::LoxoneDoc;
    use std::collections::BTreeSet;

    /// A block of the type with a connector per key its entry reads, its
    /// special states `e…` and what `attrs` and `rows` add.
    fn block(b: &Block, attrs: &str, rows: &str) -> String {
        let keys: BTreeSet<&str> = b
            .states
            .split_whitespace()
            .filter_map(|s| s.split_once('=')?.1.trim_start_matches('~').into())
            .filter(|k| *k != "@" && !k.starts_with('#'))
            .chain(["Type", "AQhm"])
            .collect();
        let cos: String = keys
            .iter()
            .zip(0..)
            .map(|(k, i)| {
                format!(r#"<Co K="{k}" U="1f000000-0000-00{i:02x}-{i:02x}ff000000000000"/>"#)
            })
            .collect();
        let special: Vec<String> = (0..b.special)
            .map(|i| format!("e0000000-0000-00{i:02x}-ffff000000000000"))
            .collect();
        format!(
            concat!(
                r#"<C Type="{}" U="0f000000-0000-0004-ffff000000000000" Title="Neu" SpStates="{}" {}>"#,
                r#"{}{}<IoData Visu="true" Pr="0f000000-0000-00a1-ffff000000000000" "#,
                r#"Cr="0f000000-0000-00b1-ffff000000000000"/></C>"#
            ),
            b.ty,
            special.join(","),
            attrs,
            cos,
            rows
        )
    }

    fn entry_in(lang: Lang, xml: &str) -> Option<String> {
        let d = LoxoneDoc::parse(
            format!(r#"<?xml version="1.0"?><ControlList><C Type="Document" U="0f000000-0000-0001-ffff000000000000">{xml}</C></ControlList>"#)
                .as_bytes(),
        )
        .unwrap();
        let mut objs = Objects::of(&d);
        objs.lang = lang;
        entry(objs.shown_in_order[0].1, &objs)
    }

    /// What a type needs besides its connectors.
    fn needs(ty: &str) -> &'static str {
        match ty {
            "HeatIRoomController2" => r#"UUIDTimer="d0000000-0000-0000-ffff000000000000""#,
            _ => "",
        }
    }

    /// The tree of an energy flow monitor without meters.
    const ROOT: &str = r#"<root u="d0000000-0000-0001-ffff000000000000" t="5" ctrlUuid="0f000000-0000-0004-ffff000000000000"/>"#;

    #[test]
    fn every_block_has_an_entry_in_both_languages() {
        for b in BLOCKS {
            assert!(KNOWN.contains(&b.ty), "{} is not in KNOWN", b.ty);
            let rows = match b.ty {
                "EFM" => ROOT,
                _ => "",
            };
            let xml = block(b, needs(b.ty), rows);
            for lang in [Lang::German, Lang::English] {
                let e = entry_in(lang, &xml).unwrap_or_else(|| panic!("{} {lang:?}", b.ty));
                let v: serde_json::Value = serde_json::from_str(&e).unwrap();
                assert_eq!(v["type"], b.app, "{}", b.ty);
                assert!(v["defaultIcon"].is_null());
                assert_eq!(e.contains(r#""defaultIcon""#), b.icon, "{}", b.ty);
                assert_eq!(
                    v["states"].as_object().unwrap().len(),
                    b.states.split_whitespace().count(),
                    "{}",
                    b.ty
                );
            }
        }
    }

    #[test]
    fn a_block_of_another_release_is_left_for_a_save() {
        for b in BLOCKS {
            let more = Block {
                special: b.special + 1,
                ..*b
            };
            let xml = block(&more, needs(b.ty), "");
            assert_eq!(entry_in(Lang::German, &xml), None, "{}", b.ty);
        }
    }

    #[test]
    fn the_texts_are_in_the_catalogues_language() {
        let b = of("HeatIRoomController2").unwrap();
        let xml = block(b, needs(b.ty), "");
        assert!(entry_in(Lang::German, &xml).unwrap().contains(
            r#""timerModes":[{"name":"Komfort-Temperatur","description":"Komfortbetrieb","id":1},{"name":"Eco-Temperatur","description":"Sparbetrieb","id":0},{"name":"Gebäudeschutz","description":"Gebäudeschutz","id":2}]"#
        ));
        assert!(entry_in(Lang::English, &xml).unwrap().contains(
            r#""timerModes":[{"name":"Comfort temperature","description":"Comfort","id":1},{"name":"Eco temperature","description":"Saving Mode","id":0},{"name":"Building protection","description":"Building protection","id":2}]"#
        ));
        // Without a text the language does not matter.
        assert_eq!(entry_in(Lang::Other, &xml), None);
        let xml = block(of("PushDimmer").unwrap(), "", "");
        assert!(entry_in(Lang::Other, &xml).is_some());
    }

    #[test]
    fn rows_a_block_does_not_use_are_left_out() {
        let monitor = of("StatusMonitor").unwrap();
        let rows = concat!(
            r#"<State OIdx="1" Na="Offen" Val="1" Cl="255,0,84" Id="c0000000-0000-0001-ffff000000000000"/>"#,
            r#"<State OIdx="2" Na="Status 3" Cl="1,2,3" Id="c0000000-0000-0002-ffff000000000000"/>"#,
            r#"<State OIdx="10" Na="Rest" Cl="0,0,0" Id="c0000000-0000-0003-ffff000000000000"/>"#
        );
        let e = entry_in(Lang::German, &block(monitor, "", rows)).unwrap();
        assert!(e.contains(
            r##""status":{"status1":{"prio":1,"uuid":"c0000000-0000-0001-ffff000000000000","id":1,"name":"Offen","color":"#FF0054"},"status10":{"prio":10,"##
        ), "{e}");
        assert!(!e.contains("Status 3"));

        let radio = of("Radio").unwrap();
        let e = entry_in(
            Lang::German,
            &block(radio, r#"T1="Eins" T3="Drei" T9="Alles aus""#, ""),
        )
        .unwrap();
        assert!(
            e.contains(r#""allOff":"Alles aus","outputs":{"1":"Eins","3":"Drei"}"#),
            "{e}"
        );
    }

    /// [`entry_in`] with objects beside the block, which the entry reads.
    fn entry_with(lang: Lang, xml: &str, others: &str) -> Option<String> {
        entry_in(lang, &format!("{xml}{others}"))
    }

    /// A block of the type with `n` special states.
    fn with_states(ty: &str, n: usize, attrs: &str, rows: &str) -> String {
        let b = of(ty).unwrap();
        block(&Block { special: n, ..*b }, attrs, rows)
    }

    /// Two meters the app does not list.
    const METERS: &str = concat!(
        r#"<C Type="MeterAbsBi" U="A1000000-0000-0001-ffff000000000000" Title="Netz" Desc="Netzanschluss"/>"#,
        r#"<C Type="MeterDig" U="a1000000-0000-0002-ffff000000000000" Title="Küche"><IoData IconV="0000000d-00ff-0000-0000000000000000"/></C>"#,
    );

    #[test]
    fn an_energy_flow_monitor_names_its_meters() {
        let rows = concat!(
            r#"<root u="d0000000-0000-0001-ffff000000000000" t="5" rst="true" rstName="">"#,
            r#"<nd u="d0000000-0000-0002-ffff000000000000" t="2" tit="alt" ctrlUuid="a1000000-0000-0001-ffff000000000000"/>"#,
            r#"<nd u="d0000000-0000-0003-ffff000000000000" tit="Haus" rst="true" rstName="Übrige">"#,
            r#"<nd u="d0000000-0000-0004-ffff000000000000" t="1" tit="Herd" ctrlUuid="a1000000-0000-0002-ffff000000000000"/>"#,
            r#"</nd></root>"#
        );
        let efm = |n, rows: &str| {
            let units = r#"Un1="&lt;v.1&gt; kW" Un2="&lt;v.2&gt; kWh""#;
            entry_with(Lang::German, &with_states("EFM", n, units, rows), METERS)
        };
        let e = efm(2, rows).unwrap();
        let v: serde_json::Value = serde_json::from_str(&e).unwrap();
        assert!(e.contains(concat!(
            r#""details":{"jLockable":true,"actualFormat":"%.1f kW","totalFormat":"%.2f kWh","storageFormat":"","rest":true,"#,
            r#""restMeter":"d0000000-0000-0001-ffff000000000000","nodes":["#,
            r#"{"uuid":"d0000000-0000-0002-ffff000000000000","title":"Netzanschluss","icon":"","#,
            r#""ctrlUuid":"a1000000-0000-0001-ffff000000000000","nodeType":"Grid","actualEfmState":"e0000000-0000-0000-ffff000000000000"},"#,
            r#"{"uuid":"d0000000-0000-0003-ffff000000000000","title":"Haus","icon":"","nodeType":"Group","#,
            r#""actualEfmState":"e0000000-0000-0001-ffff000000000000","rest":true,"restMeter":"d0000000-0000-0003-ffff000000000000","#,
            r#""restName":"Übrige","nodes":["#
        )), "{e}");
        let below = &v["details"]["nodes"][1]["nodes"][0];
        assert_eq!(below["title"], "Küche");
        assert_eq!(below["nodeType"], "Load");
        assert!(below["icon"].as_str().unwrap().ends_with(".svg"), "{e}");
        assert!(below.get("actualEfmState").is_none());
        assert_eq!(
            v["states"]["actual1"],
            "e0000000-0000-0001-ffff000000000000"
        );
        assert!(e.ends_with(r#""subControls":{}}"#), "{e}");

        // A meter without a state, a kind nobody has seen, no tree.
        assert_eq!(efm(1, rows), None);
        assert_eq!(efm(2, &rows.replace(r#"t="2""#, r#"t="9""#)), None);
        assert_eq!(efm(0, ""), None);
        // The rest has a meter of its own: its node has a UUID that is not
        // in the program.
        let own = r#"<C Type="MeterAbsBi" U="d0000000-0000-0001-ffff000000000000" IName="U" Title="Rest" NOEFM="true"/>"#;
        assert_eq!(efm(2, &format!("{rows}{own}")), None);
    }

    #[test]
    fn an_energy_flow_monitor_records_in_groups() {
        let groups = concat!(
            r#"<statGrp id="3" m="10"/><statGrp id="1" m="11" acc="true"/>"#,
            r#"<statGrp id="2" m="11" acc="true"/><statGrp id="4" m="11" acc="true"/>"#
        );
        let efm = |attrs: &str, groups: &str, currency: Option<&str>| {
            let xml = with_states("EFM", 0, attrs, &format!("{ROOT}{groups}"));
            let d = LoxoneDoc::parse(
                format!(r#"<?xml version="1.0"?><ControlList>{xml}</ControlList>"#).as_bytes(),
            )
            .unwrap();
            let mut objs = Objects::of(&d);
            objs.lang = Lang::English;
            objs.currency = currency;
            entry(objs.shown_in_order[0].1, &objs)
        };
        let on = r#"Un1="&lt;v.3&gt;kW" StatsType="8""#;
        let e = efm(on, groups, Some("€")).unwrap();
        assert!(e.contains(concat!(
            r#","statisticV2":{"groups":[{"id":"3","mode":10,"dataPoints":["#,
            r#"{"title":"Power or flow","format":"0.000kW","output":"selfConsumption"},"#,
            r#"{"title":"Power or flow","format":"0.000kW","output":"storageChargeFromProduction"}]},"#,
            r#"{"id":"1","mode":11,"accumulated":true,"dataPoints":[{"title":"Meter Reading","format":"","output":"totalSelfConsumption"}]},"#,
            r#"{"id":"2","mode":11,"accumulated":true,"dataPoints":[{"title":"Yield total","format":"0.00€","output":"OYt"}]},"#,
            r#"{"id":"4","mode":11,"accumulated":true,"dataPoints":[{"title":"Meter Reading","format":"","output":"totalStorageChargeFromProduction"}]}"#,
            r#"]},"subControls":{}}"#
        )), "{e}");
        // Groups without the setting record nothing.
        let off = efm(r#"Un1="&lt;v.3&gt;kW""#, groups, None).unwrap();
        assert!(!off.contains("statisticV2"), "{off}");
        assert_eq!(efm(on, groups, None), None);
        assert_eq!(efm(on, r#"<statGrp id="9" m="10"/>"#, Some("€")), None);
        assert_eq!(efm(r#"StatsType="7""#, groups, Some("€")), None);
    }

    #[test]
    fn a_wallbox_manager_lists_fuses_and_wallboxes() {
        let rows = concat!(
            r#"<root u="d0000000-0000-0001-ffff000000000000" fuse="11">"#,
            r#"<nd u="d0000000-0000-0002-ffff000000000000" tit="Strang" fuse="7.5">"#,
            r#"<nd u="d0000000-0000-0003-ffff000000000000" t="1" tit="WB" ctrlUuid="a1000000-0000-0001-ffff000000000000"/>"#,
            r#"</nd>"#,
            r#"<nd u="d0000000-0000-0004-ffff000000000000" t="1" tit="Garage"/>"#,
            r#"</root>"#
        );
        let manager =
            |n, rows: &str| entry_with(Lang::German, &with_states("WBEM", n, "", rows), METERS);
        let e = manager(5, rows).unwrap();
        assert!(e.contains(concat!(
            r#""actualFormat":"%.3fkW","nodes":["#,
            r#"{"uuid":"d0000000-0000-0002-ffff000000000000","nodeType":"Group","title":"Strang","icon":"","fuse":7.500,"#,
            r#""actualState":"e0000000-0000-0001-ffff000000000000","limitedByState":"e0000000-0000-0002-ffff000000000000","nodes":["#,
            r#"{"uuid":"d0000000-0000-0003-ffff000000000000","nodeType":"Wallbox","title":"Netzanschluss","icon":"","ctrlUuid":"a1000000-0000-0001-ffff000000000000"}]},"#,
            r#"{"uuid":"d0000000-0000-0004-ffff000000000000","nodeType":"Wallbox","title":"Garage","icon":"","#,
            r#""actualState":"e0000000-0000-0003-ffff000000000000","limitedByState":"e0000000-0000-0004-ffff000000000000"}]}"#
        )), "{e}");
        assert!(e.contains(concat!(
            r#""limitedBy":"e0000000-0000-0000-ffff000000000000","#,
            r#""actual0":"e0000000-0000-0001-ffff000000000000","limitedBy0":"e0000000-0000-0002-ffff000000000000","#,
            r#""actual1":"e0000000-0000-0003-ffff000000000000","limitedBy1":"e0000000-0000-0004-ffff000000000000"}"#
        )), "{e}");
        // A group without wallboxes has no list.
        let empty = r#"<root u="d0000000-0000-0001-ffff000000000000"><nd u="d0000000-0000-0002-ffff000000000000" tit="Leer"/></root>"#;
        let e = manager(3, empty).unwrap();
        assert!(
            e.contains(r#""limitedByState":"e0000000-0000-0002-ffff000000000000"}]}"#),
            "{e}"
        );
        // A state too few, and a node of another kind.
        assert_eq!(manager(4, rows), None);
        assert_eq!(manager(5, &rows.replace(r#"t="1""#, r#"t="6""#)), None);
    }

    #[test]
    fn a_managed_wallbox_has_one_mode_and_records_like_a_meter() {
        let b = of("Wallbox").unwrap();
        let groups = r#"<statGrp id="1" m="10"/><statGrp id="2" m="11" acc="true"/>"#;
        let managed =
            r#"Un1="&lt;v.3&gt;kW" StatsType="8" WBEM="d0000000-0000-0001-ffff000000000000""#;
        let e = entry_in(Lang::German, &block(b, managed, groups)).unwrap();
        assert!(e.contains(
            r#""hasVehicleLearning":false,"manager":"d0000000-0000-0001-ffff000000000000","modes":[{"id":1,"setByLogic":false}],"connectedInputs":0}"#
        ), "{e}");
        assert!(e.contains(concat!(
            r#","limitedBy":"e0000000-0000-0005-ffff000000000000"},"statisticV2":{"groups":["#,
            r#"{"id":"1","mode":10,"dataPoints":[{"title":"","format":"0.000kW","output":"actual"}]},"#,
            r#"{"id":"2","mode":11,"accumulated":true,"dataPoints":[{"title":"Zählerstand","format":"","output":"total"}]}]},"subControls""#
        )), "{e}");
        let own = entry_in(Lang::German, &block(b, "", "")).unwrap();
        assert!(
            !own.contains("manager") && !own.contains("limitedBy"),
            "{own}"
        );
    }

    #[test]
    fn a_code_touch_takes_the_place_of_its_device() {
        let b = of("NfcCodeTouch").unwrap();
        let attrs = r#"OStr="Haustür; ;Tor ;" Ref="A2000000-0000-0001-ffff000000000000""#;
        let device = |attrs: &str| {
            format!(r#"<C U="a2000000-0000-0001-ffff000000000000" Title="Gerät" {attrs}/>"#)
        };
        let touch = |other: &str| entry_with(Lang::Other, &block(b, attrs, ""), other);
        let details = |e: Option<String>| {
            let v: serde_json::Value = serde_json::from_str(&e.unwrap()).unwrap();
            v["details"].to_string()
        };
        assert_eq!(
            touch(&device(r#"Type="TreeDevice" Installation="Eingang""#))
                .unwrap()
                .split(r#""details":"#)
                .nth(1)
                .unwrap()
                .split(r#","states""#)
                .next()
                .unwrap(),
            r#"{"jLockable":true,"accessOutputs":{"q1":"Haustür","q3":"Tor"},"place":"Eingang","keyPadAuthType":1}"#
        );
        assert_eq!(details(touch("")), r#"{"jLockable":true}"#);
        // An Air device, and a place Loxone Config rewrites.
        assert_eq!(touch(&device(r#"Type="LoxAIRDevice""#)), None);
        assert_eq!(
            touch(&device(r#"Type="TreeDevice" Installation=" ""#)),
            None
        );
    }

    #[test]
    fn an_intercom_takes_name_and_serial_number_of_its_device() {
        let b = of("Intercom").unwrap();
        let attrs = concat!(
            r#"Ref="a2000000-0000-0001-ffff000000000000" OutName1="Tor" OutName3="Licht" "#,
            r#"OutIcon1="0000000d-00ff-0000-0000000000000000" OutIcon2="0000000d-00ff-0000-0000000000000000""#
        );
        // The outputs, which only the buttons read.
        let outputs = concat!(
            r#"<Co K="Q1" U="1f000000-0000-00f1-f1ff000000000000"/>"#,
            r#"<Co K="Q3" U="1f000000-0000-00f3-f3ff000000000000"/>"#
        );
        let device = |attrs: &str| {
            format!(
                r#"<C Type="NetworkDevice" U="a2000000-0000-0001-ffff000000000000" Title="Tür" Desc="Text" MAC="504f94d00001" {attrs}/>"#
            )
        };
        let intercom = |other: &str| entry_with(Lang::Other, &block(b, attrs, outputs), other);
        let e = intercom(&device(r#"SubType="2" tn="""#)).unwrap();
        assert!(
            e.contains(concat!(
                r#""details":{"jLockable":true,"deviceType":1,"serialNr":"504F94D00001","#,
                r#""deviceUuid":"a2000000-0000-0001-ffff000000000000","deviceName":"Tür","#,
                r#""optionsFramerate":[{"id":5,"name":"5 fps"},"#
            )),
            "{e}"
        );
        let v: serde_json::Value = serde_json::from_str(&e).unwrap();
        let buttons = v["subControls"].as_object().unwrap();
        assert_eq!(buttons.len(), 2);
        let first = &buttons["0f000000-0000-0004-ffff000000000000/1"];
        assert_eq!(first["name"], "Tor");
        assert_eq!(
            first["states"]["active"],
            "1f000000-0000-00f1-f1ff000000000000"
        );
        assert!(first["defaultIcon"].is_string());
        assert!(
            buttons["0f000000-0000-0004-ffff000000000000/3"]
                .get("defaultIcon")
                .is_none()
        );
        // Without its device.
        let v: serde_json::Value = serde_json::from_str(&intercom("").unwrap()).unwrap();
        assert_eq!(v["details"]["deviceType"], 0);
        assert_eq!(v["details"]["serialNr"], "");
        // Another device, and one of a partner Miniserver.
        assert_eq!(intercom(&device(r#"SubType="3""#)), None);
        assert_eq!(intercom(&device(r#"SubType="2" tn="Partner""#)), None);
    }

    #[test]
    fn a_custom_intercom_names_its_outputs_in_the_catalogues_language() {
        let b = of("Doorcontroller").unwrap();
        let attrs = r#"Ref="a2000000-0000-0001-ffff000000000000" OutName2="Licht" sBI="true""#;
        let outputs = r#"<Co K="Q2" U="1f000000-0000-00f2-f2ff000000000000"/>"#;
        let device = |attrs: &str| {
            format!(r#"<C Type="IntercomDevice" U="a2000000-0000-0001-ffff000000000000" {attrs}/>"#)
        };
        let door = |lang, other: &str| entry_with(lang, &block(b, attrs, outputs), other);
        let e = door(
            Lang::English,
            &device(r#"IntAlertImage="http://192.0.2.1/a.jpg""#),
        )
        .unwrap();
        assert!(e.contains(concat!(
            r#""restrictions":0,"securedDetails":true,"details":{"jLockable":true,"deviceType":0,"#,
            r#""lastBellEventImages":true,"videoInfo":{},"audioInfo":{},"showBellImage":true,"outputs":["#,
            r#"{"id":0,"name":"Output 1"},{"id":1,"name":"Licht"},{"id":2,"name":"Output 3"}]}"#
        )), "{e}");
        assert!(!door(Lang::German, "").unwrap().contains("deviceType"));
        assert_eq!(door(Lang::Other, ""), None);
        // A Loxone Intercom or an Intercom XL.
        assert_eq!(door(Lang::German, &device(r#"Lx="true""#)), None);
    }

    #[test]
    fn an_icon_only_stops_a_block_whose_entry_could_have_one() {
        let entry = |ty: &str| {
            let xml = block(of(ty).unwrap(), "", "").replace(
                r#"Visu="true""#,
                r#"Visu="true" IconV="0000000d-00ff-0000-0000000000000000""#,
            );
            entry_in(Lang::German, &xml)
        };
        assert!(entry("NfcCodeTouch").is_some());
        assert!(entry("PushButton2").unwrap().contains(".svg"));
        assert_eq!(entry("PushDimmer"), None);
    }
}
