//! The `InputRef` the compile places for a wire from an HTTP or Modbus input
//! nothing else makes the Miniserver read: when it places one, when not, and
//! that recompiles keep it.

use loxone_config::logic::{
    CompileOptions, Module, adopt, compile, lock_rekeys, plan_tests, run_tests, unpolled_inputs,
};
use loxone_config::uuid::parse_serial;
use loxone_config::xml::Element;
use loxone_config::{Lockfile, LoxoneDoc};

fn parse(xml: &str) -> LoxoneDoc {
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
}

/// The folders the inputs and outputs live in, and the pages "Regeln" and
/// "Heizung".
fn base() -> LoxoneDoc {
    parse(&format!("{HEAD}{PAGES}{TAIL}"))
}

const HEAD: &str = "<ControlList Version=\"1\" NextObj=\"50\">\r\n\
     \t<C Type=\"Document\" U=\"00000001-0000-0000-ffff000000000001\" ConfigVersion=\"17020828\">\r\n\
     \t\t<C Type=\"VirtualInCaption\" U=\"00000002-0000-0000-ffff000000000001\" Title=\"Virtuelle Eingänge\">\r\n\
     \t\t</C>\r\n\
     \t\t<C Type=\"VirtualOutCaption\" U=\"00000003-0000-0000-ffff000000000001\" Title=\"Virtuelle Ausgänge\">\r\n\
     \t\t</C>\r\n\
     \t\t<C Type=\"WeatherCaption\" U=\"00000004-0000-0000-ffff000000000001\" Title=\"Netzwerkperipherie\">\r\n\
     \t\t</C>\r\n";
const PAGES: &str = "\t\t<C Type=\"Page\" U=\"00000005-0000-0000-ffff000000000001\" Title=\"Regeln\">\r\n\
     \t\t</C>\r\n\
     \t\t<C Type=\"Page\" U=\"00000006-0000-0000-ffff000000000001\" Title=\"Heizung\">\r\n\
     \t\t</C>\r\n";
const TAIL: &str = "\t</C>\r\n</ControlList>\r\n";

const REGELN: &str = "00000005-0000-0000-ffff000000000001";
const HEIZUNG: &str = "00000006-0000-0000-ffff000000000001";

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

