//! Constants (D149): the objects of the *Constants* folder a source creates,
//! and the lint for a constant the Miniserver ignores. The expected elements
//! are what Loxone Config 17.3 saves (oracle session 130). Every UUID is
//! made up.

use loxone_config::diff::diff;
use loxone_config::logic::{
    CompileOptions, LintKind, Module, adopt_one, compile, lint_source, plan_tests, run_tests,
};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

const DRAWN: &str = "70000001-0000-0010-ffff504f94112233";

/// examples/configs/pool.Loxone with a constants folder. Its one constant was
/// an analog one before it became digital, so it keeps `AnalogConstant=`.
fn fixture() -> String {
    let tree = format!(
        r#"		<C Type="ConstantCaption" V="175" U="70000000-0000-0001-ffff504f94112233" Title="Constants" WF="16384">
			<C Type="Constant" V="175" U="{DRAWN}" Title="Drawn" Cl="0,0,0" Nio="1" WF="16384" Constant="true" AnalogConstant="12.5">
				<Co K="AQ" U="70000001-0000-0011-00ff504f94112233"/>
			</C>
		</C>
"#
    );
    let base = include_str!("../examples/configs/pool.Loxone");
    let anchor = "\t\t<C Type=\"VirtualInCaption\"";
    assert!(base.contains(anchor));
    base.replacen(
        anchor,
        &format!("{}{anchor}", tree.replace('\n', "\r\n")),
        1,
    )
}

fn parse(xml: &str) -> LoxoneDoc {
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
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

fn try_compile(base: &str, src: &str, lock: &mut Lockfile) -> Result<String, String> {
    let m = Module::parse(src).map_err(|e| e.to_string())?;
    let out = compile(&parse(base), &m, lock, &opts()).map_err(|e| e.to_string())?;
    Ok(String::from_utf8(out.to_bytes()).unwrap())
}

fn compiled(src: &str) -> String {
    try_compile(&fixture(), src, &mut Lockfile::new()).unwrap()
}

fn error(src: &str) -> String {
    try_compile(&fixture(), src, &mut Lockfile::new()).expect_err("compile must fail")
}

/// The opening tag of the object with this type and title, from its title on.
fn tag<'a>(xml: &'a str, block_type: &str, title: &str) -> &'a str {
    let title = format!(" Title=\"{title}\"");
    let line = xml
        .lines()
        .find(|l| l.contains(&format!("<C Type=\"{block_type}\"")) && l.contains(&title))
        .unwrap_or_else(|| panic!("no {block_type}{title}"));
    line[line.find(&title).unwrap() + title.len()..].trim()
}

#[test]
fn constants_are_minted_as_loxone_config_saves_them() {
    let xml = compiled(
        "let limit = 21.5\n\
         ein = Constant(\"On\", Value: on)\n\
         aus = Constant(\"Off\", Value: off)\n\
         limit_c = Constant(\"Limit\", Value: limit)\n\
         zero = Constant(\"Zero\", Value: 0)\n\
         minus = Constant(\"Minus\", Value: -0.125)\n\
         large = Constant(\"Large\", Value: 1234567890)\n",
    );
    let head = "Cl=\"0,0,0\" Nio=\"1\" WF=\"16384\"";
    for (title, value) in [
        ("On", " Constant=\"true\""),
        ("Off", ""),
        ("Limit", " Analog=\"true\" AnalogConstant=\"21.5\""),
        ("Zero", " Analog=\"true\""),
        ("Minus", " Analog=\"true\" AnalogConstant=\"-0.125\""),
        ("Large", " Analog=\"true\" AnalogConstant=\"1234567890\""),
    ] {
        assert_eq!(
            tag(&xml, "Constant", title),
            format!("{head}{value}>"),
            "{title}"
        );
    }
}

#[test]
fn a_value_loxone_config_would_change_is_refused() {
    for (value, want) in [
        ("0.0005", "up to 3 decimals"),
        ("\"warm\"", "takes a number, `on` or `off`"),
        ("2000000000000000", "too large"),
    ] {
        let e = error(&format!("c = Constant(\"C\", Value: {value})\n"));
        assert!(e.contains(want), "{value}: {e}");
    }
    let e = error("c = Constant(\"C\")\n");
    assert!(e.contains("Value"), "{e}");
}

