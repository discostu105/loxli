//! What the app changed in a block goes into source (`loxli config merge`):
//! title, parameters, settings, room, category and switching times. Each test
//! compiles a small house, changes the compiled config as the app does, and
//! merges.

use loxone_config::logic::{CompileOptions, Module, RuleMerge, compile, merge_rules};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

const KITCHEN: &str = "00000010-0000-0000-ffff000000000001";
const GARDEN: &str = "00000013-0000-0000-ffff000000000001";
const LIGHT: &str = "00000020-0000-0000-ffff000000000001";
const SWITCH: &str = "00000030-0000-0000-ffff000000000001";

/// Two rooms, a category, the built-in modes, a mode of its own and one
/// virtual input.
fn house() -> String {
    let days = [
        "Feiertag",
        "Urlaub",
        "Freier Tag",
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
        "Sonntag",
    ];
    let modes: String = (1..)
        .zip(days)
        .map(|(n, t)| {
            let number = match n {
                1 => String::new(),
                n => format!(" Mode=\"{}\"", n - 1),
            };
            format!(
                "\t\t\t<C Type=\"Mode\" V=\"178\" U=\"00000000-0000-{n:04x}-1500000000000000\" Title=\"{t}\" WF=\"16384\"{number}/>\r\n"
            )
        })
        .collect();
    format!(
        "<ControlList Version=\"283\" NextObj=\"50\" NextConst=\"1\" NextNote=\"1\" NextMem=\"1\">\r\n\
         \t<C Type=\"Document\" V=\"17031112\" U=\"00000001-0000-0000-ffff000000000001\" Title=\"Haus\" ConfigVersion=\"17031112\">\r\n\
         \t\t<C Type=\"ModeCaption\" V=\"179\" U=\"00000007-0000-0000-ffff000000000001\" Title=\"Betriebsmodi\">\r\n\
         {modes}\
         \t\t\t<C Type=\"Mode\" V=\"178\" U=\"00000008-0000-0000-ffff000000000001\" Title=\"Party\" WF=\"16384\" Mode=\"-1\"/>\r\n\
         \t\t</C>\r\n\
         \t\t<C Type=\"CategoryCaption\" V=\"179\" U=\"00000002-0000-0000-ffff000000000001\" Title=\"Kategorien\" WF=\"16384\">\r\n\
         \t\t\t<C Type=\"Category\" V=\"179\" U=\"{LIGHT}\" Title=\"Beleuchtung\" WF=\"16384\"/>\r\n\
         \t\t</C>\r\n\
         \t\t<C Type=\"PlaceCaption\" V=\"179\" U=\"00000003-0000-0000-ffff000000000001\" Title=\"Räume\" WF=\"16384\">\r\n\
         \t\t\t<C Type=\"Place\" V=\"179\" U=\"{KITCHEN}\" Title=\"Küche\" WF=\"16384\"/>\r\n\
         \t\t\t<C Type=\"Place\" V=\"179\" U=\"{GARDEN}\" Title=\"Garten\" WF=\"16384\"/>\r\n\
         \t\t</C>\r\n\
         \t\t<C Type=\"VirtualInCaption\" V=\"179\" U=\"00000004-0000-0000-ffff000000000001\" Title=\"Virtuelle Eingänge\">\r\n\
         \t\t\t<C Type=\"VirtualIn\" V=\"175\" U=\"{SWITCH}\" Title=\"Schalter\" Nio=\"1\" WF=\"16384\" Analog=\"false\">\r\n\
         \t\t\t\t<Co K=\"Q\" U=\"00000031-0000-0000-ffff000000000001\"/>\r\n\
         \t\t\t\t<IoData Visu=\"true\" Cr=\"{LIGHT}\" Pr=\"{KITCHEN}\"/>\r\n\
         \t\t\t</C>\r\n\
         \t\t</C>\r\n\
         \t\t<C Type=\"Program\" V=\"175\" U=\"00000009-0000-0000-ffff000000000001\" Title=\"Programm\">\r\n\
         \t\t\t<C Type=\"Page\" V=\"175\" U=\"00000006-0000-0000-ffff000000000001\" Title=\"Regeln\"></C>\r\n\
         \t\t</C>\r\n\
         \t</C>\r\n\
         </ControlList>\r\n"
    )
}

