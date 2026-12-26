//! Another Intercom or 1-Wire device in the place of the old one: the source
//! says the new number, and everything else of the device stays.

use loxone_config::diff::{
    diff, matches_older_form, semantic_fingerprint, semantic_fingerprint_v23,
};
use loxone_config::logic::{CompileOptions, Module, adopt_one, compile, merge_rules};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

const DOOR: &str = "00000004-0000-0000-ffff000000000001";
const GATE: &str = "00000005-0000-0000-ffff000000000001";
const POOL: &str = "00000011-0000-0000-ffff000000000001";
const ROOF: &str = "00000013-0000-0000-ffff000000000001";

/// Two Intercoms and two 1-Wire sensors, as a save writes them.
fn base() -> LoxoneDoc {
    let intercom = |uuid: &str, title: &str, mac: &str, addr: &str| {
        format!(
            "\t\t<C Type=\"NetworkDevice\" V=\"178\" U=\"{uuid}\" Title=\"{title}\" WF=\"16384\" SubType=\"2\" MAC=\"{mac}\" Addr=\"{addr}\"/>\r\n"
        )
    };
    let sensor = |uuid: &str, title: &str, rom: &str, n: u8| {
        format!(
            "\t\t\t<C Type=\"Lox1wireDevice\" V=\"178\" U=\"{uuid}\" Title=\"{title}\" WF=\"16384\" ROMID=\"{rom}\" FamC=\"40\">\r\n\
             \t\t\t\t<C Type=\"Lox1wireAsensor\" V=\"178\" U=\"0000002{n}-0000-0000-ffff000000000001\" Title=\"{title}\" Analog=\"true\">\r\n\
             \t\t\t\t\t<Co K=\"AQ\" U=\"0000003{n}-0000-0000-ffff000000000001\"/>\r\n\
             \t\t\t\t</C>\r\n\
             \t\t\t</C>\r\n"
        )
    };
    let xml = format!(
        "<ControlList Version=\"1\" NextObj=\"50\">\r\n\
         \t<C Type=\"Document\" U=\"00000001-0000-0000-ffff000000000001\" ConfigVersion=\"17020828\">\r\n\
         {}{}\
         \t\t<C Type=\"Comm1wire\" V=\"178\" U=\"00000010-0000-0000-ffff000000000001\" Title=\"1-Wire\" Serial=\"0C000001\">\r\n\
         {}{}\
         \t\t</C>\r\n\
         \t\t<C Type=\"Page\" U=\"00000006-0000-0000-ffff000000000001\" Title=\"Regeln\">\r\n\
         \t\t</C>\r\n\
         \t</C>\r\n\
         </ControlList>\r\n",
        intercom(DOOR, "Tür", "504F94000001", "tuer:7091"),
        intercom(GATE, "Tor", "504F94000002", "tor:7091"),
        sensor(POOL, "Pool", "28AABBCCDDEE0167", 1),
        sensor(ROOF, "Dach", "2800000000000140", 3),
    );
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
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

/// The two ways to say it: at an extern, and in the declaration.
fn door(mac: &str) -> [String; 2] {
    [
        format!("extern door = NetworkDevice(uuid: \"{DOOR}\")\n\ndoor.MAC = \"{mac}\"\n"),
        format!("door = NetworkDevice(\"Tür\", uuid: \"{DOOR}\", MAC: \"{mac}\")\n"),
    ]
}

fn pool(number: &str) -> String {
    format!("extern pool = Lox1wireDevice(uuid: \"{POOL}\")\npool.ROMID = \"{number}\"\n")
}

fn compiled(src: &str, lock: &mut Lockfile) -> LoxoneDoc {
    compile(&base(), &Module::parse(src).unwrap(), lock, &opts())
        .unwrap_or_else(|e| panic!("{src}{e}"))
}

fn refused(src: &str) -> String {
    let module = match Module::parse(src) {
        Ok(m) => m,
        Err(e) => return e.to_string(),
    };
    compile(&base(), &module, &mut Lockfile::default(), &opts())
        .expect_err(src)
        .to_string()
}

/// [`base`] with other text at one place.
fn with(from: &str, to: &str) -> LoxoneDoc {
    let xml = String::from_utf8(base().to_bytes()).unwrap();
    assert_eq!(xml.matches(from).count(), 1, "{from}");
    LoxoneDoc::parse(xml.replace(from, to).as_bytes()).unwrap()
}

#[test]
fn a_new_number_changes_nothing_else() {
    for src in door("50:4f:94:00:00:09") {
        let out = compiled(&src, &mut Lockfile::default());
        assert!(diff(&with("504F94000001", "504F94000009"), &out).is_empty());
        let d = diff(&base(), &out);
        assert_eq!(d.param_changes.len(), 1, "{d:?}");
        assert_eq!(d.param_changes[0].port_key, "MAC");
    }
    let src = format!("extern door = NetworkDevice(uuid: \"{DOOR}\")\ndoor.Addr = \"neu\"\n");
    let out = compiled(&src, &mut Lockfile::default());
    assert!(diff(&with("tuer:7091", "neu"), &out).is_empty());

    // 28 02 00… is a number with its checksum too
    let out = compiled(&pool("28.02.00.00.00.00.00.70"), &mut Lockfile::default());
    let d = diff(&base(), &out);
    assert_eq!(d.param_changes.len(), 1, "{d:?}");
    assert_eq!(d.param_changes[0].to.as_deref(), Some("2802000000000070"));
}

#[test]
fn a_number_that_cannot_be_right_is_refused() {
    let [src, _] = door("504F9400");
    assert!(refused(&src).contains("`door.MAC` takes a number of 12 digits"));
    for src in door("504F94000002") {
        let e = refused(&src);
        assert!(e.contains("\"Tor\"") && e.contains("already"), "{e}");
    }
    assert!(refused(&pool("28AABBCCDDEE0168")).contains("checksum"));
    assert!(refused(&pool("2800000000000140")).contains("\"Dach\""));
    // The example of Maxim's application note 27: a DS1990A key.
    assert!(refused(&pool("021CB801000000A2")).contains("start with 28"));
}

#[test]
fn without_the_statement_the_old_number_is_back() {
    let mut lock = Lockfile::default();
    let [src, _] = door("504F94000009");
    let out = compiled(&src, &mut lock);
    let bare = Module::parse(&format!("extern door = NetworkDevice(uuid: \"{DOOR}\")\n")).unwrap();
    let back = compile(&out, &bare, &mut lock, &opts()).unwrap();
    assert!(diff(&base(), &back).is_empty());
}

#[test]
fn an_older_lock_does_not_see_the_number() {
    let (old, new) = (base(), with("504F94000001", "504F94000009"));
    assert_ne!(semantic_fingerprint(&old), semantic_fingerprint(&new));
    let before = semantic_fingerprint_v23(&old);
    assert_eq!(before, semantic_fingerprint_v23(&new));
    assert_eq!(
        matches_older_form(&new, &before),
        Some("the numbers of Intercoms and 1-Wire devices")
    );
}

#[test]
fn an_adopted_intercom_does_not_say_its_number() {
    let a = adopt_one(
        &base(),
        DOOR,
        "door",
        &Module::default(),
        &mut Lockfile::default(),
    )
    .unwrap();
    let text = format!("{:?}", a.items);
    assert!(text.contains(DOOR), "{text}");
    assert!(
        !text.contains("504F94000001") && !text.contains("tuer:7091"),
        "{text}"
    );
}

fn merged(src: &str, live: impl Fn(&str) -> String) -> loxone_config::Result<(String, bool)> {
    let mut lock = Lockfile::default();
    let base = compiled(src, &mut lock);
    let live = live(&String::from_utf8(base.to_bytes()).unwrap());
    let live = LoxoneDoc::parse(live.as_bytes()).unwrap();
    let files = vec![(std::path::PathBuf::from("a.loxl"), src.to_string())];
    let m = merge_rules(&files, &base, &live, &lock, &opts())?;
    assert_eq!(m.out, live.to_bytes(), "{src}");
    Ok(match m.files.first() {
        Some((_, text)) => (text.clone(), true),
        None => (src.to_string(), false),
    })
}

#[test]
fn a_merge_takes_the_number_the_app_wrote() {
    let app = |xml: &str| xml.replace("504F94000009", "504F9400000A");
    for src in door("50:4F:94:00:00:09") {
        let (text, _) = merged(&src, app).unwrap();
        assert_eq!(text, src.replace("50:4F:94:00:00:09", "504F9400000A"));
    }
    // Without a number in the source there is nothing to write.
    for src in [
        format!("extern door = NetworkDevice(uuid: \"{DOOR}\")\n"),
        format!("door = NetworkDevice(\"Tür\", uuid: \"{DOOR}\")\n"),
    ] {
        let app = |xml: &str| xml.replace("504F94000001", "504F9400000A");
        assert_eq!(merged(&src, app).unwrap(), (src.clone(), false));
    }
}

#[test]
fn a_number_both_sides_changed_stops_the_merge() {
    for (src, new) in door("504F94000009").iter().zip(door("504F9400000B")) {
        let mut lock = Lockfile::default();
        let base = compiled(src, &mut lock);
        let xml = String::from_utf8(base.to_bytes()).unwrap();
        let live = xml.replace("504F94000009", "504F9400000A");
        let live = LoxoneDoc::parse(live.as_bytes()).unwrap();
        let files = vec![(std::path::PathBuf::from("a.loxl"), new)];
        let e = merge_rules(&files, &base, &live, &lock, &opts()).unwrap_err();
        assert!(
            e.to_string().contains("both in the app and in source"),
            "{e}"
        );
    }
}
