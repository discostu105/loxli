//! User groups from source (D162): a declared `UserGroup` is minted with what
//! Loxone Config 17.3 gives one it creates, its rights are written as the bits
//! and the entries a save writes, and its members stay the Miniserver's.

use loxone_config::access::Change;
use loxone_config::diff::diff;
use loxone_config::logic::{CompileOptions, Module, adopt_one, compile};
use loxone_config::uuid::parse_serial;
use loxone_config::xml::Element;
use loxone_config::{Lockfile, LoxoneDoc};

const FAMILY: &str = "00000040-0000-0000-ffff000000000001";
const INNER: &str = "00000041-0000-0000-ffff000000000001";
const NOBODY: &str = "00000042-0000-0000-ffff000000000001";
const ADMINS: &str = "00000043-0000-0000-ffff000000000001";
const EMPTY: &str = "00000044-0000-0000-ffff000000000001";
const ALWAYS: &str = "00000050-0000-0000-ffff000000000001";
const ANNA: &str = "00000060-0000-0000-ffff000000000001";

/// The `Permission` object with `PT=n`.
fn right(n: u8) -> String {
    format!("000001{n:02x}-0000-0000-ffff000000000001")
}

/// A project with the groups of a new one, a family with a group in it and an
/// empty group, as Loxone Config 17.3 saves them.
fn base_text() -> String {
    let rights: String = (1..=12)
        .map(|n| {
            format!(
                "\t\t\t<C Type=\"Permission\" V=\"179\" U=\"{}\" Title=\"Recht {n}\" Cl=\"0,0,0\" WF=\"16384\" PT=\"{n}\"/>\r\n",
                right(n)
            )
        })
        .collect();
    let (apps, own, edit) = (right(3), right(9), right(6));
    format!(
        "<ControlList Version=\"283\" NextObj=\"50\" NextConst=\"1\" NextNote=\"1\" NextMem=\"1\">\r\n\
         \t<C Type=\"Document\" V=\"17031112\" U=\"00000001-0000-0000-ffff000000000001\" Title=\"Haus\" ConfigVersion=\"17031112\">\r\n\
         \t\t<C Type=\"LoxCaption\" V=\"179\" U=\"00000005-0000-0000-ffff000000000001\" Title=\"Betriebszeiten\" Cl=\"0,0,0\" WF=\"16384\" CaptionType=\"11\" SubType=\"11\">\r\n\
         \t\t\t<C Type=\"SwitchingTimer\" V=\"179\" U=\"{ALWAYS}\" Title=\"Immer\" WF=\"16384\" M=\"3\" N=\"7\" FIX=\"1\"/>\r\n\
         \t\t</C>\r\n\
         \t\t<C Type=\"LoxCaption\" V=\"179\" U=\"00000006-0000-0000-ffff000000000001\" Title=\"Rechte\" Cl=\"0,0,0\" WF=\"16384\" CaptionType=\"12\" SubType=\"12\">\r\n\
         {rights}\
         \t\t</C>\r\n\
         \t\t<C Type=\"LoxCaption\" V=\"179\" U=\"00000007-0000-0000-ffff000000000001\" Title=\"Benutzer und Berechtigungen\" Cl=\"0,0,0\" WF=\"16384\" CaptionType=\"20\" SubType=\"20\">\r\n\
         \t\t\t<C Type=\"UserCaption\" V=\"179\" U=\"00000008-0000-0000-ffff000000000001\" Title=\"Benutzer\" WF=\"16384\">\r\n\
         \t\t\t\t<C Type=\"User\" V=\"179\" U=\"{ANNA}\" Title=\"anna\" WF=\"16384\" UsR=\"129\"/>\r\n\
         \t\t\t</C>\r\n\
         \t\t\t<C Type=\"UserGroupCaption\" V=\"179\" U=\"00000009-0000-0000-ffff000000000001\" Title=\"Benutzergruppen\" WF=\"16384\">\r\n\
         \t\t\t\t<C Type=\"UserGroup\" V=\"178\" U=\"{FAMILY}\" Title=\"Familie\" WF=\"16384\" Rights=\"1025\" User=\"{ANNA}\" UserGroups=\"{INNER}\" LEd=\"500000000\" TMR=\"{ALWAYS}\">\r\n\
         \t\t\t\t\t<PH NUM=\"2\">\r\n\
         \t\t\t\t\t\t<PRM REF=\"{apps}\" ACT=\"3\"/>\r\n\
         \t\t\t\t\t\t<PRM REF=\"{own}\" ACT=\"3\"/>\r\n\
         \t\t\t\t\t</PH>\r\n\
         \t\t\t\t</C>\r\n\
         \t\t\t\t<C Type=\"UserGroup\" V=\"178\" U=\"{INNER}\" Title=\"Kinder\" WF=\"16384\" Rights=\"1153\" User=\"\" UserGroups=\"\" TMR=\"{ALWAYS}\">\r\n\
         \t\t\t\t\t<PH NUM=\"1\">\r\n\
         \t\t\t\t\t\t<PRM REF=\"{edit}\" ACT=\"3\"/>\r\n\
         \t\t\t\t\t</PH>\r\n\
         \t\t\t\t</C>\r\n\
         \t\t\t\t<C Type=\"UserGroup\" V=\"178\" U=\"{NOBODY}\" Title=\"Niemand\" WF=\"16384\" UgType=\"3\" User=\"\" UserGroups=\"\" TMR=\"{ALWAYS}\"/>\r\n\
         \t\t\t\t<C Type=\"UserGroup\" V=\"178\" U=\"{ADMINS}\" Title=\"Vollzugriff\" WF=\"16384\" Rights=\"-1\" UgType=\"4\" User=\"\" UserGroups=\"\" TMR=\"{ALWAYS}\"/>\r\n\
         \t\t\t\t<C Type=\"UserGroup\" V=\"178\" U=\"{EMPTY}\" Title=\"Gäste\" WF=\"16384\" Rights=\"16385\" User=\"\" UserGroups=\"\" TMR=\"{ALWAYS}\">\r\n\
         \t\t\t\t\t<PH NUM=\"1\">\r\n\
         \t\t\t\t\t\t<PRM REF=\"{apps}\" ACT=\"3\"/>\r\n\
         \t\t\t\t\t</PH>\r\n\
         \t\t\t\t</C>\r\n\
         \t\t\t</C>\r\n\
         \t\t</C>\r\n\
         \t\t<C Type=\"Page\" V=\"175\" U=\"0000000a-0000-0000-ffff000000000001\" Title=\"Regeln\"></C>\r\n\
         \t</C>\r\n\
         </ControlList>\r\n"
    )
}

