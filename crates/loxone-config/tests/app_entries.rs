//! A block minted from source in the app (D66): it gets what a Loxone
//! Config save would give it — the special states its entry names — under
//! UUIDs the lock pins, and the catalogue lists it with a room and a
//! category.

use loxone_config::catalogue::update;
use loxone_config::logic::{CompileOptions, Module, compile};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

const POOL: &str = "30000000-0000-0003-ffff504f94112233";
const HEIZUNG: &str = "30000000-0000-0007-ffff504f94112233";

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

const SOURCE: &str = "page \"Pool\"\n\
                      rollo = AutoJalousie(\"Rollo Pool\")\n\
                      rollo.room = \"Pool\"\n\
                      rollo.category = \"Heizung\"\n";

fn element<'a>(doc: &'a LoxoneDoc, uuid: &str) -> &'a loxone_config::xml::Element {
    let o = doc.objects().into_iter().find(|o| o.uuid == uuid).unwrap();
    doc.element_at(&o.path).unwrap()
}

fn child<'a>(el: &'a loxone_config::xml::Element, name: &str) -> &'a loxone_config::xml::Element {
    el.child_elements().find(|c| c.name == name).unwrap()
}

#[test]
fn a_minted_jalousie_gets_its_states_and_an_app_entry() {
    let module = Module::parse(SOURCE).unwrap();
    let mut lock = Lockfile::default();
    let out = compile(&base(), &module, &mut lock, &opts()).unwrap();
    let locked = &lock.objects["rollo"];
    assert_eq!(locked.states.len(), 7);
    let el = element(&out, &locked.uuid);
    assert_eq!(el.attr("SpStates"), Some(locked.states.join(",").as_str()));
    let children: Vec<&str> = el
        .child_elements()
        .filter(|c| c.name != "Co")
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(children, ["IoData", "COHist"]);
    let io = el.child_elements().find(|c| c.name == "IoData").unwrap();
    assert_eq!(io.attr("Visu"), Some("true"));
    assert_eq!(io.attr("Pr"), Some(POOL));

    // The same UUIDs against the old base, and a rebuild of its own output
    // is byte-identical.
    let mut again = lock.clone();
    let out2 = compile(&base(), &module, &mut again, &opts()).unwrap();
    assert!(out2.to_bytes() == out.to_bytes());
    let out3 = compile(&out, &module, &mut again, &opts()).unwrap();
    assert!(out3.to_bytes() == out.to_bytes());
    assert_eq!(again.objects["rollo"].states, locked.states);

    // The catalogue lists it.
    let catalogue = format!(
        "{{\"lastModified\":\"2026-01-01 00:00:00\",\"controls\":{{}},\
         \"rooms\":{{\"{POOL}\":{{\"name\":\"Pool\"}}}},\
         \"cats\":{{\"{HEIZUNG}\":{{\"name\":\"Heizung\"}}}}}}"
    );
    let u = update(&catalogue, &base(), &out, "2026-01-02 00:00:00").unwrap();
    assert!(u.left.is_empty(), "{:?}", u.left);
    assert_eq!(u.applied.len(), 1);
    let v: serde_json::Value = serde_json::from_str(&u.text).unwrap();
    let entry = &v["controls"][format!("U:{}", locked.uuid)];
    assert_eq!(entry["type"], "Jalousie");
    assert_eq!(entry["name"], "Rollo Pool");
    assert_eq!(entry["room"], POOL);
    assert_eq!(entry["details"]["hasHistory"], 20);
    assert_eq!(entry["states"]["infoText"], locked.states[0].as_str());
    assert_eq!(
        entry["states"]["adjustingEndPos"],
        locked.states[6].as_str()
    );
    assert_eq!(entry["states"]["up"], locked.ports["OutputUp"].as_str());
    assert!(entry.get("defaultIcon").is_none());
}

#[test]
fn a_jalousie_without_a_room_is_named_not_listed() {
    let module = Module::parse("page \"Pool\"\nrollo = AutoJalousie(\"Rollo Pool\")\n").unwrap();
    let out = compile(&base(), &module, &mut Lockfile::default(), &opts()).unwrap();
    let catalogue = format!(
        "{{\"lastModified\":\"2026-01-01 00:00:00\",\"controls\":{{}},\
         \"rooms\":{{\"{POOL}\":{{\"name\":\"Pool\"}}}},\
         \"cats\":{{\"{HEIZUNG}\":{{\"name\":\"Heizung\"}}}}}}"
    );
    let u = update(&catalogue, &base(), &out, "2026-01-02 00:00:00").unwrap();
    assert_eq!(u.text, catalogue);
    assert_eq!(u.left.len(), 1);
    assert!(u.left[0].what.contains("needs a room and a category"));
}

