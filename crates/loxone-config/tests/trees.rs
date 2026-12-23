//! The trees of energy flow monitors and wallbox managers from source:
//! `<monitor>.meters = (…)` and `<manager>.wallboxes = (…)` write the nodes,
//! the meters for the rests and what the blocks in a tree say of it, the way
//! the dialogs of Loxone Config do.

use loxone_config::diff::{diff, matches_older_form, semantic_fingerprint};
use loxone_config::logic::{
    CompileOptions, DecompileOptions, DecompileScope, Module, compile, decompile,
};
use loxone_config::uuid::parse_serial;
use loxone_config::xml::Element;
use loxone_config::{Lockfile, LoxoneDoc};

fn base() -> LoxoneDoc {
    let xml = std::fs::read_to_string("examples/configs/pool.Loxone").unwrap();
    // The release whose trees have a `liveState=`.
    let xml = ["174", "175", "178"]
        .iter()
        .fold(xml, |x, v| x.replace(&format!(" V=\"{v}\""), " V=\"179\""));
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
}

fn opts() -> CompileOptions {
    CompileOptions {
        machine: parse_serial("504F94112233").unwrap(),
        mint_time_unix: 1_767_225_600,
        page_title: Some("Pool".into()),
        allow_removals: true,
        accept_version: None,
        relayout: Vec::new(),
    }
}

fn try_build(doc: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> Result<LoxoneDoc, String> {
    let m = Module::parse(src).map_err(|e| e.to_string())?;
    compile(doc, &m, lock, &opts()).map_err(|e| e.to_string())
}

/// Compiles, and checks that compiling the output again changes nothing.
fn build(doc: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> LoxoneDoc {
    let out = try_build(doc, src, lock).unwrap();
    let again = try_build(&out, src, &mut lock.clone()).unwrap();
    assert!(
        again.to_bytes() == out.to_bytes(),
        "a second compile differs"
    );
    out
}

fn error(src: &str) -> String {
    try_build(&base(), src, &mut Lockfile::default()).unwrap_err()
}

fn view(doc: &LoxoneDoc) -> String {
    let opts = DecompileOptions {
        scope: DecompileScope::Full,
        ..Default::default()
    };
    decompile(doc, &opts).unwrap().0.to_text()
}

/// The block titled `title`, without those a monitor made.
fn block<'a>(doc: &'a LoxoneDoc, title: &str) -> &'a Element {
    let o = doc
        .objects()
        .into_iter()
        .find(|o| o.title.as_deref() == Some(title))
        .unwrap_or_else(|| panic!("no block {title}"));
    doc.element_at(&o.path).unwrap()
}

fn uuid(doc: &LoxoneDoc, title: &str) -> String {
    block(doc, title).attr("U").unwrap().to_string()
}

fn child<'a>(el: &'a Element, name: &str) -> &'a Element {
    el.child_elements().find(|c| c.name == name).unwrap()
}