fn text(doc: &LoxoneDoc) -> String {
    String::from_utf8(doc.xml.to_bytes()).unwrap()
}

fn base() -> LoxoneDoc {
    LoxoneDoc::parse(base_text().as_bytes()).unwrap()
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

fn find(doc: &LoxoneDoc, pred: impl Fn(&Element) -> bool) -> Option<&Element> {
    fn walk<'a>(el: &'a Element, pred: &dyn Fn(&Element) -> bool) -> Option<&'a Element> {
        if pred(el) {
            return Some(el);
        }
        el.child_elements().find_map(|c| walk(c, pred))
    }
    walk(&doc.xml.root, &pred)
}

fn group<'a>(doc: &'a LoxoneDoc, title: &str) -> &'a Element {
    find(doc, |e| {
        e.attr("Type") == Some("UserGroup") && e.attr("Title") == Some(title)
    })
    .unwrap_or_else(|| panic!("no group {title:?}"))
}

fn attrs(el: &Element) -> Vec<(&str, &str)> {
    el.attrs
        .iter()
        .map(|a| (a.name.as_str(), a.value.as_str()))
        .collect()
}

/// `PT=` and the attributes after `REF=` of every entry, and `NUM=`.
fn entries(el: &Element) -> (Vec<(String, String)>, Option<&str>) {
    let Some(list) = el.child_elements().find(|e| e.name == "PH") else {
        return (Vec::new(), None);
    };
    let entries = list.child_elements().map(|p| {
        let object = p.attr("REF").unwrap();
        let n = (1..=12).find(|n| right(*n) == object).unwrap();
        let rest: Vec<String> = (p.attrs.iter().skip(1))
            .map(|a| format!("{}={}", a.name, a.value))
            .collect();
        (n.to_string(), rest.join(" "))
    });
    (entries.collect(), list.attr("NUM"))
}