const ROOM_BLOCKS: &str = "page \"Pool\"\n\
                           licht = LightController2(\"Licht\", Circuit1: \"lumitech\", CircuitName1: \"Hue\", Visu: on)\n\
                           raum = HeatIRoomController2(\"Raum\", Visu: on)\n\
                           praesenz = PresenceDetector(\"Praesenz\", Visu: on)\n\
                           taste = PushButton(\"Taste\", Visu: on)\n\
                           licht.room = \"Pool\"\n\
                           licht.category = \"Heizung\"\n\
                           raum.room = \"Pool\"\n\
                           raum.category = \"Heizung\"\n\
                           praesenz.room = \"Pool\"\n\
                           praesenz.category = \"Heizung\"\n\
                           taste.room = \"Pool\"\n\
                           taste.category = \"Heizung\"\n";

/// The base as another release saved it.
fn base_of(version: &str) -> LoxoneDoc {
    let xml = String::from_utf8(base().to_bytes()).unwrap();
    let xml = [" V=\"174\"", " V=\"175\"", " V=\"178\"", " V=\"179\""]
        .iter()
        .fold(xml, |x, v| x.replace(v, &format!(" V=\"{version}\"")));
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
}

/// The UUIDs of a list attribute.
fn count(el: &loxone_config::xml::Element, attr: &str) -> usize {
    el.attr(attr).map_or(0, |v| v.split(',').count())
}

#[test]
fn a_minted_block_gets_the_uuids_its_app_entry_names() {
    let base = base_of("179");
    let module = Module::parse(ROOM_BLOCKS).unwrap();
    let mut lock = Lockfile::default();
    let out = compile(&base, &module, &mut lock, &opts()).unwrap();
    let el = |slug: &str| element(&out, &lock.objects[slug].uuid);
    let lists = ["SpStates", "uuidSeqencing", "uuidSeqenceIx", "UUIDTimer"];
    let counts = |slug: &str| lists.map(|a| count(el(slug), a));
    assert_eq!(counts("licht"), [17, 20, 20, 0]);
    assert_eq!(counts("raum"), [21, 0, 0, 1]);
    assert_eq!(counts("praesenz"), [5, 0, 0, 0]);
    assert_eq!(counts("taste"), [3, 0, 0, 0]);
    // No UUID twice.
    let states: Vec<&String> = lock.objects.values().flat_map(|o| &o.states).collect();
    let unique: std::collections::BTreeSet<_> = states.iter().collect();
    assert_eq!(
        (states.len(), unique.len()),
        (57 + 22 + 5 + 3, states.len())
    );

    // The same against the old base and against its own output.
    let mut again = lock.clone();
    let out2 = compile(&base, &module, &mut again, &opts()).unwrap();
    assert!(out2.to_bytes() == out.to_bytes());
    let out3 = compile(&out, &module, &mut again, &opts()).unwrap();
    assert!(out3.to_bytes() == out.to_bytes());

    // The app lists all four, in the language of its catalogue.
    let catalogue = |language: &str| {
        format!(
            "{{\"lastModified\":\"2026-01-01 00:00:00\",\
             \"msInfo\":{{\"languageCode\":\"{language}\"}},\"controls\":{{}},\
             \"rooms\":{{\"{POOL}\":{{\"name\":\"Pool\"}}}},\
             \"cats\":{{\"{HEIZUNG}\":{{\"name\":\"Heizung\"}}}}}}"
        )
    };
    for (language, comfort) in [("DEU", "Komfortbetrieb"), ("ENU", "Comfort")] {
        let u = update(&catalogue(language), &base, &out, "2026-01-02 00:00:00").unwrap();
        assert!(u.left.is_empty(), "{:?}", u.left);
        let v: serde_json::Value = serde_json::from_str(&u.text).unwrap();
        let entry = |slug: &str| &v["controls"][format!("U:{}", lock.objects[slug].uuid)];
        assert_eq!(entry("licht")["type"], "LightControllerV2");
        assert_eq!(entry("praesenz")["type"], "PresenceDetector");
        assert_eq!(entry("taste")["type"], "Switch");
        assert_eq!(
            entry("raum")["details"]["timerModes"][0]["description"],
            comfort
        );
    }
    // In a language whose texts are not known, the room controller waits
    // for a save.
    let u = update(&catalogue("NLD"), &base, &out, "2026-01-02 00:00:00").unwrap();
    let left: Vec<&str> = u.left.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(left, ["Raum"]);
}

#[test]
fn an_older_release_gets_only_the_states_every_release_has() {
    let base = base_of("175");
    let module = Module::parse(ROOM_BLOCKS).unwrap();
    let mut lock = Lockfile::default();
    let out = compile(&base, &module, &mut lock, &opts()).unwrap();
    let states = |slug: &str| count(element(&out, &lock.objects[slug].uuid), "SpStates");
    assert_eq!(
        ["licht", "raum", "praesenz", "taste"].map(states),
        [0, 0, 0, 3]
    );
}

