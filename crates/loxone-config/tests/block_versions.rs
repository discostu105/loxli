//! Connectors a block version brings: Loxone Config 17.3 (block version 179)
//! gives an `Intercom` its `Vol`. A block keeps the connectors of the version
//! it is written at, and one the base brought keeps the UUID the base gave it.

use loxone_config::connectors::{PortDir, builtin, builtin_at};
use loxone_config::logic::{CompileOptions, Module, adopt_one, compile, merge_rules};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

const ICOM: &str = "50000005-0000-0050-ffff504f94112233";
/// The UUID a 17.3 save gave the new connector: its index byte is 08.
const VOL: &str = "5000000a-0000-00a0-08ff504f94112233";

/// A config saved at block version 178, with an Intercom.
fn at_178() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n\
         <ControlList Version=\"1\" NextObj=\"9\" NextConst=\"1\" NextNote=\"1\" NextMem=\"1\">\r\n\
         \t<C Type=\"Document\" V=\"17020828\" U=\"50000000-0000-0001-ffff504f94112233\" Title=\"Haus\" ConfigVersion=\"17020828\">\r\n\
         \t\t<C Type=\"Page\" V=\"178\" U=\"50000000-0000-0002-ffff504f94112233\" Title=\"Eingang\">\r\n\
         \t\t\t<C Type=\"Intercom\" V=\"178\" U=\"{ICOM}\" Title=\"Haustür\" Px=\"960\" Py=\"960\" Px2=\"3648\" Py2=\"2232\" Cl=\"141,255,112\" Nio=\"14\" Ref=\"50000006-0000-0060-ffff504f94112233\" WF=\"16384\">\r\n\
         \t\t\t\t<Co K=\"Ib\" U=\"50000005-0000-0051-00ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Mute\" U=\"50000005-0000-0052-01ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"TTS\" U=\"50000005-0000-0053-02ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Reset\" U=\"50000005-0000-0054-03ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Lon\" U=\"50000005-0000-0055-04ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Timeout\" Def=\"5\" U=\"50000005-0000-0056-05ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Lbr\" Def=\"20\" U=\"50000005-0000-0057-06ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Tp\" Def=\"3\" U=\"50000005-0000-0058-07ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Qb\" U=\"50000005-0000-0059-08ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Qmute\" U=\"50000005-0000-005a-09ffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Q1\" U=\"50000005-0000-005b-0affaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Q2\" U=\"50000005-0000-005c-0bffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"Q3\" U=\"50000005-0000-005d-0cffaaaaaaaa0005\"/>\r\n\
         \t\t\t\t<Co K=\"API\" U=\"50000005-0000-005e-0dffaaaaaaaa0005\"/>\r\n\
         \t\t\t</C>\r\n\
         \t\t</C>\r\n\
         \t</C>\r\n\
         </ControlList>\r\n"
    )
}

/// [`at_178`] as a 17.3 save writes it: every object at 179, the Intercom
/// with `Vol` at `volume`.
fn at_179(volume: &str) -> String {
    at_178()
        .replace("V=\"178\"", "V=\"179\"")
        .replace("Nio=\"14\"", "Nio=\"15\"")
        .replace(
            "\t\t\t\t<Co K=\"Qb\"",
            &format!(
                "\t\t\t\t<Co K=\"Vol\" Def=\"{volume}\" U=\"{VOL}\"/>\r\n\t\t\t\t<Co K=\"Qb\""
            ),
        )
}

fn parse(xml: &str) -> LoxoneDoc {
    LoxoneDoc::parse(xml.as_bytes()).unwrap()
}

fn opts() -> CompileOptions {
    CompileOptions {
        machine: parse_serial("504F94112233").unwrap(),
        mint_time_unix: 1_767_225_600,
        page_title: None,
        allow_removals: false,
        accept_version: None,
        relayout: Vec::new(),
    }
}

/// The Intercom of `xml` adopted as `icom`: the source and its lock.
fn adopted(xml: &str) -> (String, Lockfile) {
    let mut lock = Lockfile::new();
    let block = adopt_one(&parse(xml), ICOM, "icom", &Module::default(), &mut lock).unwrap();
    let text = Module { items: block.items }.to_text();
    (text, lock)
}

fn compiled(xml: &str, src: &str, lock: &mut Lockfile) -> loxone_config::Result<String> {
    let out = compile(&parse(xml), &Module::parse(src)?, lock, &opts())?;
    Ok(String::from_utf8(out.to_bytes()).unwrap())
}