fn pair(n: &str, rest: &str) -> (String, String) {
    (n.into(), rest.into())
}

fn build(src: &str) -> LoxoneDoc {
    compile(
        &base(),
        &Module::parse(src).unwrap(),
        &mut Lockfile::default(),
        &opts(),
    )
    .unwrap()
}

fn refused(src: &str) -> String {
    compile(
        &base(),
        &Module::parse(src).unwrap(),
        &mut Lockfile::default(),
        &opts(),
    )
    .unwrap_err()
    .to_string()
}

/// The source and the lockfile after adopting a group of `doc`.
fn adopted(doc: &LoxoneDoc, uuid: &str) -> (String, Lockfile) {
    let mut lock = Lockfile::default();
    let mut module = Module::parse("").unwrap();
    let items = adopt_one(doc, uuid, "gruppe", &module, &mut lock).unwrap();
    module.items.extend(items.items);
    (module.to_text(), lock)
}

/// Compiles `src` for the adopted group `uuid`.
fn change(uuid: &str, src: &str) -> loxone_config::Result<LoxoneDoc> {
    let (_, mut lock) = adopted(&base(), uuid);
    compile(&base(), &Module::parse(src).unwrap(), &mut lock, &opts())
}

#[test]
fn a_new_group_is_what_loxone_config_creates() {
    let out = build("nachbarn = UserGroup(\"Nachbarn\")\n");
    let new = group(&out, "Nachbarn");
    let uuid = new.attr("U").unwrap();
    assert_eq!(
        attrs(new),
        [
            ("Type", "UserGroup"),
            ("V", "179"),
            ("U", uuid),
            ("Title", "Nachbarn"),
            ("WF", "16384"),
            ("User", ""),
            ("UserGroups", ""),
            ("TMR", ALWAYS),
        ]
    );
    assert_eq!(new.children.len(), 0);
    // last in the folder, and nothing else changed
    let folder = find(&out, |e| e.attr("Type") == Some("UserGroupCaption")).unwrap();
    let last = folder.child_elements().last().unwrap();
    assert_eq!(last.attr("Title"), Some("Nachbarn"));
    let line = text(&out)
        .lines()
        .find(|l| l.contains("Nachbarn"))
        .unwrap()
        .to_string();
    assert!(line.ends_with("/>"), "{line}");
    let rest: Vec<String> = text(&out)
        .lines()
        .filter(|l| !l.contains("Nachbarn") && !l.contains("<ControlList"))
        .map(str::to_string)
        .collect();
    let base = base_text();
    let was: Vec<&str> = base
        .lines()
        .filter(|l| !l.contains("<ControlList"))
        .collect();
    assert_eq!(rest, was);
}

#[test]
fn a_recompile_against_the_deployed_config_changes_nothing() {
    let src = "nachbarn = UserGroup(\"Nachbarn\", Rights: \"apps, config\", Denies: \"ftp\", \
               NoStatusPush: on, Desc: \"Von nebenan\")\n";
    let mut lock = Lockfile::default();
    let out = compile(&base(), &Module::parse(src).unwrap(), &mut lock, &opts()).unwrap();
    let deployed = LoxoneDoc::parse(&out.xml.to_bytes()).unwrap();
    let again = compile(&deployed, &Module::parse(src).unwrap(), &mut lock, &opts()).unwrap();
    assert_eq!(text(&again), text(&out));
}

#[test]
fn rights_are_bits_and_entries() {
    let out = build(
        "nachbarn = UserGroup(\"Nachbarn\", Rights: \"own password, apps, config\", \
         Denies: \"ftp\", NoStatusPush: on, Desc: \"Von nebenan\")\n",
    );
    let new = group(&out, "Nachbarn");
    assert_eq!(new.attrs[1].name, "Desc");
    assert_eq!(new.attr("Desc"), Some("Von nebenan"));
    let names: Vec<&str> = new.attrs[5..].iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        ["WF", "Rights", "Denies", "User", "UserGroups", "SL", "TMR"]
    );
    // apps, config with update and backup, own password
    let sum = (1 | 4 | 512 | 1024 | 2048).to_string();
    assert_eq!(new.attr("Rights"), Some(sum.as_str()));
    assert_eq!(new.attr("Denies"), Some("8"));
    assert_eq!(new.attr("SL"), Some("true"));
    let (list, count) = entries(new);
    let granted = |n| pair(n, "ACT=3");
    assert_eq!(
        list,
        [
            granted("3"),
            granted("1"),
            pair("2", "ACT=16 DENY=true"),
            granted("8"),
            granted("9"),
            granted("10"),
        ]
    );
    assert_eq!(count, Some("6"));
}