/// The entry of an energy flow monitor names the currency of the project.
fn base_with_currency() -> LoxoneDoc {
    let xml = String::from_utf8(base_of("179").to_bytes()).unwrap();
    let xml = xml.replacen(
        "<C Type=\"Document\"",
        "<C Type=\"Document\" Currency=\"€\"",
        1,
    );
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
}

/// The app settings a source line gives each of `slugs`.
fn placed(source: &str, slugs: &[&str]) -> String {
    let mut out = format!("page \"Pool\"\n{source}");
    for s in slugs {
        out += &format!("{s}.room = \"Pool\"\n{s}.category = \"Heizung\"\n");
    }
    out
}

const CATALOGUE: &str = concat!(
    r#"{"lastModified":"2026-01-01 00:00:00","controls":{},"#,
    r#""rooms":{"30000000-0000-0003-ffff504f94112233":{"name":"Pool"}},"#,
    r#""cats":{"30000000-0000-0007-ffff504f94112233":{"name":"Heizung"}}}"#
);

#[test]
fn energy_blocks_and_a_bare_light_controller_from_source_reach_the_app() {
    let base = base_with_currency();
    let source = placed(
        "fluss = EFM(\"Fluss\", Visu: on, Un1: \"<v.3>kW\")\n\
         manager = WBEM(\"Manager\", Visu: on)\n\
         licht = LightController2(\"Licht\", Visu: on)\n",
        &["fluss", "manager", "licht"],
    );
    let module = Module::parse(&source).unwrap();
    let mut lock = Lockfile::default();
    let out = compile(&base, &module, &mut lock, &opts()).unwrap();
    let el = |slug: &str| element(&out, &lock.objects[slug].uuid);
    let children = |slug: &str| -> Vec<&str> {
        el(slug)
            .child_elements()
            .filter(|c| c.name != "Co")
            .map(|c| c.name.as_str())
            .collect()
    };
    // A monitor gets a tree without meters, whose UUID is in the lock, its
    // statistics and the meter for the rest.
    assert_eq!(
        children("fluss"),
        [
            "IoData", "root", "statGrp", "statGrp", "statGrp", "statGrp", "C"
        ]
    );
    assert_eq!(count(el("fluss"), "SpStates"), 1);
    let root = child(el("fluss"), "root");
    assert_eq!(
        root.attr("u"),
        Some(lock.objects["fluss"].states[0].as_str())
    );
    assert_eq!(root.attr("ctrlUuid"), el("fluss").attr("U"));
    assert_eq!(root.attr("rst"), Some("true"));
    let rest = child(el("fluss"), "C");
    assert_eq!(rest.attr("U"), root.attr("u"));
    assert_eq!(rest.attr("NOEFM"), Some("true"));
    assert_eq!(children("manager"), ["IoData", "root", "COHist"]);
    assert_eq!(
        children("licht"),
        ["LightscenesC", "LSConfig", "IoData", "PSD", "HCL", "COHist"]
    );

    // The same against the old base and against its own output.
    let mut again = lock.clone();
    let out2 = compile(&base, &module, &mut again, &opts()).unwrap();
    assert!(out2.to_bytes() == out.to_bytes());
    assert_eq!(again, lock);
    let out3 = compile(&out, &module, &mut again, &opts()).unwrap();
    assert!(out3.to_bytes() == out.to_bytes());

    let u = update(CATALOGUE, &base, &out, "2026-01-02 00:00:00").unwrap();
    assert!(u.left.is_empty(), "{:?}", u.left);
    let v: serde_json::Value = serde_json::from_str(&u.text).unwrap();
    let entry = |slug: &str| &v["controls"][format!("U:{}", lock.objects[slug].uuid)];
    assert_eq!(entry("fluss")["type"], "EFM");
    let nodes = entry("fluss")["details"]["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0]["isRest"], true);
    assert_eq!(nodes[0]["ctrlUuid"], rest.attr("U").unwrap());
    assert_eq!(
        nodes[0]["actualEfmState"],
        el("fluss").attr("SpStates").unwrap()
    );
    let part = &entry("fluss")["subControls"][format!("U:{}", rest.attr("U").unwrap())];
    assert_eq!(part["type"], "Meter");
    assert_eq!(entry("manager")["type"], "WallboxManager");
    assert_eq!(entry("licht")["type"], "LightControllerV2");
    assert_eq!(entry("licht")["subControls"], serde_json::json!({}));
}

const FLOW: &str = "\
haus = MeterAbsUni(\"Haus\", Visu: on)
pumpe = MeterDig(\"Pumpe\", Visu: on)
box = Wallbox(\"Box\", Visu: on)
fluss = EFM(\"Fluss\", Visu: on)
laden = WBEM(\"Laden\", Visu: on)
";
const FLOW_BLOCKS: [&str; 5] = ["haus", "pumpe", "box", "fluss", "laden"];

/// Compiles `source` onto `base` and returns the config, the catalogue and
/// what changed in it.
fn push(
    base: &LoxoneDoc,
    source: &str,
    lock: &mut Lockfile,
    catalogue: &str,
) -> (LoxoneDoc, String, Vec<String>) {
    let module = Module::parse(source).unwrap();
    let opts = CompileOptions {
        allow_removals: true,
        ..opts()
    };
    let out = compile(base, &module, lock, &opts).unwrap();
    let u = update(catalogue, base, &out, "2026-01-02 00:00:00").unwrap();
    assert!(u.left.is_empty(), "{:?}", u.left);
    let applied = u.applied.iter();
    let applied = applied.map(|c| format!("{}: {}", c.name, c.what)).collect();
    (out, u.text, applied)
}

#[test]
fn a_changed_tree_reaches_the_app() {
    let base = base_with_currency();
    let mut lock = Lockfile::default();
    let blocks = placed(FLOW, &FLOW_BLOCKS);
    let one = format!("{blocks}fluss.meters = (haus, box, Rest: on)\nladen.wallboxes = (box)\n");
    let (first, text, applied) = push(&base, &one, &mut lock, CATALOGUE);
    assert_eq!(applied.len(), 5, "{applied:?}");

    let two = format!(
        "{}fluss.meters = (haus (pumpe, Rest: \"Sonstiges\"), box)\nladen.wallboxes = ()\n",
        blocks.replace("\"Pumpe\"", "\"Filter\"")
    );
    let (second, changed, applied) = push(&first, &two, &mut lock, &text);
    for want in [
        "Fluss: meters 2 → 3",
        "Laden: wallboxes 1 → 0",
        "Box: wallbox manager",
    ] {
        assert!(applied.iter().any(|a| a == want), "{want}: {applied:?}");
    }
    // The entry is the one a push of the same program from scratch writes.
    let fresh = update(CATALOGUE, &base, &second, "2026-01-02 00:00:00").unwrap();
    let controls = |text: &str| -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        v["controls"].clone()
    };
    for slug in FLOW_BLOCKS {
        let key = format!("U:{}", lock.objects[slug].uuid);
        assert_eq!(
            controls(&changed)[&key],
            controls(&fresh.text)[&key],
            "{slug}"
        );
    }

    // A new name alone is a change of the monitor as well.
    let three = two.replace("\"Haus\"", "\"Wohnhaus\"");
    let (_, renamed, _) = push(&second, &three, &mut lock, &changed);
    let key = format!("U:{}", lock.objects["fluss"].uuid);
    let nodes = &controls(&renamed)[&key]["details"]["nodes"];
    assert_eq!(nodes[0]["title"], "Wohnhaus");
}

#[test]
fn blocks_of_a_tree_that_all_go_leave_the_app_together() {
    let base = base_with_currency();
    let mut lock = Lockfile::default();
    let blocks = placed(FLOW, &FLOW_BLOCKS);
    let source = format!("{blocks}fluss.meters = (haus, box, Rest: on)\nladen.wallboxes = (box)\n");
    let (first, text, _) = push(&base, &source, &mut lock, CATALOGUE);
    // Each entry names another one: the monitor its meters, a wallbox its
    // manager.
    let (_, empty, applied) = push(&first, "page \"Pool\"\n", &mut lock, &text);
    assert_eq!(applied.len(), 5, "{applied:?}");
    let v: serde_json::Value = serde_json::from_str(&empty).unwrap();
    assert_eq!(v["controls"], serde_json::json!({}));
}

#[test]
fn states_the_monitor_no_longer_has_are_put_right() {
    let base = base_with_currency();
    let mut lock = Lockfile::default();
    let source = format!(
        "{}fluss.meters = (haus, Rest: on)\n",
        placed(FLOW, &FLOW_BLOCKS)
    );
    let (first, text, _) = push(&base, &source, &mut lock, CATALOGUE);
    // The list is from another save than the program.
    let state = |text: &str| -> String {
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        let entry = &v["controls"][format!("U:{}", lock.objects["fluss"].uuid)];
        entry["states"]["selfConsumption"].as_str().unwrap().into()
    };
    let old = "11111111-0111-1111-07ff111111111111";
    let stale = text.replace(&state(&text), old);
    assert_eq!(state(&stale), old);
    let u = update(&stale, &first, &first, "2026-01-03 00:00:00").unwrap();
    assert_eq!(state(&u.text), state(&text));
    assert_eq!(u.applied[0].what, "states the program no longer had");
}
