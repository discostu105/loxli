//! `Statistics:` from source: what a block, an input or an output records.
//! It is carried from the base until the source binds it, written as the
//! properties pane writes it (oracle sessions 122 to 124), lifted by
//! decompile and adopt, and seen by the diff.

use loxone_config::logic::{
    CompileOptions, DecompileOptions, DecompileScope, Module, adopt, compile, decompile,
};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

/// The temperature of the air device in the pool example, analog.
const TEMP: &str = "30000010-0000-0100-ffff504f94112233";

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

fn build(doc: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> LoxoneDoc {
    let module = Module::parse(src).unwrap();
    let out = compile(doc, &module, lock, &opts()).unwrap();
    let again = compile(&out, &module, lock, &opts()).unwrap();
    assert_eq!(out.to_bytes(), again.to_bytes(), "converges: {src}");
    out
}

fn err(src: &str) -> String {
    let module = match Module::parse(src) {
        Ok(m) => m,
        Err(e) => return e.to_string(),
    };
    compile(&base(), &module, &mut Lockfile::new(), &opts())
        .unwrap_err()
        .to_string()
}

/// The statistics attributes of the object with this title or UUID, and a
/// meter's groups.
fn stats(doc: &LoxoneDoc, object: &str) -> String {
    let o = doc
        .objects()
        .into_iter()
        .find(|o| o.uuid == object || o.title.as_deref() == Some(object))
        .unwrap();
    let el = doc.element_at(&o.path).unwrap();
    let own = el
        .attrs
        .iter()
        .filter(|a| a.name.starts_with("Stats"))
        .map(|a| format!("{}={}", a.name, a.value));
    let groups = el
        .child_elements()
        .filter(|c| c.name == "statGrp")
        .map(|g| {
            let attrs: Vec<&str> = g.attrs.iter().map(|a| a.value.as_str()).collect();
            attrs.join("/")
        });
    own.chain(groups).collect::<Vec<_>>().join(" ")
}

fn fresh(src: &str, object: &str) -> String {
    stats(&build(&base(), src, &mut Lockfile::new()), object)
}

/// `doc` with one text replaced, as an edit in Loxone Config leaves it.
fn edited(doc: &LoxoneDoc, from: &str, to: &str) -> LoxoneDoc {
    let text = String::from_utf8(doc.to_bytes()).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    LoxoneDoc::parse(text.replace(from, to).as_bytes()).unwrap()
}

#[test]
fn a_block_records_what_its_kind_offers() {
    for (src, want) in [
        ("m = Memory(\"M\", Statistics: on)\n", "StatsType=7"),
        (
            "m = Memory(\"M\", Type: \"analog\", Statistics: on)\n",
            "StatsType=11",
        ),
        (
            "m = Memory(\"M\", Type: \"analog\", Statistics: 5min)\n",
            "StatsType=8",
        ),
        (
            "m = Memory(\"M\", Type: \"analog\", Statistics: 1h)\n",
            "StatsType=11",
        ),
        (
            "let every = 15min\nm = Memory(\"M\", Type: \"analog\", Statistics: every)\n",
            "StatsType=12",
        ),
        (
            "m = Memory(\"M\", Type: \"analog\", Statistics: \"every change\")\n",
            "StatsType=7",
        ),
        (
            "m = Memory(\"M\", Type: \"analog\", Statistics: \"every minute\")\n",
            "StatsType=1",
        ),
        ("m = Memory(\"M\", Statistics: off)\n", ""),
        (
            "m = PresenceDetector(\"M\", Statistics: on)\n",
            "StatsType=7",
        ),
        ("m = HourCounter(\"M\", Statistics: on)\n", "StatsType=5"),
        (
            "m = HeatIRoomController2(\"M\", Statistics: 30min)\n",
            "StatsType=10",
        ),
        // A meter gets the groups a save gives it.
        (
            "m = MeterAbsBi(\"M\", Statistics: on)\n",
            "StatsType=8 1/10 2/11/true",
        ),
        (
            "m = MeterAbsSt(\"M\", Statistics: on)\n",
            "StatsType=8 1/10 2/11/true 3/11",
        ),
    ] {
        assert_eq!(fresh(src, "M"), want, "{src}");
    }
}

#[test]
fn what_an_object_cannot_record_is_refused() {
    for (src, want) in [
        ("m = Memory(\"M\", Statistics: 5min)\n", "digital"),
        (
            "m = Memory(\"M\", Type: \"text\", Statistics: on)\n",
            "a text or a colour output records nothing",
        ),
        (
            "m = Memory(\"M\", Type: \"analog\", Statistics: 7min)\n",
            "10min, 15min",
        ),
        ("m = Memory(\"M\", Statistics: 7)\n", "is on or off"),
        (
            "m = MeterDig(\"M\", Statistics: 5min)\n",
            "is on or off, not",
        ),
        (
            "m = HourCounter(\"M\", Statistics: 5min)\n",
            "is on or off, not",
        ),
        // A switch and a push button have no such setting in the pane.
        (
            "m = PushButton(\"M\", Statistics: on)\n",
            "offers no statistics",
        ),
        ("m = EFM(\"M\", Statistics: on)\n", "always records"),
        ("m = Memory(\"M\", StatsType: 7)\n", "`Statistics: on`"),
    ] {
        let e = err(src);
        assert!(e.contains(want), "{src}: {e}");
    }
}

#[test]
fn the_rest_of_the_section_is_loxone_configs() {
    let mut lock = Lockfile::new();
    let bare = "m = Memory(\"M\", Type: \"analog\")\n";
    let full = "m = Memory(\"M\", Type: \"analog\", Statistics: 5min)\n";
    let out = build(&base(), full, &mut lock);
    let gui = edited(
        &out,
        "StatsType=\"8\"",
        "StatsType=\"9\" StatsAutoDel=\"3\" StatsAcc=\"true\"",
    );
    // Left out: every edit in Loxone Config stays.
    assert_eq!(build(&gui, bare, &mut lock).to_bytes(), gui.to_bytes());
    // Bound: the interval goes back, the other two stay.
    assert_eq!(
        stats(&build(&gui, full, &mut lock), "M"),
        "StatsType=8 StatsAutoDel=3 StatsAcc=true"
    );
    // Off takes all three away, as unticking the box does.
    let off = "m = Memory(\"M\", Type: \"analog\", Statistics: off)\n";
    assert_eq!(stats(&build(&gui, off, &mut lock), "M"), "");
}

#[test]
fn an_extern_is_claimed_and_given_back() {
    let found = format!("extern temp = LoxAIRAsensor(uuid: \"{TEMP}\")\n");
    let claim = format!("{found}temp.Statistics = 10min\n");
    let mut lock = Lockfile::new();
    let base = base();
    let out = build(&base, &claim, &mut lock);
    assert_eq!(stats(&out, TEMP), "StatsType=9");
    // *Delete statistics* set in Loxone Config on the claimed one stays.
    let gui = edited(
        &out,
        "StatsType=\"9\"",
        "StatsType=\"9\" StatsAutoDel=\"12\"",
    );
    assert_eq!(build(&gui, &claim, &mut lock).to_bytes(), gui.to_bytes());
    // Withdrawn: the original is back, byte for byte.
    let back = build(&out, &found, &mut lock);
    assert_eq!(back.to_bytes(), base.to_bytes());
}

#[test]
fn an_original_with_all_three_comes_back() {
    let found = format!("extern temp = LoxAIRAsensor(uuid: \"{TEMP}\")\n");
    let mut lock = Lockfile::new();
    let plain = build(
        &base(),
        &format!("{found}temp.Statistics = on\n"),
        &mut lock,
    );
    let own = edited(
        &plain,
        "StatsType=\"11\"",
        "StatsType=\"6\" StatsAutoDel=\"3\" StatsAcc=\"true\"",
    );
    let mut lock = Lockfile::new();
    let off = build(&own, &format!("{found}temp.Statistics = off\n"), &mut lock);
    assert_eq!(stats(&off, TEMP), "");
    let back = build(&off, &found, &mut lock);
    assert_eq!(back.to_bytes(), own.to_bytes());
}

#[test]
fn a_type_without_the_setting_is_refused_on_an_extern() {
    let e = err(
        "extern s = Switch(uuid: \"30000005-0000-0050-ffff504f94112233\")\ns.Statistics = on\n",
    );
    assert!(e.contains("no statistics setting on a Switch"), "{e}");
}

#[test]
fn adopt_and_decompile_say_what_is_recorded() {
    let mut lock = Lockfile::new();
    let src = "a = Memory(\"A\", Statistics: on)\n\
               b = Memory(\"B\", Type: \"analog\", Statistics: 10min)\n\
               c = Memory(\"C\", Type: \"analog\", Statistics: \"every change\")\n\
               d = Memory(\"D\", Type: \"analog\", Statistics: on)\n\
               e = Memory(\"E\")\n";
    let out = build(&base(), src, &mut lock);
    // An average of an older version has no word: carried, not stated.
    let out = edited(
        &out,
        "StatsType=\"11\"",
        "StatsType=\"6\" StatsAutoDel=\"1\"",
    );
    let (module, mut lock, _) = adopt(&out).unwrap();
    let text = module.to_text();
    for want in [
        "\"A\", Statistics: on",
        "Statistics: 10min",
        "Statistics: \"every change\"",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert_eq!(text.matches("Statistics:").count(), 3, "{text}");
    let again = compile(&out, &Module::parse(&text).unwrap(), &mut lock, &opts()).unwrap();
    assert_eq!(again.to_bytes(), out.to_bytes(), "adopt, then compile");

    let page = decompile(
        &out,
        &DecompileOptions {
            scope: DecompileScope::Full,
            ..Default::default()
        },
    )
    .unwrap()
    .0
    .to_text();
    assert!(page.contains("Statistics: 10min"), "{page}");
}

#[test]
fn the_diff_and_the_fingerprint_see_a_change() {
    use loxone_config::diff;
    let with = |s: &str| {
        let src = format!("m = Memory(\"M\", Type: \"analog\"{s})\n");
        build(&base(), &src, &mut Lockfile::new())
    };
    let (none, five, hour) = (
        with(""),
        with(", Statistics: 5min"),
        with(", Statistics: on"),
    );
    let change = |a: &LoxoneDoc, b: &LoxoneDoc| {
        let d = diff::diff(a, b);
        assert_eq!(d.param_changes.len(), 1);
        let c = d.param_changes[0].clone();
        assert_ne!(diff::semantic_fingerprint(a), diff::semantic_fingerprint(b));
        // An older lock does not see it: an upgrade alone is no drift.
        assert_eq!(
            diff::semantic_fingerprint_v19(a),
            diff::semantic_fingerprint_v19(b)
        );
        (c.port_key, c.from, c.to)
    };
    let s = |v: &str| Some(v.to_string());
    assert_eq!(change(&none, &five), ("Statistics".into(), None, s("5min")));
    assert_eq!(
        change(&five, &hour),
        ("Statistics".into(), s("5min"), s("60min"))
    );

    // On a Tree or Air input it is in the fingerprint since v11.
    let temp = |s: &str| {
        let src = format!("extern t = LoxAIRAsensor(uuid: \"{TEMP}\")\nt.Statistics = {s}\n");
        build(&base(), &src, &mut Lockfile::new())
    };
    let (a, b) = (temp("off"), temp("5min"));
    assert_ne!(
        diff::semantic_fingerprint_v11(&a),
        diff::semantic_fingerprint_v11(&b)
    );
    assert_eq!(
        diff::semantic_fingerprint_v10(&a),
        diff::semantic_fingerprint_v10(&b)
    );
}