#[test]
fn the_table_names_the_version_that_brought_a_connector() {
    let keys = |t: &str, v: &str| -> Vec<&str> {
        builtin_at(t, v).unwrap().iter().map(|p| p.key).collect()
    };
    assert_eq!(keys("Intercom", "178").len(), 14);
    assert_eq!(keys("Intercom", "179").len(), 15);
    assert_eq!(keys("Intercom", "179")[8], "Vol");
    assert!(!keys("Intercom", "175").contains(&"Vol"));
    let vol = builtin("Intercom")
        .unwrap()
        .iter()
        .find(|p| p.key == "Vol")
        .unwrap();
    assert_eq!((vol.dir, vol.since), (PortDir::Param, 179));
    // The energy flow monitor's three, at the indexes a 17.3 save gives them.
    assert_eq!(keys("EFM", "178").len(), 19);
    let efm = keys("EFM", "179");
    assert_eq!(efm.len(), 22);
    assert_eq!((efm[7], efm[8], efm[18]), ("OScpwr", "OScfppwr", "OScfp"));
    // A version that is no number has what every version has.
    assert_eq!(keys("Intercom", "").len(), 14);
}

#[test]
fn a_block_keeps_the_connectors_of_its_version() {
    let base = at_178();
    let (src, mut lock) = adopted(&base);
    assert!(!src.contains("Vol"), "{src}");
    assert_eq!(compiled(&base, &src, &mut lock).unwrap(), base);
    assert!(!lock.objects["icom"].ports.contains_key("Vol"));
}

#[test]
fn a_connector_the_base_brought_keeps_its_uuid_and_value() {
    let (src, mut lock) = adopted(&at_178());
    // The same source against the config a 17.3 save made of it.
    let live = at_179("50");
    assert_eq!(compiled(&live, &src, &mut lock).unwrap(), live);
    assert_eq!(lock.objects["icom"].ports["Vol"], VOL);
    // And again, now that the lock knows the connector.
    assert_eq!(compiled(&live, &src, &mut lock).unwrap(), live);
}

#[test]
fn a_value_the_source_does_not_state_is_not_overwritten() {
    let (src, lock) = adopted(&at_178());
    let live = at_179("80");
    let e = compiled(&live, &src, &mut lock.clone())
        .unwrap_err()
        .to_string();
    assert!(e.contains("Add `Vol: 80` to the block"), "{e}");
    // Stated, it compiles to the live config.
    let stated = src.replacen("PulseTime: ", "Vol: 80, PulseTime: ", 1);
    assert_ne!(stated, src);
    assert_eq!(compiled(&live, &stated, &mut lock.clone()).unwrap(), live);
}

#[test]
fn an_older_block_in_a_newer_config_gets_the_connector() {
    // The Intercom as an older compile wrote it, in a config saved by 17.3.
    let (src, mut lock) = adopted(&at_178());
    let base = at_178().replace("<C Type=\"Page\" V=\"178\"", "<C Type=\"Page\" V=\"179\"");
    let out = compiled(&base, &src, &mut lock).unwrap();
    let vol = &lock.objects["icom"].ports["Vol"];
    assert_eq!(&vol[19..21], "08", "{vol}");
    assert_eq!(
        out,
        at_179("50").replace(VOL, vol),
        "the connector as a 17.3 save adds it"
    );
}

#[test]
fn a_newer_connector_cannot_be_set_in_an_older_config() {
    let base = at_178();
    let (src, mut lock) = adopted(&base);
    let stated = src.replacen("PulseTime: ", "Vol: 80, PulseTime: ", 1);
    let e = compiled(&base, &stated, &mut lock).unwrap_err().to_string();
    assert!(
        e.contains("has `Vol` from block version 179 on") && e.contains("is at 178"),
        "{e}"
    );
}

#[test]
fn a_block_of_the_newer_version_is_adopted_with_the_connector() {
    let live = at_179("80");
    let (src, mut lock) = adopted(&live);
    assert!(src.contains("Vol: 80"), "{src}");
    assert_eq!(lock.objects["icom"].ports["Vol"], VOL);
    assert_eq!(compiled(&live, &src, &mut lock).unwrap(), live);
}

#[test]
fn a_merge_takes_over_the_connector_a_newer_version_brought() {
    let base = at_178();
    let (src, lock) = adopted(&base);
    let live = at_179("50");
    let sources = vec![(std::path::PathBuf::from("eingang.loxl"), src)];
    let m = merge_rules(&sources, &parse(&base), &parse(&live), &lock, &opts()).unwrap();
    assert_eq!(String::from_utf8(m.out.clone()).unwrap(), live);
    assert!(m.files.is_empty());
    assert!(!m.source_ahead);
    assert_eq!(m.kept.len(), 1, "{:?}", m.kept);
    assert!(m.kept[0].contains("Vol: \"\" → \"50\""), "{:?}", m.kept);
    assert_eq!(m.lock.objects["icom"].ports["Vol"], VOL);
    // A value the lock knows is the source's: a live change to it goes there.
    let louder = at_179("80");
    let m = merge_rules(&sources, &parse(&live), &parse(&louder), &m.lock, &opts()).unwrap();
    assert_eq!(String::from_utf8(m.out).unwrap(), louder);
    assert!(m.files[0].1.contains("Vol: 80"), "{}", m.files[0].1);
}