#[test]
fn a_change_of_the_value_or_its_kind_reaches_the_refs() {
    let src = |v: &str| {
        format!(
            "c = Constant(\"C\", Value: {v})\nr = InputRef(mirrors: c)\n\
             gt = Greater(In1: r.AQ, In2: 5)\n"
        )
    };
    let mut lock = Lockfile::new();
    let first = try_compile(&fixture(), &src("21.5"), &mut lock).unwrap();
    assert!(tag(&first, "InputRef", "C").contains(" Analog=\"true\" LinkRefType=\"17\""));

    let same = try_compile(&first, &src("21.5"), &mut lock).unwrap();
    assert!(same == first);

    let second = try_compile(&first, &src("on"), &mut lock).unwrap();
    assert!(tag(&second, "Constant", "C").ends_with(" Constant=\"true\">"));
    let r = tag(&second, "InputRef", "C");
    assert!(
        r.contains("LinkRefType=\"17\"") && !r.contains("Analog="),
        "{r}"
    );
    let d = diff(&parse(&first), &parse(&second));
    let [c] = &d.param_changes[..] else {
        panic!("{d:?}")
    };
    assert_eq!(
        (c.from.as_deref(), c.to.as_deref()),
        (Some("21.5"), Some("true"))
    );
}

#[test]
fn adopt_reads_the_value_and_leaves_the_object_alone() {
    let base = fixture();
    let mut lock = Lockfile::new();
    let module = Module::parse("").unwrap();
    let adopted = adopt_one(&parse(&base), DRAWN, "ein", &module, &mut lock).unwrap();
    let mut declared = module.clone();
    declared.items = adopted.items;
    let text = declared.to_text();
    assert_eq!(text.trim(), "ein = Constant(\"Drawn\", Value: on)");
    // What the old kind left behind stays.
    assert!(try_compile(&base, &text, &mut lock).unwrap() == base);
    let xml = try_compile(&base, &text.replace("on)", "3)"), &mut lock).unwrap();
    assert!(tag(&xml, "Constant", "Drawn").ends_with(" Analog=\"true\" AnalogConstant=\"3\">"));
}

#[test]
fn the_simulator_reads_a_constant() {
    let module = Module::parse(
        "ein = Constant(\"Ein\", Value: on)\n\
         grenze = Constant(\"Grenze\", Value: 21.5)\n\
         taster = VirtualIn(\"Taster\")\n\
         und = And(In1: ein, In2: taster)\n\
         warm = Greater(In1: grenze, In2: 20)\n\
         test \"constants\"\n\
         \ttick 1s\n\
         \texpect warm.Q == on\n\
         \texpect und.Q == off\n\
         \ttaster.Q = on\n\
         \ttick 1s\n\
         \texpect und.Q == on\n\
         end\n",
    )
    .unwrap();
    let mut lock = Lockfile::new();
    let out = compile(&parse(&fixture()), &module, &mut lock, &opts()).unwrap();
    let (flat, _) = module.expand().unwrap().desugar().unwrap();
    let plan = plan_tests(&flat, &lock, &out, None).unwrap();
    let results = run_tests(&plan, &out);
    assert_eq!(results.len(), 1);
    assert!(results[0].pass, "{:?}", results[0].failures);
}

#[test]
fn lint_reports_a_constant_the_miniserver_ignores() {
    let src = "let text = \"abc\"\n\
               ein = Constant(\"Ein\", Value: on)\n\
               z1 = MeterDig(\"Z1\", Active: on)\n\
               z2 = MeterDig(\"Z2\", Active: ein)\n\
               z3 = MeterDig(\"Z3\", Active: off)\n\
               p = Code16(\"P\", TextIn1: \"abc\", TextIn2: text, TextIn3: \"\", In1: 5)\n\
               f = Memory(\"F\", Type: \"text\", In: \"abc\")\n\
               g = Memory(\"G\", Type: \"analog\", In: 5)\n";
    let found: Vec<(String, String)> = lint_source(&Module::parse(src).unwrap())
        .unwrap()
        .into_iter()
        .filter(|f| f.kind == LintKind::IgnoredConstant)
        .map(|f| (f.slug, f.detail))
        .collect();
    let on: Vec<(&str, &str)> = found
        .iter()
        .map(|(s, d)| (s.as_str(), d.split('`').nth(1).unwrap()))
        .collect();
    assert_eq!(
        on,
        [
            ("z1", "Active"),
            ("p", "TextIn1"),
            ("p", "TextIn2"),
            ("f", "In")
        ]
    );
    assert!(found[0].1.contains("`Constant`"), "{found:?}");
    assert!(found[1].1.contains("`VirtualTextIn`"), "{found:?}");
}