#[test]
fn an_adopted_group_reads_back_as_it_is() {
    for (uuid, want) in [
        (
            FAMILY,
            "gruppe = UserGroup(\"Familie\", Rights: \"apps, own password\")\n",
        ),
        (
            INNER,
            "gruppe = UserGroup(\"Kinder\", Rights: \"apps, edit interface, own password\")\n",
        ),
        // a right without a word stays in the file
        (EMPTY, "gruppe = UserGroup(\"Gäste\", Rights: \"apps\")\n"),
    ] {
        let (src, mut lock) = adopted(&base(), uuid);
        assert_eq!(src, want);
        let out = compile(&base(), &Module::parse(&src).unwrap(), &mut lock, &opts()).unwrap();
        assert_eq!(text(&out), base_text(), "{want}");
        // leaving the rights out leaves them alone as well
        let title = want.split('"').nth(1).unwrap();
        let out = change(uuid, &format!("gruppe = UserGroup(\"{title}\")\n")).unwrap();
        assert_eq!(text(&out), base_text(), "{title}");
    }
}

#[test]
fn a_built_in_group_stays_loxone_configs() {
    for uuid in [NOBODY, ADMINS] {
        let mut lock = Lockfile::default();
        let module = Module::parse("").unwrap();
        let err = adopt_one(&base(), uuid, "gruppe", &module, &mut lock).unwrap_err();
        assert!(
            err.to_string().contains("comes with Loxone Config"),
            "{err}"
        );
    }
}

#[test]
fn a_renamed_group_keeps_its_members_and_rights() {
    let out = change(FAMILY, "gruppe = UserGroup(\"Eltern\")\n").unwrap();
    let want = base_text().replace("Title=\"Familie\"", "Title=\"Eltern\"");
    assert_eq!(text(&out), want);
}

#[test]
fn a_right_goes_from_granted_to_denied_and_back() {
    let out = change(
        EMPTY,
        "gruppe = UserGroup(\"Gäste\", Rights: \"none\", Denies: \"apps\")\n",
    )
    .unwrap();
    let el = group(&out, "Gäste");
    // the bit without a word stays
    assert_eq!(
        (el.attr("Rights"), el.attr("Denies")),
        (Some("16384"), Some("1"))
    );
    assert_eq!(
        entries(el),
        (vec![pair("3", "ACT=16 DENY=true")], Some("1"))
    );
    let out = change(EMPTY, "gruppe = UserGroup(\"Gäste\", Rights: \"none\")\n").unwrap();
    let el = group(&out, "Gäste");
    assert_eq!(
        (el.attr("Rights"), el.attr("Denies")),
        (Some("16384"), None)
    );
    assert_eq!(entries(el), (Vec::new(), None));
}

#[test]
fn the_groups_inside_follow_the_rights_of_the_outer_one() {
    let out = change(
        FAMILY,
        "gruppe = UserGroup(\"Familie\", Rights: \"apps, scenes\")\n",
    )
    .unwrap();
    assert_eq!(group(&out, "Familie").attr("Rights"), Some("65"));
    let inner = group(&out, "Kinder");
    // its own "edit interface", and the two of the family
    assert_eq!(inner.attr("Rights"), Some("193"));
    assert_eq!(entries(inner).0, [pair("6", "ACT=3")]);
}

