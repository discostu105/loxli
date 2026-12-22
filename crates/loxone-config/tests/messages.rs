//! Message targets (D148): the objects of the *Messages* folder a source
//! creates, the `OutputRefLM` that sends to each, and what a removal takes
//! along. The expected elements are what Loxone Config 17.3 saves (oracle
//! session 129). Every UUID is made up.

use loxone_config::diff::{semantic_fingerprint, semantic_fingerprint_v20};
use loxone_config::logic::{CompileOptions, Module, adopt, adopt_one, compile, lint_source};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

const MAILER: &str = "70000001-0000-0010-ffff504f94112233";
const CALLER: &str = "70000002-0000-0020-ffff504f94112233";
const CAROL: &str = "70000003-0000-0030-ffff504f94112233";

/// examples/configs/pool.Loxone with a messages folder and a user.
fn fixture() -> String {
    let tree = format!(
        r#"		<C Type="LoggerOutCaption" V="175" U="70000000-0000-0001-ffff504f94112233" Title="Messages" WF="16384">
			<C Type="Mailer" V="175" U="{MAILER}" Title="Cloud" WF="16384" Cloud="true" Msg="true" EnableSys="true" SmtpReceiver="" SmtpSubject="Haus"/>
			<C Type="Caller" V="175" U="{CALLER}" Title="Feuerwehr" WF="16384" Phone="" EnableSys="true" ES="1"/>
		</C>
		<C Type="LoxCaption" V="175" U="70000000-0000-0002-ffff504f94112233" Title="Users and Permissions" CaptionType="20" SubType="20">
			<C Type="UserCaption" V="175" U="70000000-0000-0003-ffff504f94112233" Title="User" CaptionType="30" SubType="30">
				<C Type="User" V="175" U="{CAROL}" Title="carol" UsR="129" LastEdit="562400000" NFCArr="" NFCNArr="" CodeArr="" iBtnArr="" EAIdArr="">
					<HP H="" Sc="-2" S="" Alg="1"/>
				</C>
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

/// The opening tag of the object with this type and title, without its UUID.
fn tag(xml: &str, block_type: &str, title: &str) -> String {
    let line = xml
        .lines()
        .find(|l| {
            l.contains(&format!("<C Type=\"{block_type}\""))
                && l.contains(&format!(" Title=\"{title}\""))
        })
        .unwrap_or_else(|| panic!("no {block_type} {title}"))
        .trim();
    let u = line.find(" U=\"").unwrap();
    let end = u + 4 + line[u + 4..].find('"').unwrap() + 1;
    format!("{}{}", &line[..u], &line[end..])
}

fn uuid(xml: &str, block_type: &str, title: &str) -> String {
    parse(xml)
        .objects()
        .into_iter()
        .find(|o| o.block_type == block_type && o.title.as_deref() == Some(title))
        .unwrap_or_else(|| panic!("no {block_type} {title}"))
        .uuid
}

#[test]
fn targets_are_minted_as_loxone_config_saves_them() {
    let xml = compiled(
        "frost = Notification(\"Frost\")\n\
         liste = Tracker(\"Liste\")\n\
         lang = Tracker(\"Lang\", Messages: 25, Remanence: on)\n\
         post = Mailer(\"Post\", Recipient: \"a@example.com\", Subject: \"Haus <v>\")\n\
         status = Mailer(\"Status\", Recipient: \"a@example.com\", SystemMessages: on, MonitorService: off)\n\
         datei = Logger(\"Datei\")\n\
         heizung = Logger(\"Heizung\", Address: \"/log/heizung.log\")\n\
         hinweis = CSysM(\"Hinweis\")\n\
         pumpe = CSysM(\"Pumpe\", Severity: \"critical\")\n",
    );
    for (block_type, title, want) in [
        (
            "Notification",
            "Frost",
            r#"<C Type="Notification" V="175" Title="Frost" WF="16384" Entries="10">"#,
        ),
        (
            "Tracker",
            "Liste",
            r#"<C Type="Tracker" V="175" Title="Liste" WF="16384" Entries="10" Rem="false">"#,
        ),
        (
            "Tracker",
            "Lang",
            r#"<C Type="Tracker" V="175" Title="Lang" WF="16384" Entries="25" Rem="true">"#,
        ),
        (
            "Mailer",
            "Post",
            r#"<C Type="Mailer" V="175" Title="Post" WF="16384" Cloud="true" Msg="false" EnableSys="true" SmtpReceiver="a@example.com" SmtpSubject="Haus &lt;v&gt;"/>"#,
        ),
        (
            "Mailer",
            "Status",
            r#"<C Type="Mailer" V="175" Title="Status" WF="16384" Cloud="true" Msg="true" EnableSys="false" SmtpReceiver="a@example.com" SmtpSubject=""/>"#,
        ),
        (
            "Logger",
            "Datei",
            r#"<C Type="Logger" V="175" Title="Datei" WF="16384" Address="/log/user.log" MailSubjText=""/>"#,
        ),
        (
            "Logger",
            "Heizung",
            r#"<C Type="Logger" V="175" Title="Heizung" WF="16384" Address="/log/heizung.log" MailSubjText=""/>"#,
        ),
        (
            "CSysM",
            "Hinweis",
            r#"<C Type="CSysM" V="175" Title="Hinweis" WF="16384" sev="1">"#,
        ),
        (
            "CSysM",
            "Pumpe",
            r#"<C Type="CSysM" V="175" Title="Pumpe" WF="16384" sev="4">"#,
        ),
    ] {
        assert_eq!(tag(&xml, block_type, title), want);
    }
    // At the end of the messages folder, in source order.
    let doc = parse(&xml);
    let folder = doc
        .objects()
        .into_iter()
        .find(|o| o.block_type == "LoggerOutCaption")
        .unwrap();
    let titles: Vec<String> = doc
        .element_at(&folder.path)
        .unwrap()
        .child_elements()
        .filter_map(|c| Some(c.attr("Title")?.to_string()))
        .collect();
    assert_eq!(
        titles,
        [
            "Cloud",
            "Feuerwehr",
            "Frost",
            "Liste",
            "Lang",
            "Post",
            "Status",
            "Datei",
            "Heizung",
            "Hinweis",
            "Pumpe"
        ]
    );
}

const SENDERS: &str = "extern cover = VirtualIn(title: \"Abdeckung offen\")\n\
     extern cloud = Mailer(title: \"Cloud\")\n\
     extern feuerwehr = Caller(title: \"Feuerwehr\")\n\
     frost = Notification(\"Frost\")\n\
     liste = Tracker(\"Liste\")\n\
     datei = Logger(\"Datei\")\n\
     pumpe = CSysM(\"Pumpe\")\n\
     a = OutputRefLM(mirrors: cloud, AI: cover.Q, On: \"offen\")\n\
     b = OutputRefLM(mirrors: feuerwehr, AI: cover.Q, On: \"offen\")\n\
     c = OutputRefLM(mirrors: frost, AI: cover.Q, On: \"offen\", Off: \"zu\")\n\
     d = OutputRefLM(mirrors: liste, AI: cover.Q, On: \"offen\")\n\
     e = OutputRefLM(mirrors: datei, AI: cover.Q, On: \"offen\", MinimumTime: 1h)\n\
     f = OutputRefLM(mirrors: pumpe, AI: cover.Q, On: \"offen\")\n";

#[test]
fn a_message_names_its_target_by_the_targets_type() {
    let xml = compiled(SENDERS);
    let u = |ty, title| uuid(&xml, ty, title);
    for want in [
        format!(r#"<LoggerMailer RefMailer="{MAILER}" On="offen" MinimumTime="5000"/>"#),
        format!(r#"<LoggerMailer RefCaller="{CALLER}" On="offen" MinimumTime="5000"/>"#),
        format!(
            r#"<LoggerMailer RefNotification="{}" On="offen" Off="zu" MinimumTime="5000" NL="1"/>"#,
            u("Notification", "Frost")
        ),
        format!(
            r#"<LoggerMailer RefTracker="{}" On="offen" MinimumTime="5000"/>"#,
            u("Tracker", "Liste")
        ),
        format!(
            r#"<LoggerMailer RefLogger="{}" On="offen" MinimumTime="3600000"/>"#,
            u("Logger", "Datei")
        ),
        format!(
            r#"<LoggerMailer RefSysM="{}" On="offen" MinimumTime="5000"/>"#,
            u("CSysM", "Pumpe")
        ),
    ] {
        assert_eq!(xml.matches(&want).count(), 1, "{want}");
    }
}

#[test]
fn a_second_compile_writes_the_same_bytes() {
    let mut lock = Lockfile::new();
    let first = try_compile(&fixture(), SENDERS, &mut lock).unwrap();
    let second = try_compile(&first, SENDERS, &mut lock).unwrap();
    assert_eq!(first, second);
    // A changed setting changes the one attribute, and drift sees it.
    let longer = SENDERS.replace(
        "Tracker(\"Liste\")",
        "Tracker(\"Liste\", Messages: 50, Remanence: on)",
    );
    let third = try_compile(&second, &longer, &mut lock).unwrap();
    assert_eq!(
        second.replace(r#"Entries="10" Rem="false""#, r#"Entries="50" Rem="true""#),
        third
    );
    assert_ne!(
        semantic_fingerprint(&parse(&second)),
        semantic_fingerprint(&parse(&third))
    );
    assert_eq!(
        semantic_fingerprint_v20(&parse(&second)),
        semantic_fingerprint_v20(&parse(&third))
    );
}

#[test]
fn messages_come_back_from_adopt() {
    let base = compiled(SENDERS);
    let doc = parse(&base);
    let (module, mut lock, _) = adopt(&doc).unwrap();
    let text = module.to_text();
    for line in [
        "= Mailer(title: \"Cloud\")",
        "= Caller(title: \"Feuerwehr\")",
        "= Tracker(title: \"Liste\")",
        "= CSysM(title: \"Pumpe\")",
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }
    assert_eq!(text.matches("= OutputRefLM(").count(), 6, "{text}");
    let again = compile(&doc, &module, &mut lock, &opts()).unwrap();
    assert_eq!(String::from_utf8(again.to_bytes()).unwrap(), base);
}

#[test]
fn one_target_is_adopted_with_its_settings() {
    let base = compiled(
        "liste = Tracker(\"Liste\", Messages: 25, Remanence: on, Desc: \"Ereignisse\", Hint: \"Neues oben\")\n\
         pumpe = CSysM(\"Pumpe\", Severity: \"warning\")\n\
         post = Mailer(\"Post\", Recipient: \"a@example.com\", MonitorService: off)\n\
         datei = Logger(\"Datei\")\n",
    );
    let doc = parse(&base);
    for (block_type, title, want) in [
        (
            "Tracker",
            "Liste",
            r#"(Messages: 25, Remanence: on, Desc: "Ereignisse", Hint: "Neues oben", Visu: on)"#,
        ),
        ("CSysM", "Pumpe", r#"(Severity: "warning")"#),
        (
            "Mailer",
            "Post",
            r#"(Recipient: "a@example.com", MonitorService: off)"#,
        ),
        ("Logger", "Datei", ""),
    ] {
        let module = Module::parse("page \"Pool\"\n").unwrap();
        let mut lock = Lockfile::new();
        let adopted = adopt_one(
            &doc,
            &uuid(&base, block_type, title),
            "x",
            &module,
            &mut lock,
        )
        .unwrap();
        let mut declared = module.clone();
        declared.items = adopted.items;
        let text = declared.to_text();
        let want: Vec<&str> = want
            .trim_matches(['(', ')'])
            .split(", ")
            .filter(|w| !w.is_empty())
            .collect();
        for w in &want {
            assert!(text.contains(w), "{w} in {text}");
        }
        assert_eq!(text.matches(": ").count(), want.len(), "{text}");
    }
}

#[test]
fn settings_are_checked() {
    let e = error("post = Mailer(\"Post\")\n");
    assert!(e.contains("a new Mailer needs `Recipient:`"), "{e}");
    let e = error("post = Mailer(\"Post\", Recipient: \"a\", SmtpPwd: \"geheim\")\n");
    assert!(e.contains("a mail server and its password"), "{e}");
    let e = error("m = CSysM(\"M\", Severity: \"high\")\n");
    assert!(
        e.contains(r#""info", "warning", "important" or "critical""#),
        "{e}"
    );
    let e = error("t = Tracker(\"T\", Remanence: 1)\n");
    assert!(e.contains("Remanence"), "{e}");
    let lints = |src: &str| -> Vec<String> {
        lint_source(&Module::parse(src).unwrap())
            .unwrap()
            .iter()
            .map(|f| f.kind.label().to_string())
            .collect()
    };
    let found = lints("t = Tracker(\"T\", Messages: 150)\n");
    assert!(found.iter().any(|l| l == "out-of-range"), "{found:?}");
    let found = lints("t = Tracker(\"T\", Messages: 100)\n");
    assert!(!found.iter().any(|l| l == "out-of-range"), "{found:?}");
}

#[test]
fn a_declared_notification_takes_recipients() {
    let src = "frost = Notification(\"Frost\")\n\
               recipients alle\n\tuser \"carol\"\nend\n\
               frost.recipients = alle\n";
    let mut lock = Lockfile::new();
    let xml = try_compile(&fixture(), src, &mut lock).unwrap();
    let right = format!(
        r#"<PRM REF="{}" ACT="3"/>"#,
        uuid(&xml, "Notification", "Frost")
    );
    assert!(xml.contains(&right));
    // Removed, the right on it goes with it, and with it the list.
    let out = try_compile(&xml, "removed frost\n", &mut lock).unwrap();
    assert!(!out.contains("<PRM") || !out.contains(&right));
    assert!(!out.contains("<PH NUM=\"0\""));
    assert_eq!(out, fixture_after_removal(&xml));
}

/// The fixture itself, with the counters of the compile it came from.
fn fixture_after_removal(compiled: &str) -> String {
    let next = |xml: &str| {
        let at = xml.find("NextObj=\"").map(|i| i + 9)?;
        Some(xml[at..at + xml[at..].find('"')?].to_string())
    };
    let base = fixture();
    match (next(&base), next(compiled)) {
        (Some(a), Some(b)) => {
            base.replace(&format!("NextObj=\"{a}\""), &format!("NextObj=\"{b}\""))
        }
        _ => base,
    }
}

#[test]
fn a_target_in_use_is_not_removed() {
    let src = "extern cover = VirtualIn(title: \"Abdeckung offen\")\n\
               frost = Notification(\"Frost\")\n";
    let mut lock = Lockfile::new();
    let xml = try_compile(&fixture(), src, &mut lock).unwrap();
    // Somebody lets an input notify in Loxone Config: a message of a block is
    // in its `<IoData>`, the one drawn on a page is not.
    let u = uuid(&xml, "Notification", "Frost");
    let cover = uuid(&xml, "VirtualIn", "Abdeckung offen");
    let at = xml.find(&format!("U=\"{cover}\"")).unwrap();
    let end = at + xml[at..].find("</C>").unwrap();
    let message =
        format!("<LoggerMailer RefNotification=\"{u}\" On=\"x\" MinimumTime=\"5000\" NL=\"1\"/>");
    // A sensor mails its statistics to an attribute.
    let mailing = xml.replacen(
        &format!("U=\"{cover}\""),
        &format!("U=\"{cover}\" Mailer=\"{u}\""),
        1,
    );
    for used in [
        format!("{}{message}{}", &xml[..end], &xml[end..]),
        format!("{}<IoData>{message}</IoData>{}", &xml[..end], &xml[end..]),
        mailing,
    ] {
        let e = try_compile(
            &used,
            "extern cover = VirtualIn(title: \"Abdeckung offen\")\nremoved frost\n",
            &mut lock.clone(),
        )
        .unwrap_err();
        assert!(
            e.contains("the Notification \"Frost\"")
                && e.contains("still used by VirtualIn \"Abdeckung offen\""),
            "{e}"
        );
    }
}

#[test]
fn a_removed_block_leaves_no_reference() {
    let src = "eins = LightController2(\"Eins\")\n\
               zwei = LightController2(\"Zwei\")\n\
               alle = CentralLight(\"Alle\")\n\
               alarm = Alarm(\"Alarm\")\n";
    let mut lock = Lockfile::new();
    let xml = try_compile(&fixture(), src, &mut lock).unwrap();
    let u = |ty, title| uuid(&xml, ty, title);
    let (eins, zwei) = (u("LightController2", "Eins"), u("LightController2", "Zwei"));
    let set = |xml: &str, id: &str, attr: &str, v: &str| {
        xml.replacen(
            &format!("U=\"{id}\""),
            &format!("U=\"{id}\" {attr}=\"{v}\""),
            1,
        )
    };
    // The members, set in Loxone Config, and a right on both lights.
    let both = format!("{eins},{zwei}");
    let xml = set(&xml, &u("CentralLight", "Alle"), "rec", &both);
    let xml = set(&xml, &u("Alarm", "Alarm"), "Objects", &both);
    let hp = "<HP H=\"\" Sc=\"-2\" S=\"\" Alg=\"1\"/>";
    let xml = xml.replacen(
        hp,
        &format!(
            "{hp}<PH NUM=\"2\"><PRM REF=\"{eins}\" ACT=\"3\"/><PRM REF=\"{zwei}\" ACT=\"3\"/></PH>"
        ),
        1,
    );
    let one = src.replace("eins = LightController2(\"Eins\")\n", "") + "removed eins\n";
    let out = try_compile(&xml, &one, &mut lock).unwrap();
    assert!(!out.contains(&eins));
    assert!(out.contains(&format!(" rec=\"{zwei}\"")));
    assert!(out.contains(&format!(" Objects=\"{zwei}\"")));
    let ph = &out[out.find("<PH ").unwrap()..];
    let ph = &ph[..ph.find("</PH>").unwrap()];
    let rights: Vec<&str> = ph
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(
        rights,
        [
            "<PH NUM=\"1\">".to_string(),
            format!("<PRM REF=\"{zwei}\" ACT=\"3\"/>")
        ]
    );
    // The last one takes the empty lists along, as a save does.
    let none = one.replace("zwei = LightController2(\"Zwei\")\n", "") + "removed zwei\n";
    let out = try_compile(&out, &none, &mut lock).unwrap();
    for left in [zwei.as_str(), " rec=", " Objects=", "<PH "] {
        assert!(!out.contains(left), "{left}");
    }
}

/// A ref to a removed block stays on its page with `RefL=` for `Ref=` and
/// keeps its own wires, as after a deletion in Loxone Config (oracle
/// session 133).
#[test]
fn a_ref_to_a_removed_block_becomes_unassigned() {
    use loxone_config::logic::unassigned_refs;
    let src = "hell = Memory(\"Hell\")\nr = InputRef(mirrors: hell)\nn = Not(\"N\", In: r.AQ)\n\
               d = Not(\"D\", In: hell.AQ)\nfrei = InputRef(mirrors: hell)\n";
    let mut lock = Lockfile::new();
    let xml = try_compile(&fixture(), src, &mut lock).unwrap();
    let hell = uuid(&xml, "Memory", "Hell");
    // The refs as if drawn in Loxone Config: the source has only the block.
    let mut own = Lockfile::new();
    own.objects = lock.objects.clone();
    own.objects.retain(|slug, _| slug == "hell");
    let out = try_compile(&xml, "removed hell\n", &mut own).unwrap();
    assert!(!out.contains(&format!(" Ref=\"{hell}\"")));
    assert_eq!(out.matches(&format!(" RefL=\"{hell}\"")).count(), 2);
    // `Not` N keeps its wire to the ref, D has none left.
    let wire_of = |title: &str| {
        let at = out.find(&format!("Title=\"{title}\"")).unwrap();
        out[at..at + out[at..].find("</C>").unwrap()].contains("<In ")
    };
    assert!(wire_of("N") && !wire_of("D"));
    // Only the wired one is worth a warning, and only once.
    let doc = |s: &str| loxone_config::LoxoneDoc::parse(s.as_bytes()).unwrap();
    let found = unassigned_refs(&doc(&xml), &doc(&out));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("InputRef \"Hell\""), "{found:?}");
    let again = try_compile(&out, "removed hell\n", &mut own).unwrap();
    assert_eq!(again, out);
    assert!(unassigned_refs(&doc(&out), &doc(&again)).is_empty());
}

/// An input, an output or a block has its message in `<IoData>`.
#[test]
fn a_changed_message_of_an_input_is_a_change() {
    use loxone_config::diff;
    let xml = fixture();
    let cover = uuid(&xml, "VirtualIn", "Abdeckung offen");
    let at = xml.find(&format!("U=\"{cover}\"")).unwrap();
    let end = at + xml[at..].find("</C>").unwrap();
    let with = |text: &str| {
        let xml = format!(
            "{}<IoData><LoggerMailer RefLogger=\"{cover}\" On=\"{text}\"/></IoData>{}",
            &xml[..end],
            &xml[end..]
        );
        loxone_config::LoxoneDoc::parse(xml.as_bytes()).unwrap()
    };
    let (a, b) = (with("open"), with("wide open"));
    let changes = diff::diff(&a, &b).param_changes;
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].port_key, "message On");
    assert_ne!(
        diff::semantic_fingerprint(&a),
        diff::semantic_fingerprint(&b)
    );
    // The form of an older lock does not see it, as before.
    assert_eq!(
        diff::semantic_fingerprint_v20(&a),
        diff::semantic_fingerprint_v20(&b)
    );
}

/// The description of a notification joined in v21, so a file that has one
/// still matches the lock of an older release.
#[test]
fn a_described_notification_keeps_the_older_fingerprint() {
    use loxone_config::diff::{semantic_fingerprint, semantic_fingerprint_v20};
    let doc = |src: &str| {
        let xml = try_compile(&fixture(), src, &mut Lockfile::new()).unwrap();
        loxone_config::LoxoneDoc::parse(xml.as_bytes()).unwrap()
    };
    let plain = doc("frost = Notification(\"Frost\")\n");
    let described = doc("frost = Notification(\"Frost\", Desc: \"Cold\")\n");
    assert_eq!(
        semantic_fingerprint_v20(&plain),
        semantic_fingerprint_v20(&described)
    );
    assert_ne!(
        semantic_fingerprint(&plain),
        semantic_fingerprint(&described)
    );
}