fn opts() -> CompileOptions {
    CompileOptions {
        machine: parse_serial("504F94112233").unwrap(),
        mint_time_unix: 1_767_225_600,
        page_title: Some("Regeln".into()),
        allow_removals: false,
        accept_version: None,
        relayout: Vec::new(),
    }
}

fn parse(xml: &str) -> LoxoneDoc {
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
}

/// A project that was just pushed: the config it compiled to, and its lock.
struct Project {
    source: String,
    base: String,
    lock: Lockfile,
}

fn project(source: &str) -> Project {
    let module = Module::from_fragments([Module::parse_fragment(source).unwrap()]);
    assert_eq!(module.to_text(), source, "the test's source is not in fmt");
    let mut lock = Lockfile::new();
    let out = compile(&parse(&house()), &module, &mut lock, &opts()).unwrap();
    Project {
        source: source.into(),
        base: String::from_utf8(out.to_bytes()).unwrap(),
        lock,
    }
}

impl Project {
    /// `base` with each `from` of the element that starts with `start`
    /// replaced.
    fn app(&self, title: &str, edits: &[(&str, &str)]) -> String {
        let at = self.base.find(&format!("Title=\"{title}\"")).unwrap();
        let start = self.base[..at].rfind("<C ").unwrap();
        let end = start + self.base[start..].find("</C>").unwrap();
        let mut block = self.base[start..end].to_string();
        for (from, to) in edits {
            assert!(block.contains(from), "{from} in {block}");
            block = block.replacen(from, to, 1);
        }
        format!("{}{block}{}", &self.base[..start], &self.base[end..])
    }

    fn merge_source(&self, source: &str, live: &str) -> loxone_config::Result<RuleMerge> {
        let sources = [("haus.loxl".into(), source.to_string())];
        let (base, live) = (parse(&self.base), parse(live));
        merge_rules(&sources, &base, &live, &self.lock, &opts())
    }

    /// Merge, and check that the source says exactly what runs.
    fn merged(&self, live: &str) -> (String, Vec<(String, Vec<String>)>) {
        let m = self.merge_source(&self.source, live).unwrap();
        assert_eq!(String::from_utf8(m.out.clone()).unwrap(), live);
        let text = m.files.first().map_or(&self.source, |(_, t)| t).clone();
        let module = Module::from_fragments([Module::parse_fragment(&text).unwrap()]);
        assert_eq!(module.to_text(), text);
        (text, m.settings)
    }

    fn refused(&self, source: &str, live: &str) -> String {
        self.merge_source(source, live).unwrap_err().to_string()
    }
}

fn lines(slug: &str, lines: &[&str]) -> Vec<(String, Vec<String>)> {
    let lines = lines.iter().map(|l| l.to_string()).collect();
    vec![(slug.to_string(), lines)]
}

const PUMP: &str = "puls = PulseAt(
\t\"Pumpe\",
\tVisu: on,
\tTime: 5min, # long enough
)
";

#[test]
fn a_parameter_the_app_changed_goes_into_the_source() {
    let p = project(PUMP);
    let live = p.app("Pumpe", &[("Def=\"300\"", "Def=\"90\"")]);
    let (text, settings) = p.merged(&live);
    assert_eq!(text, PUMP.replace("5min", "90s"));
    assert_eq!(settings, lines("puls", &["Time: 5min → 90s"]));
}

#[test]
fn a_title_and_the_app_settings_go_into_the_source() {
    let p = project("puls = PulseAt(\"Pumpe\", Visu: on)\n");
    let live = p.app(
        "Pumpe",
        &[
            ("Title=\"Pumpe\"", "Title=\"Umwälzpumpe\""),
            (
                "Visu=\"true\"",
                "Visu=\"true\" VisuPwd=\"true\" Rating=\"4\"",
            ),
        ],
    );
    let (text, settings) = p.merged(&live);
    assert_eq!(
        text,
        "puls = PulseAt(\"Umwälzpumpe\", Visu: on, VisuPwd: on, Rating: 4)\n"
    );
    assert_eq!(settings[0].1[0], "title \"Pumpe\" → \"Umwälzpumpe\"");
}

#[test]
fn a_room_goes_into_the_statement_that_names_it() {
    let p = project("puls = PulseAt(\"Pumpe\", Visu: on)\n\npuls.room = \"Küche\"\n");
    let live = p.app("Pumpe", &[(KITCHEN, GARDEN)]);
    let (text, settings) = p.merged(&live);
    assert_eq!(text, p.source.replace("Küche", "Garten"));
    assert_eq!(settings, lines("puls", &["room: \"Küche\" → \"Garten\""]));
}