#[test]
fn managing_users_brings_the_own_password_along() {
    let bits = |out: &LoxoneDoc, title: &str| {
        let el = group(out, title);
        let get = |a| el.attr(a).map_or(0, |v: &str| v.parse::<i64>().unwrap());
        (get("Rights"), get("Denies"))
    };
    let out = build("neu = UserGroup(\"Neu\", Rights: \"users\")\n");
    assert_eq!(bits(&out, "Neu"), (256 | 1024, 0));
    let own = |act| pair("9", act);
    assert_eq!(
        entries(group(&out, "Neu")).0,
        [pair("7", "ACT=3"), own("ACT=3")]
    );
    // denied, a group has the one without the other, and it stays so
    let src = "neu = UserGroup(\"Neu\", Rights: \"users\", Denies: \"own password\")\n";
    let mut lock = Lockfile::default();
    let module = Module::parse(src).unwrap();
    let out = compile(&base(), &module, &mut lock, &opts()).unwrap();
    assert_eq!(bits(&out, "Neu"), (256, 1024));
    assert_eq!(
        entries(group(&out, "Neu")).0,
        [pair("7", "ACT=3"), own("ACT=16 DENY=true")]
    );
    let again = compile(&out, &module, &mut lock, &opts()).unwrap();
    assert_eq!(text(&again), text(&out));
    // no longer denied, it comes along again
    let uuid = group(&out, "Neu").attr("U").unwrap().to_string();
    let src = format!("extern neu = UserGroup(uuid: \"{uuid}\")\nneu.Denies = \"none\"\n");
    let module = Module::parse(&src).unwrap();
    let out = compile(&out, &module, &mut Lockfile::default(), &opts()).unwrap();
    assert_eq!(bits(&out, "Neu"), (256 | 1024, 0));
}

#[test]
fn what_is_not_known_is_refused() {
    let new = |args: &str| format!("neu = UserGroup(\"Neu\", {args})\n");
    let err = refused(&new("Rights: \"apps, bakup\""));
    assert!(err.contains("`bakup` is none of them"), "{err}");
    let err = refused(&new("Rights: \"config\", Denies: \"backup\""));
    assert!(err.contains("brings both `update` and `backup`"), "{err}");
    let err = refused("neu = UserGroup(\"Familie\")\n");
    assert!(err.contains("already exists"), "{err}");
    let err = refused(&new(&format!("User: \"{ANNA}\"")));
    assert!(err.contains("user group"), "{err}");
    // a group in another one, and denying in one with groups in it
    let err = change(INNER, "gruppe = UserGroup(\"Kinder\", Rights: \"apps\")\n").unwrap_err();
    assert!(
        err.to_string().contains("is in the group \"Familie\""),
        "{err}"
    );
    let src = "gruppe = UserGroup(\"Familie\", Denies: \"ftp\")\n";
    let err = change(FAMILY, src).unwrap_err();
    assert!(err.to_string().contains("has groups in it"), "{err}");
}

#[test]
fn only_an_empty_group_can_be_removed() {
    let remove = |uuid: &str| {
        let (_, mut lock) = adopted(&base(), uuid);
        let opts = CompileOptions {
            allow_removals: true,
            ..opts()
        };
        compile(&base(), &Module::parse("").unwrap(), &mut lock, &opts)
    };
    let err = remove(FAMILY).unwrap_err().to_string();
    assert!(err.contains("1 user(s) are in it"), "{err}");
    let err = remove(INNER).unwrap_err().to_string();
    assert!(err.contains("it is in the group \"Familie\""), "{err}");
    let out = remove(EMPTY).unwrap();
    assert!(!text(&out).contains("Gäste"));
    assert_eq!(group(&out, "Familie").attr("Rights"), Some("1025"));
}