/// Every node in document order: depth, kind, title.
fn nodes(monitor: &Element) -> Vec<(usize, &Element)> {
    fn walk<'a>(of: &'a Element, depth: usize, out: &mut Vec<(usize, &'a Element)>) {
        for n in of.child_elements().filter(|c| c.name == "nd") {
            out.push((depth, n));
            walk(n, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(child(monitor, "root"), 0, &mut out);
    out
}

fn shape(monitor: &Element) -> Vec<String> {
    let line = |(depth, n): (usize, &Element)| {
        let kind = n.attr("t").unwrap_or("group");
        format!("{}{kind} {}", "-".repeat(depth), n.attr("tit").unwrap())
    };
    nodes(monitor).into_iter().map(line).collect()
}

fn node<'a>(monitor: &'a Element, title: &str) -> &'a Element {
    let mut all = nodes(monitor).into_iter();
    all.find(|(_, n)| n.attr("tit") == Some(title)).unwrap().1
}

/// The meters for the rests: title and the UUID, which is their node's.
fn rests(monitor: &Element) -> Vec<(&str, &str)> {
    monitor
        .child_elements()
        .filter(|c| c.name == "C")
        .map(|c| (c.attr("Title").unwrap(), c.attr("U").unwrap()))
        .collect()
}

fn states(el: &Element) -> Vec<&str> {
    let all = el.attr("SpStates").unwrap_or("").split(',');
    all.filter(|s| !s.is_empty()).collect()
}

const METERS: &str = "\
netz = MeterAbsBi(\"Netz\")
pv = MeterAbsUni(\"PV\")
speicher = MeterAbsSt(\"Speicher\")
haus = MeterAbsUni(\"Haus\")
pumpe = MeterDig(\"Pumpe\")
licht = MeterDig(\"Licht\")
herd = MeterDig(\"Herd\")
fluss = EFM(\"Fluss\", Visu: on)
";

const FLOW: &str = "\
fluss.meters = (
	grid netz,
	producer pv,
	speicher,
	haus (
		pumpe,
		group \"Lampen\" (licht, herd),
		Rest: \"Sonstiges\",
	),
	Rest: on,
)
";

#[test]
fn a_tree_is_written_and_read_back() {
    let src = format!("{METERS}{FLOW}");
    let mut lock = Lockfile::default();
    let out = build(&base(), &src, &mut lock);
    let monitor = block(&out, "Fluss");
    assert_eq!(
        shape(monitor),
        [
            "2 Netz",
            "4 PV",
            "3 Speicher",
            "5 Haus",
            "-1 Pumpe",
            "-group Lampen",
            "--1 Licht",
            "--1 Herd"
        ]
    );
    // One state per node on the top level, and the last for the rest.
    assert_eq!(states(monitor).len(), 5);
    for (i, title) in ["Netz", "PV", "Speicher", "Haus"].iter().enumerate() {
        let n = node(monitor, title);
        assert_eq!(n.attr("efmState"), Some(states(monitor)[i]));
        assert_eq!(n.attr("liveState"), n.attr("efmState"));
    }
    assert_eq!(node(monitor, "Pumpe").attr("efmState"), None);
    // A meter for each rest, under the UUID of its node.
    let haus = node(monitor, "Haus").attr("u").unwrap();
    let root = child(monitor, "root").attr("u").unwrap();
    assert_eq!(rests(monitor), [("Rest", root), ("Sonstiges", haus)]);

    // Each meter names the monitor, and records.
    let id = uuid(&out, "Fluss");
    for title in ["Netz", "PV", "Speicher", "Haus", "Pumpe", "Licht", "Herd"] {
        let meter = block(&out, title);
        assert_eq!(meter.attr("Rec"), Some(id.as_str()), "{title}");
        let wf: u32 = meter.attr("WF").unwrap().parse().unwrap();
        assert_eq!(wf & 0x4000_0000, 0x4000_0000, "{title}");
        assert_eq!(meter.attr("StatsType"), Some("8"), "{title}");
    }

    assert!(view(&out).contains(FLOW), "{}", view(&out));
}

#[test]
fn a_changed_tree_keeps_the_nodes_that_stay() {
    let mut lock = Lockfile::default();
    let first = build(&base(), &format!("{METERS}{FLOW}"), &mut lock);
    let src = format!("{METERS}fluss.meters = (grid netz, haus (licht), pumpe, producer pv)\n");
    let out = build(&first, &src, &mut lock);
    let (a, b) = (block(&first, "Fluss"), block(&out, "Fluss"));
    assert_eq!(
        shape(b),
        ["2 Netz", "5 Haus", "-1 Licht", "1 Pumpe", "4 PV"]
    );
    for title in ["Netz", "Haus", "Licht", "Pumpe", "PV"] {
        assert_eq!(node(a, title).attr("u"), node(b, title).attr("u"));
    }
    // A state goes with its node, and one that came to the top has its own.
    for title in ["Netz", "Haus", "PV"] {
        assert_eq!(
            node(a, title).attr("efmState"),
            node(b, title).attr("efmState")
        );
    }
    assert_eq!(states(b).len(), 4);
    assert_eq!(states(b)[2], node(b, "Pumpe").attr("efmState").unwrap());
    // No rest, no meter for it.
    assert_eq!(rests(b), []);
    assert_eq!(child(b, "root").attr("rst"), None);
    for title in ["Speicher", "Herd"] {
        let meter = block(&out, title);
        assert_eq!(meter.attr("Rec"), Some(""));
        let wf: u32 = meter.attr("WF").unwrap().parse().unwrap();
        assert_eq!(wf & 0x4000_0000, 0);
    }

    // Without the claim the last tree stays.
    let without = build(&out, METERS, &mut lock);
    assert!(without.to_bytes() == out.to_bytes());

    let d = diff(&first, &out);
    let keys: Vec<&str> = d
        .param_changes
        .iter()
        .map(|c| c.port_key.as_str())
        .collect();
    for want in ["meters \"Pumpe\"", "meters \"Speicher\"", "meters settings"] {
        assert!(keys.contains(&want), "{want}: {keys:?}");
    }
}

#[test]
fn a_new_order_alone_is_a_change() {
    let mut lock = Lockfile::default();
    let a = build(
        &base(),
        &format!("{METERS}fluss.meters = (grid netz, haus)\n"),
        &mut lock,
    );
    let b = build(
        &a,
        &format!("{METERS}fluss.meters = (haus, grid netz)\n"),
        &mut lock,
    );
    assert_ne!(semantic_fingerprint(&a), semantic_fingerprint(&b));
    let d = diff(&a, &b);
    let c = &d.param_changes[0];
    assert_eq!(c.port_key, "meters order");
    assert_eq!(c.to.as_deref(), Some("\"Haus\", \"Netz\""));
    // A lock from before the fingerprint knew trees still matches.
    let older = loxone_config::diff::semantic_fingerprint_v22(&b);
    assert_eq!(
        matches_older_form(&b, &older),
        Some("the trees of energy flow monitors and wallbox managers")
    );
}

#[test]
fn a_meter_in_two_monitors_names_both_in_the_order_of_the_config() {
    let src = format!(
        "{METERS}zwei = EFM(\"Zwei\")\n\
         zwei.meters = (haus, licht)\n\
         fluss.meters = (haus, pumpe)\n"
    );
    let mut lock = Lockfile::default();
    let out = build(&base(), &src, &mut lock);
    let both = format!("{},{}", uuid(&out, "Fluss"), uuid(&out, "Zwei"));
    assert_eq!(block(&out, "Haus").attr("Rec"), Some(both.as_str()));
    // A monitor that goes takes itself off the meters.
    let less = build(
        &out,
        &format!("{METERS}fluss.meters = (haus, pumpe)\n"),
        &mut lock,
    );
    let one = uuid(&less, "Fluss");
    assert_eq!(block(&less, "Haus").attr("Rec"), Some(one.as_str()));
    assert_eq!(block(&less, "Licht").attr("Rec"), Some(""));
}

#[test]
fn a_new_monitor_shows_the_rest_unless_the_source_says_no() {
    let out = build(&base(), METERS, &mut Lockfile::default());
    let monitor = block(&out, "Fluss");
    assert_eq!(shape(monitor), [""; 0]);
    assert_eq!(rests(monitor).len(), 1);
    assert_eq!(states(monitor).len(), 1);

    let src = format!("{METERS}fluss.meters = (haus)\n");
    let out = build(&base(), &src, &mut Lockfile::default());
    assert_eq!(rests(block(&out, "Fluss")), []);
}

#[test]
fn a_removed_meter_leaves_the_tree_and_its_own_move_up() {
    let mut lock = Lockfile::default();
    let first = build(&base(), &format!("{METERS}{FLOW}"), &mut lock);
    // Without the claim, which would name it.
    let src = METERS.replace("haus = MeterAbsUni(\"Haus\")\n", "");
    let out = build(&first, &src, &mut lock);
    let monitor = block(&out, "Fluss");
    assert_eq!(
        shape(monitor),
        [
            "2 Netz",
            "4 PV",
            "3 Speicher",
            "1 Pumpe",
            "group Lampen",
            "-1 Licht",
            "-1 Herd"
        ]
    );
    let root = child(monitor, "root").attr("u").unwrap();
    assert_eq!(rests(monitor), [("Rest", root)]);
    assert_eq!(states(monitor).len(), 6);
}

#[test]
fn a_renamed_meter_is_renamed_in_the_tree() {
    let mut lock = Lockfile::default();
    let first = build(&base(), &format!("{METERS}{FLOW}"), &mut lock);
    let src = METERS.replace("\"Pumpe\"", "\"Pumpe & Filter\"");
    let out = build(&first, &src, &mut lock);
    let titles = shape(block(&out, "Fluss"));
    assert!(
        titles.contains(&"-1 Pumpe &amp; Filter".to_string()),
        "{titles:?}"
    );
}

#[test]
fn the_meters_for_the_rests_follow_the_monitor() {
    let mut lock = Lockfile::default();
    let first = build(&base(), &format!("{METERS}{FLOW}"), &mut lock);
    let src = format!(
        "{}{FLOW}fluss.room = \"Pool\"\nfluss.category = \"Heizung\"\n",
        METERS.replace("Visu: on", "Visu: on, Un1: \"<v.1>W\"")
    );
    let out = build(&first, &src, &mut lock);
    let monitor = block(&out, "Fluss");
    let io = child(monitor, "IoData");
    let meters = monitor.child_elements().filter(|c| c.name == "C");
    let mut n = 0;
    for m in meters {
        assert_eq!(m.attr("Un1"), Some("&lt;v.1&gt;W"));
        for name in ["Pr", "Cr"] {
            assert!(io.attr(name).is_some());
            assert_eq!(child(m, "IoData").attr(name), io.attr(name));
        }
        n += 1;
    }
    assert_eq!(n, 2);
}

#[test]
fn a_name_for_the_rest_is_the_title_of_its_meter() {
    let mut lock = Lockfile::default();
    let of = |rest: &str| format!("{METERS}fluss.meters = (haus (pumpe, Rest: {rest}))\n");
    let a = build(&base(), &of("on"), &mut lock);
    let b = build(&a, &of("\"Übrig\""), &mut lock);
    let (was, is) = (rests(block(&a, "Fluss")), rests(block(&b, "Fluss")));
    assert_eq!(was[0].0, "Rest");
    assert_eq!(is, [("Übrig", was[0].1)]);
    assert_eq!(
        node(block(&b, "Fluss"), "Haus").attr("rstName"),
        Some("Übrig")
    );
}

#[test]
fn statistics_the_source_switches_off_stay_off() {
    let src = METERS.replace(
        "MeterDig(\"Pumpe\")",
        "MeterDig(\"Pumpe\", Statistics: off)",
    );
    let src = format!("{src}fluss.meters = (pumpe, licht)\n");
    let out = build(&base(), &src, &mut Lockfile::default());
    assert_eq!(block(&out, "Pumpe").attr("StatsType"), None);
    assert_eq!(block(&out, "Licht").attr("StatsType"), Some("8"));
}

#[test]
fn a_group_has_an_icon_by_its_name() {
    let of = |icon: &str| {
        format!("{METERS}fluss.meters = (group \"Lampen\" (licht, Icon: \"{icon}\"))\n")
    };
    let out = build(&base(), &of("hanging-lamp-3"), &mut Lockfile::default());
    let ico = node(block(&out, "Fluss"), "Lampen").attr("ico");
    assert!(ico.is_some_and(|i| i != "hanging-lamp-3"), "{ico:?}");
    assert!(view(&out).contains("Icon: \"hanging-lamp-3\""));
    let e = error(&of("kein-solches"));
    assert!(e.contains("kein-solches"), "{e}");
}

const WALLBOXES: &str = "\
w1 = Wallbox(\"Box 1\")
w2 = Wallbox(\"Box 2\")
w3 = Wallbox(\"Box 3\")
laden = WBEM(\"Laden\")
";

#[test]
fn a_manager_has_its_wallboxes_and_their_fuses() {
    let claim = "laden.wallboxes = (w1, group \"Strang\" (w2, w3, Fuse: 16), Fuse: 32)\n";
    let mut lock = Lockfile::default();
    let first = build(&base(), &format!("{WALLBOXES}{claim}"), &mut lock);
    let manager = block(&first, "Laden");
    assert_eq!(
        shape(manager),
        ["1 Box 1", "group Strang", "-1 Box 2", "-1 Box 3"]
    );
    assert_eq!(child(manager, "root").attr("fuse"), Some("32"));
    assert_eq!(node(manager, "Strang").attr("fuse"), Some("16"));
    // `limitedBy`, and two for each node on the top level.
    assert_eq!(states(manager).len(), 5);
    let id = uuid(&first, "Laden");
    for title in ["Box 1", "Box 2", "Box 3"] {
        assert_eq!(block(&first, title).attr("WBEM"), Some(id.as_str()));
    }

    // One moves to another manager in one compile.
    let src = format!(
        "{WALLBOXES}zwei = WBEM(\"Zwei\")\n\
         laden.wallboxes = (w1, w2)\n\
         zwei.wallboxes = (w3)\n"
    );
    let out = build(&first, &src, &mut lock);
    let second = uuid(&out, "Zwei");
    assert_eq!(block(&out, "Box 3").attr("WBEM"), Some(second.as_str()));
    assert_eq!(block(&out, "Box 3").attr("Rec"), Some(second.as_str()));
    // A fuse the source leaves out is that of a new manager.
    assert_eq!(child(block(&out, "Laden"), "root").attr("fuse"), Some("11"));

    // One that leaves has no manager.
    let less = build(
        &out,
        &format!("{WALLBOXES}laden.wallboxes = (w1)\n"),
        &mut lock,
    );
    assert_eq!(block(&less, "Box 2").attr("WBEM"), None);
    assert_eq!(block(&less, "Box 3").attr("WBEM"), None);
}

#[test]
fn a_wallbox_has_one_manager() {
    let src = format!(
        "{WALLBOXES}zwei = WBEM(\"Zwei\")\nzwei.wallboxes = (w1)\nladen.wallboxes = (w1)\n"
    );
    let e = error(&src);
    assert!(e.contains("one manager"), "{e}");

    // The other one is not in the source any more, but still has it.
    let mut lock = Lockfile::default();
    let both = format!("{WALLBOXES}zwei = WBEM(\"Zwei\")\n");
    let first = build(
        &base(),
        &format!("{both}zwei.wallboxes = (w1)\n"),
        &mut lock,
    );
    let e = try_build(
        &first,
        &format!("{both}laden.wallboxes = (w1)\n"),
        &mut lock,
    )
    .unwrap_err();
    assert!(e.contains("take it out of the other one first"), "{e}");
}

#[test]
fn what_no_dialog_offers_is_an_error() {
    for (claim, want) in [
        (
            "fluss.meters = (grid speicher)",
            "never the grid or a producer",
        ),
        ("fluss.meters = (haus, haus)", "haus"),
        ("fluss.meters = (niemand)", "undeclared slug `niemand`"),
        ("fluss.meters = (fluss)", "is a `EFM`"),
        ("haus.meters = (pumpe)", "belong to a block of type `EFM`"),
        (
            "fluss.wallboxes = (haus)",
            "belong to a block of type `WBEM`",
        ),
        ("fluss.meters = (haus)\nfluss.meters = (pumpe)", "duplicate"),
        ("fluss.meters = haus", "expected `fluss.meters = ("),
        ("fluss.meters = (haus (Rest: on))", "Rest"),
        ("fluss.meters = (group \"G\" (haus, Rest: on))", "Rest"),
        ("fluss.meters = (haus, Fuse: 16)", "Fuse"),
        ("fluss.meters = (haus, Rest: 3)", "Rest"),
        ("fluss.meters = (producer haus (pumpe))", "producer"),
    ] {
        let e = error(&format!("{METERS}{claim}\n"));
        assert!(e.contains(want), "{claim}: {e}");
    }
    for (claim, want) in [
        ("laden.wallboxes = (w1 (w2))", "w1"),
        ("laden.wallboxes = (w1, Rest: on)", "Rest"),
        ("laden.wallboxes = (w1, Fuse: -1)", "laden.wallboxes"),
        (
            "laden.wallboxes = (grid w1)",
            "expected `laden.wallboxes = (",
        ),
    ] {
        let e = error(&format!("{WALLBOXES}{claim}\n"));
        assert!(e.contains(want), "{claim}: {e}");
    }
}

#[test]
fn a_wire_from_the_meter_for_the_rest_keeps_it() {
    let mut lock = Lockfile::default();
    let on = format!("{METERS}fluss.meters = (haus, Rest: on)\n");
    let first = build(&base(), &on, &mut lock);
    let rest = rests(block(&first, "Fluss"))[0].1.to_string();
    let read = format!("extern rest = MeterAbsBi(uuid: \"{rest}\")\nlimit = Monoflop()\n");
    let wired = build(
        &first,
        &format!("{on}{read}limit.Trigger <- rest.OPf\n"),
        &mut lock,
    );
    let off = format!("{METERS}fluss.meters = (haus)\n{read}limit.Trigger <- rest.OPf\n");
    let e = try_build(&wired, &off, &mut lock).unwrap_err();
    assert!(e.contains("rest"), "{e}");
}
