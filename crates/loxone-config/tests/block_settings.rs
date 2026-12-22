//! Block settings from source: the app name (`Desc:`), a memory flag's
//! type, a PulseAt's time function, an automatic blind's sunshine flag,
//! a DayTimer's on/off texts and a meter's display fields. Each is
//! carried from the base until the source binds it, written where a
//! save writes it, lifted by decompile and seen by the diff.

use loxone_config::logic::{
    CompileOptions, DecompileOptions, DecompileScope, Module, compile, decompile,
};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

fn base() -> LoxoneDoc {
    LoxoneDoc::parse(&std::fs::read("examples/configs/pool.Loxone").unwrap()).unwrap()
}

fn opts() -> CompileOptions {
    CompileOptions {
        machine: parse_serial("504F94112233").unwrap(),
        mint_time_unix: 1_767_225_600,
        page_title: Some("Pool".into()),
        allow_removals: false,
        accept_version: None,
        relayout: Vec::new(),
    }
}

fn module(src: &str) -> Module {
    Module::parse(src).unwrap()
}

fn build(doc: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> LoxoneDoc {
    compile(doc, &module(src), lock, &opts()).unwrap()
}

/// The attributes of the block titled `title`, in element order.
fn attrs(doc: &LoxoneDoc, title: &str) -> Vec<(String, String)> {
    let o = doc
        .objects()
        .into_iter()
        .find(|o| o.title.as_deref() == Some(title))
        .unwrap();
    doc.element_at(&o.path)
        .unwrap()
        .attrs
        .iter()
        .map(|a| (a.name.clone(), a.value.clone()))
        .collect()
}

fn attr(doc: &LoxoneDoc, title: &str, name: &str) -> Option<String> {
    attrs(doc, title)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
}

fn names(doc: &LoxoneDoc, title: &str) -> Vec<String> {
    attrs(doc, title).into_iter().map(|a| a.0).collect()
}

/// `doc` with the block's attribute set as a save would have it.
fn with_attr(doc: &LoxoneDoc, title: &str, name: &str, value: Option<&str>) -> LoxoneDoc {
    let mut doc = doc.clone();
    let o = doc
        .objects()
        .into_iter()
        .find(|o| o.title.as_deref() == Some(title))
        .unwrap();
    let el = doc.element_at_mut(&o.path).unwrap();
    match value {
        Some(v) => el.set_attr_raw(name, v),
        None => {
            el.remove_attr(name);
        }
    }
    doc
}

fn err(src: &str) -> String {
    compile(&base(), &module(src), &mut Lockfile::new(), &opts())
        .unwrap_err()
        .to_string()
}

#[test]
fn the_app_name_sits_right_after_the_type() {
    let src = "m = Memory(\"Merker\", Desc: \"Haustür offen\")\n";
    let mut lock = Lockfile::new();
    let out = build(&base(), src, &mut lock);
    assert_eq!(
        attr(&out, "Merker", "Desc").as_deref(),
        Some("Haustür offen")
    );
    assert_eq!(names(&out, "Merker")[..2], ["Type", "Desc"]);

    // Unclaimed, the base's name is carried; claimed, it is rewritten in place.
    let bare = "m = Memory(\"Merker\")\n";
    let gui = with_attr(
        &build(&base(), bare, &mut lock),
        "Merker",
        "Desc",
        Some("Alt"),
    );
    let carried = build(&gui, bare, &mut lock);
    assert_eq!(attr(&carried, "Merker", "Desc").as_deref(), Some("Alt"));
    let claimed = build(&gui, src, &mut lock);
    assert_eq!(
        attr(&claimed, "Merker", "Desc").as_deref(),
        Some("Haustür offen")
    );
    assert_eq!(names(&claimed, "Merker"), names(&gui, "Merker"));

    assert!(err("m = Memory(Desc: on)\n").contains("takes text"));
}

#[test]
fn a_memory_flag_has_a_type() {
    let mut lock = Lockfile::new();
    let out = build(
        &base(),
        "m = Memory(\"Merker\", Type: \"text\")\n",
        &mut lock,
    );
    assert_eq!(attr(&out, "Merker", "Tp").as_deref(), Some("2"));
    let e = err("m = Memory(Type: \"string\")\n");
    assert!(e.contains("\"digital\", \"analog\" or \"text\""), "{e}");
}

#[test]
fn a_pulse_fires_on_a_time_function() {
    let mut lock = Lockfile::new();
    let out = build(
        &base(),
        "p = PulseAt(\"P\", Pulse: \"sunrise\")\n",
        &mut lock,
    );
    assert_eq!(attr(&out, "P", "Typ").as_deref(), Some("11"));

    let e = err("p = PulseAt(At: 19:00, Pulse: \"hour\")\n");
    assert!(e.contains("time function"), "{e}");

    // A block Loxone Config set to dusk takes a fixed time with `Pulse: "time"`.
    let dusk = with_attr(&out, "P", "Typ", Some("8"));
    let fixed = build(
        &dusk,
        "p = PulseAt(\"P\", At: 19:00, Pulse: \"time\")\n",
        &mut lock,
    );
    assert_eq!(attr(&fixed, "P", "Typ").as_deref(), Some("0"));
    assert_eq!(attr(&fixed, "P", "Sec").as_deref(), Some("68400"));
}

#[test]
fn sunshine_off_is_left_out() {
    let mut lock = Lockfile::new();
    let on = build(&base(), "j = AutoJalousie(\"J\", Sun: on)\n", &mut lock);
    assert_eq!(attr(&on, "J", "Sun").as_deref(), Some("true"));
    let off = build(&on, "j = AutoJalousie(\"J\", Sun: off)\n", &mut lock);
    assert_eq!(attr(&off, "J", "Sun"), None);
    // Unclaimed, the base's flag stays.
    let carried = build(&on, "j = AutoJalousie(\"J\")\n", &mut lock);
    assert_eq!(attr(&carried, "J", "Sun").as_deref(), Some("true"));
}

#[test]
fn texts_and_units_are_written_as_given() {
    let mut lock = Lockfile::new();
    let out = build(
        &base(),
        "t = DayTimer(\"T\", On: \"Tag\", Off: \"\")\n\
         z = MeterAbsSt(\"Z\", PwrN: \"Leistung\", Un1: \"kW\", Un2: \"kWh\", UnSt: \"kWh\", MaxLvl: 13.5)\n",
        &mut lock,
    );
    assert_eq!(attr(&out, "T", "On").as_deref(), Some("Tag"));
    assert_eq!(attr(&out, "T", "Off").as_deref(), Some(""));
    for (n, v) in [
        ("PwrN", "Leistung"),
        ("Un1", "kW"),
        ("Un2", "kWh"),
        ("UnSt", "kWh"),
        ("MaxLvl", "13.5"),
    ] {
        assert_eq!(attr(&out, "Z", n).as_deref(), Some(v), "{n}");
    }
    assert!(err("z = MeterDig(Un1: \"\")\n").contains("empty"));
}

const ALL: &str = "m = Memory(\"M\", Desc: \"Merker\", Type: \"analog\")\n\
                   p = PulseAt(\"P\", Pulse: \"dusk\")\n\
                   j = AutoJalousie(\"J\", Sun: on)\n\
                   t = DayTimer(\"T\", On: \"Tag\", Off: \"Nacht\")\n\
                   z = MeterDig(\"Z\", PwrN: \"Leistung\", Un1: \"kW\", Un2: \"kWh\")\n";

#[test]
fn decompile_lifts_the_settings() {
    let mut lock = Lockfile::new();
    let out = build(&base(), ALL, &mut lock);
    for scope in [DecompileScope::Full, DecompileScope::ManagedOnly] {
        let (m, _) = decompile(
            &out,
            &DecompileOptions {
                scope,
                ..Default::default()
            },
        )
        .unwrap();
        let text = m.to_text();
        for want in [
            "Desc: \"Merker\"",
            "Type: \"analog\"",
            "Pulse: \"dusk\"",
            "Sun: on",
            "On: \"Tag\"",
            "Off: \"Nacht\"",
            "PwrN: \"Leistung\"",
            "Un2: \"kWh\"",
        ] {
            assert!(text.contains(want), "{want}: {text}");
        }
    }
    // Defaults a save writes are not lifted.
    let plain = build(
        &base(),
        "m = Memory(\"M\")\np = PulseAt(\"P\")\n",
        &mut Lockfile::new(),
    );
    let plain = with_attr(
        &with_attr(&plain, "M", "Tp", Some("0")),
        "P",
        "Typ",
        Some("0"),
    );
    let (m, _) = decompile(&plain, &DecompileOptions::default()).unwrap();
    let text = m.to_text();
    assert!(
        !text.contains("Type:") && !text.contains("Pulse:"),
        "{text}"
    );
}

#[test]
fn the_diff_sees_the_settings() {
    let mut lock = Lockfile::new();
    let a = build(&base(), ALL, &mut lock);
    let b = build(&a, &ALL.replace("\"Merker\"", "\"Flag\""), &mut lock);
    let d = loxone_config::diff::diff(&a, &b);
    assert!(
        d.param_changes
            .iter()
            .any(|c| c.port_key == "Desc" && c.to.as_deref() == Some("Flag")),
        "{:?}",
        d.param_changes
    );
    use loxone_config::diff::{semantic_fingerprint, semantic_fingerprint_v11};
    assert_ne!(semantic_fingerprint(&a), semantic_fingerprint(&b));
    // An older lock's fingerprint is blind to them, so an upgrade alone
    // never reads as drift.
    assert_eq!(semantic_fingerprint_v11(&a), semantic_fingerprint_v11(&b));
}

#[test]
fn settings_only_loxone_config_knows_are_refused_by_name() {
    for (src, want) in [
        ("s = SmokeAlarm(Objects: \"x\")\n", "hidden refs"),
        ("s = Alarm(CentralOut: 2)\n", "no field"),
        ("c = CentralShade(rec: \"x\")\n", "member list"),
        ("e = EFM(StatsType: 8)\n", "statistics"),
        ("h = HeatIRoomController2(SourceCap: 3)\n", "not documented"),
        ("i = Irrigation(TRK_MAX: 50)\n", "no field"),
        ("t = TpfController(PRE: 16)\n", "not documented"),
        ("v = VirtualIn(MinTime: 1)\n", "no field"),
        ("p = Code16(Task: 1)\n", "every save"),
    ] {
        let e = err(src);
        assert!(
            e.contains("cannot be set from source") && e.contains(want),
            "{src}: {e}"
        );
    }
}

/// The energy flow monitor's units (oracle session 49): written as given,
/// carried while unbound.
#[test]
fn energy_flow_units_are_written_as_given() {
    let doc =
        LoxoneDoc::parse(&std::fs::read("examples/library/energy/energy.Loxone").unwrap()).unwrap();
    let (module, mut lock, _) = loxone_config::logic::adopt(&doc).unwrap();
    let text = module.to_text();
    let label = "EFM(\"Energiefluss\"";
    assert!(text.contains(label), "{text}");
    let src = text.replace(
        label,
        &format!("{label}, Un1: \"<v.2>W\", Un2: \"<v.1>kWh\", UnSt: \"<v>%\""),
    );
    let out = compile(&doc, &Module::parse(&src).unwrap(), &mut lock, &opts()).unwrap();
    for (n, v) in [("Un1", "<v.2>W"), ("Un2", "<v.1>kWh"), ("UnSt", "<v>%")] {
        let got = attrs(&out, "Energiefluss")
            .into_iter()
            .find(|(a, _)| a == n)
            .map(|(_, v)| loxone_config::xml::unescape(&v).into_owned());
        assert_eq!(got.as_deref(), Some(v), "{n}");
    }
    let (lifted, _) = decompile(&out, &DecompileOptions::default()).unwrap();
    assert!(lifted.to_text().contains("Un1: \"<v.2>W\""));
    assert!(err("e = EFM(Un1: \"\")\n").contains("empty"));
}

/// The settings of a gate, a window contact, a ventilation, a forecast, an
/// alarm clock and an air conditioner, as Loxone Config 17.3 stores them
/// (oracle session 104).
const HOME: &str = "d = Door(\"D\", Connection: \"controller\")\n\
                    w = JoinWindowSensor(\"W\", OpenSensor: \"handle side top\", TiltSensor: \"hinge side top\")\n\
                    v = Ventilation(\"V\", Extract: on, MaxAirflow: 55)\n\
                    f = PVProductionForecast(\"F\", MaxPower: 9.5)\n\
                    a = AlarmClock(\"A\", AckRequired: on)\n\
                    k = AcControl(\"K\", SilentFan: \"low\", DefaultFan: \"medium\", DefaultAirflow: \"position 2\")\n";

#[test]
fn the_home_blocks_take_their_settings() {
    let mut lock = Lockfile::new();
    let out = build(&base(), HOME, &mut lock);
    for (title, name, value) in [
        ("D", "CtrlType", "1"),
        ("W", "PosW", "1"),
        ("W", "PosT", "2"),
        ("V", "Exh", "true"),
        ("V", "ACR", "55"),
        ("F", "Pwr", "9.5"),
        ("A", "NeedsAck", "true"),
        ("K", "SilM", "4"),
        ("K", "DefFan", "5"),
        ("K", "DefAir", "3"),
    ] {
        assert_eq!(attr(&out, title, name).as_deref(), Some(value), "{name}");
    }
    // Decompile lifts every one of them.
    let text = decompile(
        &out,
        &DecompileOptions {
            scope: DecompileScope::Full,
            ..Default::default()
        },
    )
    .unwrap()
    .0
    .to_text();
    for setting in [
        "Connection: \"controller\"",
        "OpenSensor: \"handle side top\"",
        "TiltSensor: \"hinge side top\"",
        "Extract: on",
        "MaxAirflow: 55",
        "MaxPower: 9.5",
        "AckRequired: on",
        "SilentFan: \"low\"",
        "DefaultFan: \"medium\"",
        "DefaultAirflow: \"position 2\"",
    ] {
        assert!(text.contains(setting), "{setting}\n{text}");
    }
}

#[test]
fn a_home_block_writes_off_as_a_save_does() {
    let mut lock = Lockfile::new();
    let src = "v = Ventilation(\"V\", Extract: off)\n\
               a = AlarmClock(\"A\", AckRequired: off)\n\
               w = JoinWindowSensor(\"W\", OpenSensor: \"handle side bottom\", TiltSensor: \"handle side top\")\n";
    let out = build(&base(), src, &mut lock);
    assert_eq!(attr(&out, "V", "Exh").as_deref(), Some("false"));
    assert_eq!(attr(&out, "A", "NeedsAck"), None);
    assert_eq!(attr(&out, "W", "PosW"), None);
    assert_eq!(attr(&out, "W", "PosT").as_deref(), Some("1"));

    let e = err(
        "w = JoinWindowSensor(OpenSensor: \"handle side top\", TiltSensor: \"handle side top\")\n",
    );
    assert!(e.contains("same corner"), "{e}");
}

/// A save drops a wire into a parameter Loxone Config hides at the block's
/// settings, and keeps a value on it (oracle session 103).
#[test]
fn a_wire_into_a_hidden_parameter_is_refused() {
    let t = "t = VirtualIn(\"T\", Analog: on)\n";
    for (block, says) in [
        ("d = Door(PulseTime: t)\n", "Connection: \"controller\""),
        (
            "d = Door(Connection: \"direct\", PulsePause: t)\n",
            "Connection: \"controller\"",
        ),
        ("a = AlarmClock(Sound: t)\n", "Touch Nightlight"),
    ] {
        let e = err(&format!("{t}{block}"));
        assert!(e.contains("drops a wire") && e.contains(says), "{e}");
    }
    let mut lock = Lockfile::new();
    let ok = format!(
        "{t}d = Door(\"D\", Connection: \"controller\", PulseTime: t)\n\
         e = Door(\"E\", PulseTime: 0.7)\n"
    );
    build(&base(), &ok, &mut lock);
}

/// The settings of the newer block types joined the fingerprint in v17. A
/// lock from before reads as in sync by the older form.
#[test]
fn the_older_fingerprint_is_blind_to_the_home_settings() {
    use loxone_config::diff;
    let mut lock = Lockfile::new();
    let a = build(&base(), HOME, &mut lock);
    for (title, name) in [("D", "CtrlType"), ("V", "ACR"), ("K", "SilM")] {
        let b = with_attr(&a, title, name, Some("0"));
        assert_ne!(
            diff::semantic_fingerprint(&a),
            diff::semantic_fingerprint(&b),
            "{name}"
        );
        assert_eq!(
            diff::semantic_fingerprint_v16(&a),
            diff::semantic_fingerprint_v16(&b),
            "{name}"
        );
    }
}

/// The rows of the block titled `title`, as `Name="value"` lists.
fn rows(doc: &LoxoneDoc, title: &str, name: &str) -> Vec<String> {
    let objects = doc.objects();
    let o = objects.iter().find(|o| o.title.as_deref() == Some(title));
    let el = doc.element_at(&o.unwrap().path).unwrap();
    el.child_elements()
        .filter(|c| c.name == name)
        .map(|c| {
            let attrs: Vec<String> = c
                .attrs
                .iter()
                .filter(|a| a.name != "Id")
                .map(|a| format!("{}={}", a.name, a.value))
                .collect();
            attrs.join(" ")
        })
        .collect()
}

/// `doc` with a row's attribute changed or removed.
fn with_cell(
    doc: &LoxoneDoc,
    title: &str,
    row: usize,
    name: &str,
    value: Option<&str>,
) -> LoxoneDoc {
    use loxone_config::xml::Node;
    let mut doc = doc.clone();
    let objects = doc.objects();
    let o = objects.iter().find(|o| o.title.as_deref() == Some(title));
    let path = o.unwrap().path.clone();
    let el = doc.element_at_mut(&path).unwrap();
    let row = el
        .children
        .iter_mut()
        .filter_map(|c| match c {
            Node::Element(e) if e.name == "Load" || e.name == "State" => Some(e),
            _ => None,
        })
        .nth(row)
        .unwrap();
    match value {
        Some(v) => row.set_attr(name, v),
        None => {
            row.remove_attr(name);
        }
    }
    doc
}

fn lifted(doc: &LoxoneDoc) -> String {
    let full = DecompileOptions {
        scope: DecompileScope::Full,
        ..Default::default()
    };
    decompile(doc, &full).unwrap().0.to_text()
}

/// The tables of a load manager, an energy manager and a status monitor, as
/// Loxone Config 17.3 stores them (oracle session 105).
const TABLES: &str = "l = LoadShed(\"L\", Mode: \"peak\", ShedDelay: 5%, Load1: \"Oven\", Power1: 3, MaxOff1: 10min, MinOn1: 2min, Load2: \"Car\", Power2: 11, Analog2: on, MinPower2: 1.4, Analog3: off)\n\
     e = EnergyManager2(\"E\", Load1: \"Boiler\", Power1: 3, DailyRun1: 2h, Until1: \"18:00\", Load2: \"Pool\", MinRun2: 10min, Analog2: on, Until2: \"sunset\", PrepTime2: 0)\n\
     s = StatusMonitor(\"S\", State1: \"Open\", Value1: 1, Color1: \"255,0,0\", State3: \"Closed\", Value3: 0)\n";

#[test]
fn a_table_is_written_as_a_save_does() {
    let mut lock = Lockfile::new();
    let out = build(&base(), TABLES, &mut lock);
    let l = rows(&out, "L", "Load");
    assert_eq!(l.len(), 12);
    assert_eq!(l[0], "nm=Oven pwr=3 maxOff=600 minOn=120");
    assert_eq!(l[1], "ioIdx=1 nm=Car pwr=11 minP=1.4 an=true anc=true");
    assert_eq!(l[2], "ioIdx=2 pwr=0 anc=true");
    assert_eq!(l[11], "ioIdx=11 pwr=0");
    let e = rows(&out, "E", "Load");
    assert_eq!(e.len(), 12);
    assert_eq!(
        e[0],
        "Na=Boiler Ncu=true OIdx=0 MDay=7200 MaxPwr=3 RT=60 tpR=21"
    );
    assert_eq!(e[1], "Na=Pool Ncu=true An=true Anc=true OIdx=1 MinRt=600");
    assert_eq!(e[2], "Na= OIdx=2 RT=60");
    let s = rows(&out, "S", "State");
    assert_eq!(s.len(), 11);
    assert_eq!(s[0], "Na=Open OIdx=0 Val=1 Cl=255,0,0");
    assert_eq!(s[1], "Na= OIdx=1 Cl=141,255,112");
    assert_eq!(s[2], "Na=Closed OIdx=2 Val=0 Cl=141,255,112");
    // The peak modes start with an interval of 15 minutes, as in the pane.
    assert_eq!(attr(&out, "L", "pmI").as_deref(), Some("900000"));
    assert_eq!(attr(&out, "L", "pmLd").as_deref(), Some("5"));

    // The ids of the rows are in the lock: a second build is the same file.
    let again = build(&out, TABLES, &mut lock);
    assert_eq!(out.to_bytes(), again.to_bytes());
    let fresh = build(&base(), TABLES, &mut lock);
    assert_eq!(out.to_bytes(), fresh.to_bytes());

    let text = lifted(&out);
    for cell in [
        "Mode: \"peak\"",
        "Interval: 15min",
        "Load1: \"Oven\"",
        "MaxOff1: 10min",
        "Analog2: on",
        "MinPower2: 1.4",
        "Analog3: off",
        "DailyRun1: 2h",
        "Until1: \"18:00\"",
        "MinRun2: 10min",
        "State1: \"Open\"",
        "Color1: \"255,0,0\"",
        "Value3: 0",
    ] {
        assert!(text.contains(cell), "{cell}\n{text}");
    }
    for absent in ["Load3", "Power3", "Color3", "PrepTime1", "Until2", "State2"] {
        assert!(!text.contains(absent), "{absent}\n{text}");
    }
}

/// The table's order is its priority. A row moved in Loxone Config stays
/// where it is, and the source still finds it by its terminal.
#[test]
fn a_moved_row_stays_where_loxone_config_put_it() {
    use loxone_config::xml::Node;
    let mut lock = Lockfile::new();
    let mut saved = build(&base(), TABLES, &mut lock);
    let objects = saved.objects();
    let o = objects.iter().find(|o| o.title.as_deref() == Some("L"));
    let path = o.unwrap().path.clone();
    let el = saved.element_at_mut(&path).unwrap();
    let at: Vec<usize> = (0..el.children.len())
        .filter(|i| matches!(&el.children[*i], Node::Element(e) if e.name == "Load"))
        .collect();
    el.children.swap(at[0], at[1]);
    let out = build(
        &saved,
        &TABLES.replace("Power2: 11", "Power2: 7.4"),
        &mut lock,
    );
    let l = rows(&out, "L", "Load");
    assert_eq!(l[0], "ioIdx=1 nm=Car pwr=7.4 minP=1.4 an=true anc=true");
    assert_eq!(l[1], "nm=Oven pwr=3 maxOff=600 minOn=120");
}

/// Loxone Config fills a cell from the connected object until it is set by
/// hand. That is no setting.
#[test]
fn a_cell_loxone_config_filled_is_not_lifted() {
    use loxone_config::diff;
    let mut lock = Lockfile::new();
    let out = build(&base(), TABLES, &mut lock);
    let guessed = with_cell(&out, "L", 4, "an", Some("true"));
    let guessed = with_cell(&guessed, "E", 4, "Na", Some("Heat pump"));
    let text = lifted(&guessed);
    assert!(!text.contains("Analog5"), "{text}");
    assert!(!text.contains("Heat pump"), "{text}");
    assert_eq!(
        diff::semantic_fingerprint(&out),
        diff::semantic_fingerprint(&guessed)
    );
    // A cell set by hand is a change, which the older fingerprint is blind to.
    let changed = with_cell(&out, "E", 0, "MaxPwr", Some("4"));
    assert_ne!(
        diff::semantic_fingerprint(&out),
        diff::semantic_fingerprint(&changed)
    );
    assert_eq!(
        diff::semantic_fingerprint_v16(&out),
        diff::semantic_fingerprint_v16(&changed)
    );
}

#[test]
fn a_wrong_cell_is_refused() {
    for (src, says) in [
        ("s = StatusMonitor(Color1: \"red\")\n", "is not a color"),
        ("s = StatusMonitor(Color1: \"256,0,0\")\n", "is not a color"),
        ("s = StatusMonitor(Value1: \"abc\")\n", "is not a number"),
        ("l = LoadShed(Power1: \"a lot\")\n", "is not a number"),
        ("l = LoadShed(Analog1: 1)\n", "is not on or off"),
        ("l = LoadShed(Load13: \"x\")\n", "unknown port `Load13`"),
        ("e = EnergyManager2(Until1: 18:00)\n", "`Until1: \"18:00\"`"),
        ("e = EnergyManager2(Until1: \"18:30\")\n", "is not a choice"),
    ] {
        let e = err(src);
        assert!(e.contains(says), "{src}{e}");
    }
}

/// The texts and choices of the mail, the call and the spot prices.
#[test]
fn messages_and_prices_come_from_source() {
    let mut lock = Lockfile::new();
    let src = "m = MailGen(\"M\", Recipient: \"a@example.org\", Subject: \"Door <v1>\", Message: \"Open\")\n\
               c = CallGen(\"C\", Phone: \"0043\", Language: \"german\", Message: \"Hello\")\n\
               d = CallGen(\"D\", Phone: \"0043\", Language: \"standard\")\n\
               p = SpotOpt(\"P\", Prices: \"spot market\", Market: \"AT\", MarketInterval: \"15 min\", Formula: \"I1*1.2\")\n";
    let out = build(&base(), src, &mut lock);
    for (title, name, value) in [
        ("M", "Rcp", Some("a@example.org")),
        ("M", "Sbj", Some("Door <v1>")),
        ("M", "Msg", Some("Open")),
        ("C", "Tel", Some("0043")),
        ("C", "Lng", Some("1")),
        ("D", "Lng", None),
        ("P", "Mod", Some("2")),
        ("P", "EpxM", Some("AT")),
        ("P", "Int", Some("2")),
        ("P", "Fm", Some("I1*1.2")),
    ] {
        let o = out.objects();
        let o = o.iter().find(|o| o.title.as_deref() == Some(title));
        let el = out.element_at(&o.unwrap().path).unwrap();
        assert_eq!(el.attr_decoded(name).as_deref(), value, "{title}.{name}");
    }
    let text = lifted(&out);
    for setting in [
        "Language: \"german\"",
        "Prices: \"spot market\"",
        "Subject: \"Door <v1>\"",
    ] {
        assert!(text.contains(setting), "{setting}\n{text}");
    }
}

const VALUES: &str = "t = TextGenerator(\"T\", Text: \"Now <v1.1>\", Text1: \"one\", Text4: \"four\", TriggerDelay: 2s)\n\
                      s = StepSel(\"S\", Name1: \"Low\", Name16: \"Top\", OffName: \"Off\", Desc: \"Fan\")\n";

/// The texts of a text generator count from its first output, `Txt`, the
/// attributes from 1: `Text1:` is what `Txt1` puts out, stored as `Text2=`.
#[test]
fn text_generator_and_step_selector_take_their_texts() {
    use loxone_config::diff;
    let mut lock = Lockfile::new();
    let out = build(&base(), VALUES, &mut lock);
    for (title, name, value) in [
        ("T", "Text", Some("Now <v1.1>")),
        ("T", "Text2", Some("one")),
        ("T", "Text3", None),
        ("T", "Text5", Some("four")),
        ("S", "T1", Some("Low")),
        ("S", "T16", Some("Top")),
        ("S", "T17", Some("Off")),
        ("S", "Desc", Some("Fan")),
    ] {
        let o = out.objects();
        let o = o.iter().find(|o| o.title.as_deref() == Some(title));
        let el = out.element_at(&o.unwrap().path).unwrap();
        assert_eq!(el.attr_decoded(name).as_deref(), value, "{title}.{name}");
    }
    // A save writes the empty texts too. They are no settings.
    let saved = with_attr(&out, "T", "Text3", Some(""));
    let text = lifted(&saved);
    assert!(text.contains("Text4: \"four\""), "{text}");
    assert!(!text.contains("Text2:"), "{text}");
    // A changed text is drift, which the older fingerprint is blind to.
    let changed = with_attr(&out, "T", "Text2", Some("two"));
    assert_ne!(
        diff::semantic_fingerprint(&out),
        diff::semantic_fingerprint(&changed)
    );
    assert_eq!(
        diff::semantic_fingerprint_v17(&out),
        diff::semantic_fingerprint_v17(&changed)
    );
}

const HOUSE: &str = "w = Wallbox(\"W\", PwrN: \"Power\", Un1: \"<v.2>kW\", MinPower: 4.2, MaxPower: 22, Desc: \"Car\")\n\
                     p = Ping(\"P\", Address: \"192.0.2.1\", StartDelay: 30)\n\
                     c = AlarmChain(\"C\", AlarmText: \"Fire: <vt1>\", EmergencyText: \"Help\")\n\
                     h = Heatmixer2(\"H\", Controller: \"heating\")\n\
                     l = Leaf(\"L\", Extract: on)\n\
                     r = RoofWindow(\"R\")\n\
                     g = CentralRoofwindow(\"G\")\n\
                     g.members = (r)\n";

/// The settings of the house blocks, each on the attribute that Loxone
/// Config 17.3 keeps it on (oracle session 107), and the members of the
/// newer central blocks.
#[test]
fn house_blocks_take_their_settings_and_members() {
    use loxone_config::diff;
    let mut lock = Lockfile::new();
    let out = build(&base(), HOUSE, &mut lock);
    for (title, name, value) in [
        ("W", "PwrN", Some("Power")),
        ("W", "Un1", Some("<v.2>kW")),
        ("W", "P1", Some("4.2")),
        ("W", "P2", Some("22")),
        ("P", "Addr", Some("192.0.2.1")),
        ("P", "WaitAfterRestart", Some("30")),
        ("C", "AT", Some("Fire: <vt1>")),
        ("C", "EST", Some("Help")),
        ("H", "Cool", Some("1")),
        ("L", "Exh", Some("true")),
    ] {
        let o = out.objects();
        let o = o.iter().find(|o| o.title.as_deref() == Some(title));
        let el = out.element_at(&o.unwrap().path).unwrap();
        assert_eq!(el.attr_decoded(name).as_deref(), value, "{title}.{name}");
    }
    let window = out
        .objects()
        .into_iter()
        .find(|o| o.title.as_deref() == Some("R"))
        .unwrap();
    assert_eq!(attr(&out, "G", "rec"), Some(window.uuid));
    // A changed text or member list is drift, which the older fingerprint is
    // blind to.
    for changed in [
        with_attr(&out, "C", "AT", Some("Water")),
        with_attr(&out, "G", "rec", None),
    ] {
        assert_ne!(
            diff::semantic_fingerprint(&out),
            diff::semantic_fingerprint(&changed)
        );
        assert_eq!(
            diff::semantic_fingerprint_v18(&out),
            diff::semantic_fingerprint_v18(&changed)
        );
    }
}

/// Loxone Config writes the window type as a second `Type=` on the element.
/// A compile onto such a base keeps it, and the block keeps its own type.
#[test]
fn a_window_keeps_its_window_type() {
    let mut lock = Lockfile::new();
    let out = build(&base(), HOUSE, &mut lock);
    let typed = with_attr(&out, "R", "Type#2", Some("4"));
    let bytes = String::from_utf8(typed.to_bytes()).unwrap();
    assert!(bytes.contains(" Type=\"4\""), "{bytes}");
    assert!(!bytes.contains("Type#2"));
    let typed = LoxoneDoc::parse(bytes.as_bytes()).unwrap();
    let wider = HOUSE.replace("(\"R\")", "(\"R\", OpenTime: 50s)");
    let again = build(&typed, &wider, &mut lock);
    assert_eq!(attr(&again, "R", "Type").as_deref(), Some("RoofWindow"));
    assert_eq!(attr(&again, "R", "Type#2").as_deref(), Some("4"));
}

/// A setting named like a port of its block could not be told from it.
#[test]
fn no_setting_has_the_name_of_a_port() {
    use loxone_config::{connectors, port_names};
    for t in connectors::BUILTIN_TYPES {
        let ports = connectors::builtin(t).unwrap();
        for p in connectors::attr_params(t) {
            assert!(
                !ports
                    .iter()
                    .any(|c| port_names::name_of(t, c.key) == p || c.key == p),
                "{t}.{p}"
            );
        }
    }
}

/// The settings of the climate controller, the alarms and the irrigation,
/// each with the attribute a save writes (oracle session 128).
const CLIMATE: &str = "\
k = HeatIRoomController2(\"K\", AllSources: on, PwmOutputs: on, SingleComfort: on, NoMonitoring: on, Surplus: \"heating\")
a = Alarm(\"A\", Messages: 100, StartDelay: 10, SuppressOutputs: on)
s = SmokeAlarm(\"S\", Messages: 20)
i = Irrigation(\"I\", Messages: 50)
";

/// The attributes `names` of the object titled `title`.
fn values(doc: &LoxoneDoc, title: &str, names: &[&str]) -> Vec<Option<String>> {
    let objects = doc.objects();
    let o = objects
        .iter()
        .find(|o| o.title.as_deref() == Some(title))
        .unwrap();
    let el = doc.element_at(&o.path).unwrap();
    names
        .iter()
        .map(|n| el.attr_decoded(n).map(|v| v.into_owned()))
        .collect()
}

#[test]
fn climate_alarm_and_irrigation_settings_are_written_as_a_save_writes_them() {
    let out = build(&base(), CLIMATE, &mut Lockfile::new());
    let some =
        |v: &[&str]| -> Vec<Option<String>> { v.iter().map(|v| Some(v.to_string())).collect() };
    let climate = ["AllS", "AQDig", "ComfHC", "DMtc", "ExT"];
    assert_eq!(
        values(&out, "K", &climate),
        some(&["true", "true", "true", "true", "1"])
    );
    let alarm = ["Entries", "WaitAfterRestart", "SuppressQ"];
    assert_eq!(values(&out, "A", &alarm), some(&["100", "10", "true"]));
    assert_eq!(values(&out, "S", &["Entries"]), some(&["20"]));
    assert_eq!(values(&out, "I", &["TRK_NE"]), some(&["50"]));

    // An unticked box and a delay of 0 have no attribute.
    let off = "k = HeatIRoomController2(\"K\", AllSources: off, SingleComfort: off, Surplus: \"none\")\n\
               a = Alarm(\"A\", StartDelay: 0, SuppressOutputs: off)\n";
    let out = build(&base(), off, &mut Lockfile::new());
    assert_eq!(
        values(&out, "K", &climate),
        [None, None, None, None, Some("0".to_string())]
    );
    assert_eq!(values(&out, "A", &alarm), [None, None, None]);

    // The smoke alarm has neither of the two.
    assert!(err("s = SmokeAlarm(StartDelay: 10)\n").contains("unknown port `StartDelay`"));
}

#[test]
fn the_hint_text_is_written_lifted_and_kept_short() {
    let src = "p = PushButton(\"P\", Hint: \"Nur bei <Regen> & \\\"Wind\\\"\")\n\
               w = StateV(\"W\", Desc: \"Wetter\", Hint: \"Vom Dach\")\n";
    let out = build(&base(), src, &mut Lockfile::new());
    assert_eq!(
        values(&out, "P", &["NTXT"]),
        [Some("Nur bei <Regen> & \"Wind\"".to_string())]
    );
    assert_eq!(
        values(&out, "W", &["Desc", "NTXT"]),
        [Some("Wetter".to_string()), Some("Vom Dach".to_string())]
    );
    let (module, mut lock, _) = loxone_config::logic::adopt(&out).unwrap();
    let text = module.to_text();
    assert!(text.contains("Hint: \"Vom Dach\""), "{text}");
    let again = build(&out, &text, &mut lock);
    assert_eq!(out.to_bytes(), again.to_bytes());

    let long = |n: usize| format!("p = PushButton(\"P\", Hint: \"{}\")\n", "ä".repeat(n));
    build(&base(), &long(500), &mut Lockfile::new());
    let e = err(&long(501));
    assert!(
        e.contains("501 characters") && e.contains("up to 500"),
        "{e}"
    );
    // A gate has no app entry.
    assert!(err("g = And(Hint: \"x\")\n").contains("unknown port `Hint`"));
}

#[test]
fn an_empty_hint_or_name_takes_the_text_away() {
    let with = "w = StateV(\"W\", Desc: \"Wetter\", Hint: \"Vom Dach\")\n";
    let mut lock = Lockfile::new();
    let first = build(&base(), with, &mut lock);
    // Left out, both stay as they are.
    let kept = build(&first, "w = StateV(\"W\")\n", &mut lock.clone());
    assert_eq!(
        values(&kept, "W", &["Desc", "NTXT"]),
        [Some("Wetter".to_string()), Some("Vom Dach".to_string())]
    );
    let gone = build(
        &first,
        "w = StateV(\"W\", Desc: \"\", Hint: \"\")\n",
        &mut lock,
    );
    assert_eq!(values(&gone, "W", &["Desc", "NTXT"]), [None, None]);
    let again = build(
        &gone,
        "w = StateV(\"W\", Desc: \"\", Hint: \"\")\n",
        &mut lock,
    );
    assert_eq!(gone.to_bytes(), again.to_bytes());
}

#[test]
fn a_new_meter_shows_its_power_in_kw() {
    let src = "a = MeterDig(\"A\")\nb = MeterDig(\"B\", Un1: \"<v.1>W\")\n";
    let mut lock = Lockfile::new();
    let out = build(&base(), src, &mut lock);
    assert_eq!(values(&out, "A", &["Un1"]), [Some("<v.3>kW".to_string())]);
    assert_eq!(values(&out, "B", &["Un1"]), [Some("<v.1>W".to_string())]);
    // A meter that exists keeps what it has, also nothing.
    let xml = String::from_utf8(out.to_bytes()).unwrap();
    let bare = xml.replace(" Un1=\"&lt;v.3&gt;kW\"", "");
    assert_ne!(bare, xml);
    let bare = LoxoneDoc::parse(bare.as_bytes()).unwrap();
    let again = build(&bare, src, &mut lock);
    assert_eq!(values(&again, "A", &["Un1"]), [None]);
}

#[test]
fn decompile_states_the_house_settings_only_where_they_differ() {
    let out = build(&base(), CLIMATE, &mut Lockfile::new());
    let (module, mut lock, _) = loxone_config::logic::adopt(&out).unwrap();
    let text = module.to_text();
    for want in [
        "AllSources: on",
        "Surplus: \"heating\"",
        "Messages: 100",
        "StartDelay: 10",
        "SuppressOutputs: on",
        "Messages: 50",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    let again = build(&out, &text, &mut lock);
    assert_eq!(out.to_bytes(), again.to_bytes());

    // What a save gives a new block is not stated.
    let plain =
        "k = HeatIRoomController2(\"K\", Surplus: \"both\")\na = Alarm(\"A\", Messages: 40)\n";
    let out = build(&base(), plain, &mut Lockfile::new());
    let text = loxone_config::logic::adopt(&out).unwrap().0.to_text();
    assert!(
        !text.contains("Surplus") && !text.contains("Messages"),
        "{text}"
    );
}

#[test]
fn an_older_fingerprint_is_blind_to_the_house_settings() {
    use loxone_config::diff::{diff, semantic_fingerprint, semantic_fingerprint_v20};
    let mut lock = Lockfile::new();
    let a = build(&base(), CLIMATE, &mut lock);
    for (from, to, key) in [
        ("Surplus: \"heating\"", "Surplus: \"cooling\"", "Surplus"),
        ("StartDelay: 10", "StartDelay: 20", "StartDelay"),
        ("\"S\", Messages: 20", "\"S\", Messages: 21", "Messages"),
        ("Messages: 50", "Messages: 50, Hint: \"x\"", "Hint"),
        ("Messages: 50", "Messages: 50, VisuPwd: on", "VisuPwd"),
        ("Messages: 50", "Messages: 50, Desc: \"x\"", "Desc"),
    ] {
        let src = CLIMATE.replacen(from, to, 1);
        assert_ne!(src, CLIMATE);
        let b = build(&a, &src, &mut lock.clone());
        let d = diff(&a, &b);
        assert!(
            d.param_changes.iter().any(|c| c.port_key == key),
            "{key}: {d:?}"
        );
        assert_ne!(semantic_fingerprint(&a), semantic_fingerprint(&b), "{key}");
        assert_eq!(
            semantic_fingerprint_v20(&a),
            semantic_fingerprint_v20(&b),
            "{key}"
        );
    }
}

/// A save writes `opMode="0"`, so on a saved file the mode is replaced and
/// not added. The peak modes get their interval there too.
#[test]
fn a_peak_mode_gets_its_interval_on_a_saved_load_manager() {
    let mut lock = Lockfile::new();
    let bare = build(&base(), "l = LoadShed(\"L\")\n", &mut lock);
    for (saved, mode, interval) in [
        ("0", "peak", Some("900000")),
        ("0", "peak and overload", Some("900000")),
        ("0", "overload", None),
        // Set to 0 by hand in a peak mode, and left there.
        ("1", "peak and overload", None),
    ] {
        let mut doc = bare.clone();
        let o = doc
            .objects()
            .into_iter()
            .find(|o| o.title.as_deref() == Some("L"))
            .unwrap();
        doc.element_at_mut(&o.path)
            .unwrap()
            .set_attr("opMode", saved);
        let src = format!("l = LoadShed(\"L\", Mode: \"{mode}\")\n");
        let out = build(&doc, &src, &mut lock.clone());
        assert_eq!(
            attr(&out, "L", "pmI").as_deref(),
            interval,
            "{saved} {mode}"
        );
        if interval.is_some() {
            let names = names(&out, "L");
            let at = names.iter().position(|n| n == "opMode").unwrap();
            assert_eq!(names[at + 1], "pmI", "{names:?}");
        }
    }
}

/// Without its rows a block has no place for a cell, and the value must not
/// get lost without a word.
#[test]
fn a_cell_without_a_row_is_an_error() {
    let mut lock = Lockfile::new();
    let mut doc = build(&base(), "l = LoadShed(\"L\")\n", &mut lock);
    let o = doc
        .objects()
        .into_iter()
        .find(|o| o.title.as_deref() == Some("L"))
        .unwrap();
    let el = doc.element_at_mut(&o.path).unwrap();
    el.children
        .retain(|n| !matches!(n, loxone_config::xml::Node::Element(e) if e.name == "Load"));
    let src = module("l = LoadShed(\"L\", Load3: \"Boiler\")\n");
    let e = compile(&doc, &src, &mut lock, &opts())
        .unwrap_err()
        .to_string();
    assert!(e.contains("`Load3:` has no row"), "{e}");
}