/// One block leaves a bulk statement, and the statement below it moves.
#[test]
fn a_room_leaves_its_bulk_statement() {
    let p = project(
        "puls = PulseAt(\"Pumpe\", Visu: on)
eins = Memory(\"Eins\", Visu: on)
zwei = Memory(\"Zwei\", Visu: on)

(puls, eins, zwei).room = \"Küche\"
(eins, zwei).category = \"Beleuchtung\"
",
    );
    let live = p.app("Pumpe", &[(KITCHEN, GARDEN)]);
    let (text, settings) = p.merged(&live);
    assert_eq!(
        text,
        p.source.replace(
            "(puls, eins, zwei).room = \"Küche\"\n",
            "puls.room = \"Garten\"\n(eins, zwei).room = \"Küche\"\n"
        )
    );
    assert_eq!(settings, lines("puls", &["room: \"Küche\" → \"Garten\""]));
}

#[test]
fn a_block_without_a_room_gets_a_statement() {
    let p = project("puls = PulseAt(\"Pumpe\", Visu: on)\n");
    let room = format!("Visu=\"true\" Pr=\"{GARDEN}\"");
    let live = p.app("Pumpe", &[("Visu=\"true\"", &room)]);
    let (text, settings) = p.merged(&live);
    assert_eq!(text, format!("{}\npuls.room = \"Garten\"\n", p.source));
    assert_eq!(settings, lines("puls", &["room: none → \"Garten\""]));
}

#[test]
fn what_the_app_changed_on_an_extern_goes_into_its_statements() {
    let p = project(&format!(
        "extern schalter = VirtualIn(uuid: \"{SWITCH}\")\n\nschalter.title = \"Taster\"\nschalter.room = \"Küche\"\n"
    ));
    let live = p.app(
        "Taster",
        &[
            ("Title=\"Taster\"", "Title=\"Lichttaster\""),
            (KITCHEN, GARDEN),
        ],
    );
    let (text, _) = p.merged(&live);
    let new = p.source.replace("Taster", "Lichttaster");
    assert_eq!(text, new.replace("Küche", "Garten"));
}

const TIMES: &str = "schedule abend
\t# the garden lights
\tweekdays 17:00-22:00 # work days
\tweekend 16:00-23:00
end

uhr = DayTimer(\"Zeituhr\", Visu: on)

uhr.schedule = abend
";

/// The app sends all times of a timer: one entry less on Monday to Friday,
/// other times on Sunday.
fn sunday(p: &Project) -> String {
    p.app(
        "Zeituhr",
        &[(
            "From=\"960\" To=\"1380\" Ix=\"6\"",
            "From=\"600\" To=\"1380\" Ix=\"6\" NeedActivate=\"true\"",
        )],
    )
}

#[test]
fn switching_times_go_into_the_schedule() {
    let p = project(TIMES);
    let (text, settings) = p.merged(&sunday(&p));
    assert_eq!(
        text,
        TIMES.replace(
            "\tweekend 16:00-23:00\n",
            "\tsat 16:00-23:00\n\tsun 10:00-23:00 activate\n"
        )
    );
    assert_eq!(
        settings,
        lines(
            "uhr",
            &[
                "- weekend 16:00-23:00",
                "+ sat 16:00-23:00",
                "+ sun 10:00-23:00 activate"
            ]
        )
    );
}

#[test]
fn a_timer_without_a_schedule_keeps_the_times_of_the_app() {
    let p = project("uhr = DayTimer(\"Zeituhr\", Visu: on)\n");
    let live = p.app(
        "Zeituhr",
        &[(
            "<Entry To=\"1440\" Ix=\"4\" V=\"1\"/>",
            "<Entry To=\"600\" Ix=\"4\" V=\"1\"/>",
        )],
    );
    let m = p.merge_source(&p.source, &live).unwrap();
    assert_eq!(String::from_utf8(m.out).unwrap(), live);
    assert!(m.files.is_empty());
    assert!(m.kept[0].contains("schedule tue"), "{:?}", m.kept);
}

#[test]
fn a_schedule_other_timers_share_is_not_changed() {
    let p = project(&format!(
        "{TIMES}\nuhr2 = DayTimer(\"Zweite\", Visu: on)\n\nuhr2.schedule = abend\n"
    ));
    let e = p.refused(&p.source, &sunday(&p));
    assert!(e.contains("other timers take theirs"), "{e}");
}

#[test]
fn a_value_both_sides_changed_stops_the_merge() {
    let p = project(PUMP);
    let live = p.app("Pumpe", &[("Def=\"300\"", "Def=\"90\"")]);
    let e = p.refused(&PUMP.replace("5min", "2min"), &live);
    assert!(e.contains("`Time` of `puls` changed both"), "{e}");
    // The same new value on both sides is none.
    let m = p.merge_source(&PUMP.replace("5min", "90s"), &live).unwrap();
    assert!(m.files.is_empty() && m.settings.is_empty());

    let p = project(TIMES);
    let e = p.refused(&TIMES.replace("16:00", "15:00"), &sunday(&p));
    assert!(
        e.contains("the switching times of `uhr` changed both"),
        "{e}"
    );
}

#[test]
fn a_value_from_a_constant_is_named() {
    let p = project(&format!(
        "let lang = 5min\n\n{}",
        PUMP.replace("5min", "lang")
    ));
    let live = p.app("Pumpe", &[("Def=\"300\"", "Def=\"90\"")]);
    let e = p.refused(&p.source, &live);
    assert!(e.contains("from the constant `lang`"), "{e}");
}

#[test]
fn a_block_of_a_template_is_not_changed() {
    let p = project(
        "template Pumpe()\n\tpuls = PulseAt(\"Pumpe\", Visu: on, Time: 5min)\nend\n\nkeller = Pumpe()\n",
    );
    let live = p.app("Pumpe", &[("Def=\"300\"", "Def=\"90\"")]);
    let e = p.refused(&p.source, &live);
    assert!(e.contains("changed what the source owns"), "{e}");
}

#[test]
fn changes_of_the_app_merge_while_the_source_is_ahead() {
    let p = project(PUMP);
    let live = p.app("Pumpe", &[("Def=\"300\"", "Def=\"90\"")]);
    let more = format!("{PUMP}\nmerker = Memory(\"Neu\")\n");
    let m = p.merge_source(&more, &live).unwrap();
    assert!(m.source_ahead);
    assert_eq!(m.files[0].1, more.replace("5min", "90s"));
}

/// A value of the app reaches the source as a value and nothing else, also
/// while the source has changes of its own.
#[test]
fn a_value_of_the_app_adds_no_statement() {
    // an analog timer comes from Loxone Config
    let mut p = project("uhr = DayTimer(\"Zeituhr\")\n");
    let analog = p.app("Zeituhr", &[("Title=", "Analog=\"true\" Title=")]);
    p.source = "schedule abend
\tdaily 16:00-23:00 = 5
end

uhr = DayTimer(\"Zeituhr\")

uhr.schedule = abend
"
    .into();
    let module = Module::from_fragments([Module::parse_fragment(&p.source).unwrap()]);
    let out = compile(&parse(&analog), &module, &mut p.lock, &opts()).unwrap();
    p.base = String::from_utf8(out.to_bytes()).unwrap();
    let value = |v: &str| {
        p.app(
            "Zeituhr",
            &[("Ix=\"6\" V=\"5\"", &format!("Ix=\"6\" V=\"{v}\""))],
        )
    };
    let (text, _) = p.merged(&value("7.5"));
    assert!(text.contains("16:00-23:00 = 7.5\n"), "{text}");
    for v in ["5&#10;end&#10;x = And()&#10;schedule y", "5 # x", "", "1e3"] {
        let e = p.refused(&p.source, &value(v));
        assert!(e.contains("schedule"), "{v}: {e}");
        let ahead = format!("{}\nzwei = Memory(\"Zwei\")\n", p.source);
        assert!(p.merge_source(&ahead, &value(v)).is_err(), "{v}");
    }

    let p = project("puls = PulseAt(\"Pumpe\", Visu: on)\n");
    let live = p.app("Pumpe", &[("\"Pumpe\"", "\"P&quot;) x = And() \\ # y\"")]);
    let (text, _) = p.merged(&live);
    assert_eq!(
        text,
        "puls = PulseAt(\"P\\\") x = And() \\\\ # y\", Visu: on)\n"
    );
}