const INPUTS: &str = "\
http = VirtualHttpIn(\"Zähler\", Address: \"http://192.0.2.10\", Poll: 60)
a = VirtualHttpInCmd(\"A\", device: http, Check: \"a:\\\\v\")
b = VirtualHttpInCmd(\"B\", device: http, Check: \"b:\\\\v\")
mb = ModbusServer(\"S\", Address: \"192.0.2.12:502\")
dev = ModbusDev(\"D\", device: mb)
t1 = ModbusASensor(\"T1\", device: dev, ModbusAddress: 1)
t2 = ModbusASensor(\"T2\", device: dev, ModbusAddress: 2)
d1 = ModbusSensor(\"D1\", device: dev, ModbusAddress: 3)
";

/// [`INPUTS`] with `Visu: on` on the input `slug`.
fn shown(slug: &str) -> String {
    let line = INPUTS.lines().find(|l| l.starts_with(&format!("{slug} =")));
    let line = line.unwrap();
    INPUTS.replace(
        line,
        &format!("{}, Visu: on)", line.strip_suffix(')').unwrap()),
    )
}

/// The source as a module: each `page` line starts a file.
fn module(src: &str) -> Module {
    let src = src.replace("\npage \"", "\n---\npage \"");
    Module::from_fragments(
        src.split("---\n")
            .map(|f| Module::parse_fragment(f).unwrap()),
    )
}

fn try_compile(base: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> Result<LoxoneDoc, String> {
    let module = module(src);
    compile(base, &module, lock, &opts()).map_err(|e| e.to_string())
}

/// Compiles, then checks that compiling again changes nothing: neither
/// against the same base nor against the output.
fn build(base: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> LoxoneDoc {
    let out = try_compile(base, src, lock).unwrap();
    for from in [base, &out] {
        let mut again = lock.clone();
        let next = try_compile(from, src, &mut again).unwrap();
        assert!(next.to_bytes() == out.to_bytes(), "not a fixpoint");
        assert_eq!(again.objects, lock.objects);
        assert_eq!(again.counters, lock.counters);
    }
    out
}

fn element<'a>(doc: &'a LoxoneDoc, uuid: &str) -> &'a Element {
    let o = doc.objects().into_iter().find(|o| o.uuid == uuid).unwrap();
    doc.element_at(&o.path).unwrap()
}

/// The refs in the config: (the slug of what it stands for, page UUID).
fn refs(doc: &LoxoneDoc, lock: &Lockfile) -> Vec<(String, String)> {
    let objects = doc.objects();
    let page_of = |path: &[usize]| {
        let page = |o: &&loxone_config::doc::ObjectSummary| {
            o.block_type == "Page" && path.starts_with(&o.path)
        };
        objects.iter().find(page).unwrap().uuid.clone()
    };
    let slug_of = |uuid: &str| {
        let managed = lock.objects.iter().find(|(_, o)| o.uuid == uuid);
        let external = lock.externals.iter().find(|(_, x)| x.uuid == uuid);
        let slug = managed.map(|(s, _)| s).or(external.map(|(s, _)| s));
        slug.unwrap().clone()
    };
    objects
        .iter()
        .filter(|o| o.block_type == "InputRef")
        .map(|o| {
            let target = doc.element_at(&o.path).unwrap().attr("Ref").unwrap();
            (slug_of(target), page_of(&o.path))
        })
        .collect()
}

fn on(slug: &str, page: &str) -> (String, String) {
    (slug.to_string(), page.to_string())
}

/// Whether the config has a wire between two `slug.Key` ends.
fn wired(doc: &LoxoneDoc, lock: &Lockfile, from: &str, to: &str) -> bool {
    let port = |end: &str| {
        let (slug, key) = end.split_once('.').unwrap();
        lock.objects[slug].ports[key].clone()
    };
    let (from, to) = (port(from), port(to));
    doc.wires()
        .iter()
        .any(|w| w.from_port == from && w.to_port == to)
}

#[test]
fn a_wire_from_an_http_command_goes_through_a_placed_ref() {
    let src = format!("{INPUTS}x = Formula(Formula: \"I1\", In1: a.AQ)\ny = Not(In: a.Q)\n");
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    assert_eq!(refs(&out, &lock), [on("a", REGELN)]);
    assert!(unpolled_inputs(&out).is_empty());

    let entry = &lock.objects["a__ref1"];
    assert!(entry.expr_owned && entry.layout.is_some());
    let el = element(&out, &entry.uuid);
    assert_eq!(el.attr("Title"), Some("A"));
    assert_eq!(el.attr("LinkRefType"), Some("87"));
    assert_eq!(el.attr("Analog"), Some("true"));
    // Both outputs go through it, each on its own path.
    for (from, to) in [
        ("a.AQ", "a__ref1.AI"),
        ("a.Q", "a__ref1.I"),
        ("a__ref1.AQ", "x.Input1"),
        ("a__ref1.Q", "y.I"),
    ] {
        assert!(wired(&out, &lock, from, to), "{from} -> {to}");
    }
    assert!(!wired(&out, &lock, "a.AQ", "x.Input1"));
}

#[test]
fn each_page_gets_its_own_and_every_unread_input_one() {
    let src = format!(
        "{INPUTS}x = Formula(Formula: \"I1+I2\", In1: a.AQ, In2: t1.Q)\n\
         w = Not(In: t1.Qe)\n\
         page \"Heizung\"\n\
         y = Formula(Formula: \"I1+I2\", In1: a.AQ, In2: b.AQ)\n"
    );
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    assert_eq!(
        refs(&out, &lock),
        [
            on("a", REGELN),
            on("t1", REGELN),
            on("a", HEIZUNG),
            on("b", HEIZUNG)
        ]
    );
    assert!(wired(&out, &lock, "a__ref2.AQ", "y.Input1"));
    // A Modbus sensor's value is `Q`, its error `Qe`.
    assert!(wired(&out, &lock, "t1.Q", "t1__ref1.AI"));
    assert!(wired(&out, &lock, "t1.Qe", "t1__ref1.I"));
    assert!(wired(&out, &lock, "t1__ref1.AQ", "x.Input2"));
    assert!(wired(&out, &lock, "t1__ref1.Q", "w.I"));
}

/// As Loxone Config draws it (oracle session 136): no `Analog=`, and the
/// value takes the analog path all the same.
#[test]
fn a_digital_modbus_sensor_gets_a_digital_ref() {
    let mut lock = Lockfile::new();
    let out = build(&base(), &format!("{INPUTS}y = Not(In: d1.Q)\n"), &mut lock);
    assert_eq!(refs(&out, &lock), [on("d1", REGELN)]);
    let el = element(&out, &lock.objects["d1__ref1"].uuid);
    assert_eq!(el.attr("LinkRefType"), Some("152"));
    assert_eq!(el.attr("Analog"), None);
    assert!(wired(&out, &lock, "d1.Q", "d1__ref1.AI"));
    assert!(wired(&out, &lock, "d1.Qe", "d1__ref1.I"));
    assert!(wired(&out, &lock, "d1__ref1.AQ", "y.I"));
}

#[test]
fn an_input_that_is_read_anyway_gets_none() {
    let x = "x = Formula(Formula: \"I1\", In1: a.AQ)\n";
    let none = |src: &str| {
        let mut lock = Lockfile::new();
        let out = build(&base(), src, &mut lock);
        assert!(!lock.objects.keys().any(|s| s.contains("__ref")), "{src}");
        assert!(unpolled_inputs(&out).is_empty(), "{src}");
    };
    none(&format!("{}{x}", shown("a")));
    // Another command of the device: the whole device is read.
    none(&format!("{}{x}", shown("b")));
    none(&format!("{INPUTS}{x}r = InputRef(mirrors: a, AI: a.AQ)\n"));
    // The Miniserver does not have to ask a UDP sender.
    none(
        "udp = VirtualUdpIn(\"K\", Port: 45999)\n\
         u = VirtualUdpInCmd(\"U\", device: udp, Check: \"u:\\\\v\")\n\
         x = Formula(Formula: \"I1\", In1: u.AQ)\n",
    );
    // Nothing is wired.
    none(INPUTS);
    // Each Modbus sensor is asked on its own.
    let src = format!("{}y = Formula(Formula: \"I1\", In1: t1.Q)\n", shown("t2"));
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    assert_eq!(refs(&out, &lock), [on("t1", REGELN)]);
}

/// A ref drawn in Loxone Config serves the wires of its page as before, and
/// has the input read for those of every other page.
#[test]
fn a_ref_drawn_in_loxone_config_is_enough() {
    let src = format!("{INPUTS}x = Formula(Formula: \"I1\", In1: a.AQ)\n");
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    // What the compile placed becomes Loxone Config's own.
    lock.objects.remove("a__ref1");
    let y = "y = Formula(Formula: \"I1\", In1: a.AQ)\n";
    let src = format!("{src}page \"Heizung\"\n{y}");
    let next = build(&out, &src, &mut lock);
    assert_eq!(refs(&next, &lock), [on("a", REGELN)]);
    assert!(wired(&next, &lock, "a.AQ", "y.Input1"));
    assert!(!wired(&next, &lock, "a.AQ", "x.Input1"));
}

/// Once placed, the ref stays while the source wires the input on its page,
/// with the position Loxone Config gave it. It goes with the last wire,
/// without a `removed`, also from a base that still has it.
#[test]
fn a_placed_ref_stays_until_the_last_wire_goes() {
    let x = "x = Formula(Formula: \"I1\", In1: a.AQ)\n";
    let mut lock = Lockfile::new();
    let out = build(&base(), &format!("{INPUTS}{x}"), &mut lock);
    let placed = lock.objects["a__ref1"].clone();

    let at = element(&out, &placed.uuid).attr("Px").unwrap().to_string();
    let tag = |doc: &LoxoneDoc| {
        let xml = String::from_utf8(doc.to_bytes()).unwrap();
        let start = xml.find("<C Type=\"InputRef\"").unwrap();
        xml[start..start + xml[start..].find('>').unwrap()].to_string()
    };
    let old = tag(&out);
    let new = old.replace(&format!(" Px=\"{at}\""), " Px=\"9984\"");
    assert_ne!(old, new);
    let moved = parse(
        &String::from_utf8(out.to_bytes())
            .unwrap()
            .replace(&old, &new),
    );

    let read = build(&moved, &format!("{}{x}", shown("a")), &mut lock);
    assert_eq!(lock.objects["a__ref1"].uuid, placed.uuid);
    assert!(tag(&read).contains(" Px=\"9984\""), "{}", tag(&read));

    let src = format!("{}x = Formula(Formula: \"I1\")\n", shown("a"));
    let gone = try_compile(&read, &src, &mut lock).unwrap();
    assert!(refs(&gone, &lock).is_empty());
    assert!(lock.removed.contains_key(&placed.uuid));
    let again = try_compile(&read, &src, &mut lock).unwrap();
    assert!(again.to_bytes() == gone.to_bytes());
    let deployed = try_compile(&gone, &src, &mut lock).unwrap();
    assert!(deployed.to_bytes() == gone.to_bytes());
    assert!(lock.removed.is_empty());
}

/// A wire from the ref to a block drawn in Loxone Config survives.
#[test]
fn a_wire_drawn_from_the_ref_stays() {
    let src = format!("{INPUTS}x = Formula(Formula: \"I1\", In1: a.AQ)\n");
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    let aq = lock.objects["a__ref1"].ports["AQ"].clone();
    let xml = String::from_utf8(out.to_bytes()).unwrap().replacen(
        "Title=\"Heizung\">\r\n",
        &format!(
            "Title=\"Heizung\">\r\n\
             \t\t\t<C Type=\"Not\" V=\"178\" U=\"00000007-0000-0000-ffff000000000001\" Title=\"Nicht\" Px=\"0\" Py=\"0\" Px2=\"1536\" Py2=\"768\" Nio=\"2\">\r\n\
             \t\t\t\t<Co K=\"I\" Nc=\"1\" U=\"00000007-0000-0001-00ff000000000001\">\r\n\
             \t\t\t\t\t<In Input=\"{aq}\"/>\r\n\
             \t\t\t\t</Co>\r\n\
             \t\t\t\t<Co K=\"Q\" U=\"00000007-0000-0002-01ff000000000001\"/>\r\n\
             \t\t\t</C>\r\n"
        ),
        1,
    );
    let drawn = parse(&xml);
    let next = build(&drawn, &src, &mut lock);
    assert!(next.to_bytes() == drawn.to_bytes());
}

/// A project compiled before the refs existed: the direct wire goes, the
/// block stays the same.
#[test]
fn an_unread_input_of_an_existing_project_gets_its_ref() {
    let x = "x = Formula(Formula: \"I1\", In1: a.AQ)\n";
    let mut lock = Lockfile::new();
    let out = build(&base(), &format!("{INPUTS}{x}"), &mut lock);
    // Take the ref away and draw the wire straight, as older versions did.
    let entry = lock.objects.remove("a__ref1").unwrap();
    let xml = String::from_utf8(out.to_bytes()).unwrap();
    let start = xml.find("\t\t\t<C Type=\"InputRef\"").unwrap();
    let end = start + xml[start..].find("</C>\r\n").unwrap() + "</C>\r\n".len();
    let xml = format!("{}{}", &xml[..start], &xml[end..]);
    let old = parse(&xml.replace(&entry.ports["AQ"], &lock.objects["a"].ports["AQ"]));
    assert_eq!(unpolled_inputs(&old), [lock.objects["a"].uuid.clone()]);
    let before = lock.objects["x"].clone();
    let next = build(&old, &format!("{INPUTS}{x}"), &mut lock);
    assert_eq!(refs(&next, &lock), [on("a", REGELN)]);
    assert_eq!(lock.objects["x"], before);
    assert!(wired(&next, &lock, "a__ref1.AQ", "x.Input1"));
}

#[test]
fn an_extern_input_gets_its_ref_too() {
    // Minted at another time than the refs below.
    let earlier = CompileOptions {
        mint_time_unix: 1_700_000_000,
        ..opts()
    };
    let made = compile(&base(), &module(INPUTS), &mut Lockfile::new(), &earlier).unwrap();
    let src = "extern a = VirtualHttpInCmd(title: \"A\")\n\
               extern b = VirtualHttpInCmd(title: \"B\")\n\
               x = Formula(Formula: \"I1\", In1: a.AQ)\n";
    let mut lock = Lockfile::new();
    let out = build(&made, src, &mut lock);
    assert_eq!(refs(&out, &lock), [on("a", REGELN)]);
    assert!(unpolled_inputs(&out).is_empty());
}

/// An actuator is on no page. The ref goes where a block at that statement
/// would.
#[test]
fn a_wire_into_an_output_places_the_ref_on_the_page_in_force() {
    let out = "out = VirtualOut(\"Aktor\", Address: \"http://192.0.2.11\")\n";
    let cmd = "cmd = VirtualOutCmd(\"Ein\", device: out, CmdOn: \"/on\", In: a.AQ)\n";
    let mut lock = Lockfile::new();
    let doc = build(&base(), &format!("{INPUTS}{out}{cmd}"), &mut lock);
    assert_eq!(refs(&doc, &lock), [on("a", REGELN)]);
    assert!(wired(&doc, &lock, "a__ref1.AQ", "cmd.I"));
    let src = format!("{INPUTS}{out}page \"Heizung\"\n{cmd}");
    let mut lock = Lockfile::new();
    let doc = build(&base(), &src, &mut lock);
    assert_eq!(refs(&doc, &lock), [on("a", HEIZUNG)]);
}

#[test]
fn a_config_without_a_page_compiles_as_before() {
    let base = parse(&format!("{HEAD}{TAIL}"));
    let src = format!(
        "{INPUTS}out = VirtualOut(\"Aktor\", Address: \"http://192.0.2.11\")\n\
         cmd = VirtualOutCmd(\"Ein\", device: out, CmdOn: \"/on\", In: a.AQ)\n"
    );
    let opts = CompileOptions {
        page_title: None,
        ..opts()
    };
    let mut lock = Lockfile::new();
    let out = compile(&base, &module(&src), &mut lock, &opts).unwrap();
    assert!(refs(&out, &lock).is_empty());
    assert_eq!(unpolled_inputs(&out), [lock.objects["a"].uuid.clone()]);
}

#[test]
fn a_renamed_input_keeps_its_ref() {
    let src = format!("{INPUTS}x = Formula(Formula: \"I1\", In1: a.AQ)\n");
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    let renamed = src
        .replace("\na = ", "\npower = ")
        .replace("a.AQ", "power.AQ");

    let mut by_statement = lock.clone();
    let doc = build(
        &out,
        &format!("{renamed}moved a -> power\n"),
        &mut by_statement,
    );
    assert!(doc.to_bytes() == out.to_bytes());
    assert!(by_statement.objects.contains_key("power__ref1"));

    let (old, new) = (
        Module::parse(&src).unwrap(),
        Module::parse(&renamed).unwrap(),
    );
    let rekeys = lock_rekeys(&old, &new).unwrap();
    loxone_config::logic::apply_rekeys(&mut lock, &rekeys).unwrap();
    let doc = build(&out, &renamed, &mut lock);
    assert!(doc.to_bytes() == out.to_bytes());
    assert_eq!(lock.objects, by_statement.objects);
}

/// The source may take the ref over by its name, or use the name for
/// something else before one is placed.
#[test]
fn a_declared_name_is_the_sources() {
    let x = "x = Formula(Formula: \"I1\", In1: a.AQ)\n";
    let mut lock = Lockfile::new();
    let out = build(&base(), &format!("{INPUTS}{x}"), &mut lock);
    let declared = format!(
        "{INPUTS}a__ref1 = InputRef(mirrors: a, AI: a.AQ, In: a.Q)\n\
         x = Formula(Formula: \"I1\", In1: a__ref1.AQ)\n"
    );
    let doc = build(&out, &declared, &mut lock);
    assert!(doc.to_bytes() == out.to_bytes());
    assert!(!lock.objects["a__ref1"].expr_owned);

    let mut lock = Lockfile::new();
    let src = format!("{INPUTS}{x}a__ref1 = Not()\n");
    build(&base(), &src, &mut lock);
    assert_eq!(lock.objects["a__ref1"].block_type, "Not");
    assert_eq!(lock.objects["a__ref2"].block_type, "InputRef");
}

#[test]
fn inputs_of_a_template_get_theirs() {
    let src = "template zaehler(address: string)\n\
               \thttp = VirtualHttpIn(\"Zähler\", Address: address, Poll: 60)\n\
               \ta = VirtualHttpInCmd(\"A\", device: http, Check: \"a:\\\\v\")\n\
               \tx = Formula(Formula: \"I1\", In1: a.AQ)\n\
               end\n\
               eg = zaehler(address: \"http://192.0.2.10\")\n\
               og = zaehler(address: \"http://192.0.2.11\")\n";
    let mut lock = Lockfile::new();
    let out = build(&base(), src, &mut lock);
    assert_eq!(refs(&out, &lock).len(), 2);
    assert!(unpolled_inputs(&out).is_empty());
}

#[test]
fn an_expression_reads_through_the_ref() {
    let src = format!(
        "{INPUTS}x = Not(In: a.AQ > 5)\n\
         test \"level\"\n\
         \ta.AQ = 3\n\
         \ttick 1s\n\
         \texpect x.Q == on\n\
         \ta.AQ = 7\n\
         \ttick 1s\n\
         \texpect x.Q == off\n\
         end\n"
    );
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    assert_eq!(refs(&out, &lock), [on("a", REGELN)]);
    let (flat, _) = Module::parse(&src)
        .unwrap()
        .expand()
        .unwrap()
        .desugar()
        .unwrap();
    let plan = plan_tests(&flat, &lock, &out, None).unwrap();
    let results = run_tests(&plan, &out);
    assert!(results[0].pass, "{:?}", results[0].failures);
}

/// Read back from the config alone, the ref folds into the wire. It is then
/// drawn in Loxone Config, as far as the source knows, and serves the wire.
#[test]
fn adopt_folds_the_ref_away() {
    let src = format!("{INPUTS}x = Formula(\"X\", Formula: \"I1\", In1: a.AQ)\n");
    let mut lock = Lockfile::new();
    let out = build(&base(), &src, &mut lock);
    let (adopted, mut lock, _) = adopt(&out).unwrap();
    let text = adopted.to_text();
    assert!(text.contains("In1: a)"), "{text}");
    assert!(!text.contains("InputRef"), "{text}");
    let next = build(&out, &text, &mut lock);
    assert!(next.to_bytes() == out.to_bytes());
}