/// Compiles `src` against `doc` with the lockfile of an earlier compile.
fn again(doc: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> LoxoneDoc {
    let doc = LoxoneDoc::parse(&doc.xml.to_bytes()).unwrap();
    compile(&doc, &Module::parse(src).unwrap(), lock, &opts()).unwrap()
}

#[test]
fn the_rights_of_a_group_of_loxone_config_can_be_claimed() {
    let gone = "extern gaeste = UserGroup(title: \"Gäste\")\n";
    let src = format!(
        "{gone}gaeste.Rights = \"apps, backup\"\ngaeste.Denies = \"ftp\"\n\
         gaeste.NoStatusPush = on\ngaeste.Desc = \"Besuch\"\n"
    );
    let mut lock = Lockfile::default();
    let out = again(&base(), &src, &mut lock);
    let el = group(&out, "Gäste");
    let names: Vec<&str> = el.attrs.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Type",
            "Desc",
            "V",
            "U",
            "Title",
            "WF",
            "Rights",
            "Denies",
            "User",
            "UserGroups",
            "SL",
            "TMR"
        ]
    );
    // the bit without a word stays
    let sum = (16384 | 1 | 2048).to_string();
    assert_eq!(el.attr("Rights"), Some(sum.as_str()));
    assert_eq!(el.attr("Denies"), Some("8"));
    assert_eq!(
        entries(el),
        (
            vec![
                pair("3", "ACT=3"),
                pair("2", "ACT=16 DENY=true"),
                pair("10", "ACT=3")
            ],
            Some("3")
        )
    );
    // nothing more on a second compile, and all of it goes with the source
    assert_eq!(text(&again(&out, &src, &mut lock)), text(&out));
    assert_eq!(text(&again(&out, gone, &mut lock)), base_text());
}

#[test]
fn a_claim_on_the_outer_group_reaches_the_inner_one() {
    let src = "extern familie = UserGroup(title: \"Familie\")\nfamilie.Rights = \"apps\"\n";
    let out = build(src);
    assert_eq!(group(&out, "Familie").attr("Rights"), Some("1"));
    assert_eq!(group(&out, "Kinder").attr("Rights"), Some("129"));
}

#[test]
fn a_claim_follows_the_same_rules() {
    let err = refused("extern x = UserGroup(title: \"Vollzugriff\")\nx.Rights = \"apps\"\n");
    assert!(err.contains("comes with Loxone Config"), "{err}");
    let err = refused("extern x = UserGroup(title: \"Niemand\")\nx.Desc = \"Keiner\"\n");
    assert!(err.contains("comes with Loxone Config"), "{err}");
    let err = refused("extern x = UserGroup(title: \"Kinder\")\nx.Rights = \"apps\"\n");
    assert!(
        err.contains("`x`") && err.contains("is in the group"),
        "{err}"
    );
    let err = refused("extern x = UserGroup(title: \"Gäste\")\nx.Rights = \"bakup\"\n");
    assert!(err.contains("`bakup` is none of them"), "{err}");
    // off and an empty text are what a save leaves out
    let src = "extern x = UserGroup(title: \"Gäste\")\nx.NoStatusPush = off\nx.Desc = \"\"\n";
    assert_eq!(text(&build(src)), base_text());
}

/// What the diff says about the group with this title.
fn told(before: &LoxoneDoc, after: &LoxoneDoc, title: &str) -> Vec<Change> {
    (diff(before, after).access.into_iter())
        .filter(|a| a.title.as_deref() == Some(title))
        .map(|a| a.change)
        .collect()
}

fn property(name: &'static str, from: &str, to: &str) -> Change {
    Change::Property {
        name,
        from: Some(from.into()),
        to: Some(to.into()),
    }
}

#[test]
fn the_diff_names_the_rights_of_a_new_group() {
    let out = build("x = UserGroup(\"Technik\", Rights: \"users, backup\", Denies: \"ftp\")\n");
    assert_eq!(
        told(&base(), &out, "Technik"),
        [
            Change::Added,
            property(
                "rights",
                "none",
                "User Management, Change Own Passwords, Miniserver Backup"
            ),
            property("denied rights", "none", "FTP"),
        ]
    );
}

#[test]
fn the_diff_tells_an_entry_that_the_bits_do_not_have() {
    let with = |entries: &str| {
        let own = format!("\t\t\t\t\t\t<PRM REF=\"{}\" ACT=\"3\"/>\r\n", right(9));
        let text = base_text().replacen(&own, &format!("{own}{entries}"), 1);
        LoxoneDoc::parse(text.as_bytes()).unwrap()
    };
    // LOXONE Config, which `Rights=` does not say
    let odd = with(&format!("<PRM REF=\"{}\" ACT=\"3\"/>\r\n", right(1)));
    let changes = told(&base(), &odd, "Familie");
    assert!(
        matches!(&changes[..], [Change::UiRights { added, .. }] if added[0].on.uuid == right(1)),
        "{changes:?}"
    );
    let same = told(&base(), &with(""), "Familie");
    assert_eq!(same, []);
}
