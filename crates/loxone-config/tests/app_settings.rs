//! The app settings from source: whether the app shows an object
//! (`Visu:`), its stars (`Rating:`), the favourite (`UseFav:`), the
//! visualization password (`VisuPwd:`) and the icon (`Icon:`). Each is carried from the base until the source binds it, written where a
//! save writes it, lifted by decompile and adopt, and seen by the diff.

use loxone_config::logic::{
    CompileOptions, DecompileOptions, DecompileScope, Module, adopt, compile, decompile,
};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

/// The temperature of the air device in the pool example: shown in the
/// app, in a room and a category.
const TEMP: &str = "30000010-0000-0100-ffff504f94112233";
/// Its battery state, not shown.
const BATTERY: &str = "30000011-0000-0110-ffff504f94112233";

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

fn fresh(src: &str) -> LoxoneDoc {
    build(&base(), src, &mut Lockfile::new())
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

/// The `<IoData>` of the object with this title or UUID, as written.
fn io(doc: &LoxoneDoc, object: &str) -> Option<String> {
    let o = doc
        .objects()
        .into_iter()
        .find(|o| o.uuid == object || o.title.as_deref() == Some(object))
        .unwrap();
    let el = doc.element_at(&o.path).unwrap();
    let io = el.child_elements().find(|c| c.name == "IoData")?;
    let attrs: Vec<String> = io
        .attrs
        .iter()
        .map(|a| format!(" {}=\"{}\"", a.name, a.value))
        .collect();
    let end = if io.self_closing { "/>" } else { "></IoData>" };
    Some(format!("<IoData{}{end}", attrs.concat()))
}

/// `doc` with the text of one `<IoData>` replaced, as an edit in Loxone
/// Config would leave it.
fn edited(doc: &LoxoneDoc, from: &str, to: &str) -> LoxoneDoc {
    let text = String::from_utf8(doc.to_bytes()).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    LoxoneDoc::parse(text.replace(from, to).as_bytes()).unwrap()
}

#[test]
fn a_new_block_takes_its_app_settings() {
    let out = fresh("p = PushButton(\"P\", UseFav: on, Rating: 4)\n");
    // Shown like every new push button, stars before the favourite.
    assert_eq!(
        io(&out, "P").as_deref(),
        Some(r#"<IoData Visu="true" Rating="4" UseInFav="true"/>"#)
    );
    // Without a setting the entry is Loxone Config's to write.
    assert_eq!(io(&fresh("p = PushButton(\"P\")\n"), "P"), None);
    // Off and 0 are no attribute.
    let out = fresh("p = PushButton(\"P\", Visu: off, Rating: 0, UseFav: off)\n");
    assert_eq!(io(&out, "P").as_deref(), Some("<IoData></IoData>"));
    // A flag starts hidden, a room alone does not show it.
    let out = fresh("m = Memory(\"M\", Visu: on)\n");
    assert_eq!(io(&out, "M").as_deref(), Some(r#"<IoData Visu="true"/>"#));
}

#[test]
fn an_icon_goes_by_its_name() {
    let icon = r#" IconV="00000153-00ff-0000-0000000000000000""#;
    let mut lock = Lockfile::new();
    let out = build(
        &base(),
        "v = VirtualIn(\"V\", Icon: \"lightbulb-3\")\n",
        &mut lock,
    );
    assert_eq!(
        io(&out, "V").unwrap(),
        format!(r#"<IoData Visu="true" St="2"{icon}/>"#)
    );
    let out = build(&out, "v = VirtualIn(\"V\", Icon: \"none\")\n", &mut lock);
    assert_eq!(io(&out, "V").unwrap(), r#"<IoData Visu="true" St="2"/>"#);

    // On an extern it is a claim. A symbol of the project has no name, and
    // comes back when the claim goes.
    let symbol = r#" IconV="00000000-0000-001a-2000000000000000""#;
    let before = io(&base(), TEMP).unwrap();
    let with = |icon: &str| before.replace("/>", &format!("{icon}/>"));
    let start = edited(&base(), &before, &with(symbol));
    let ext = format!("extern temp = LoxAIRAsensor(uuid: \"{TEMP}\")\n");
    let mut lock = Lockfile::new();
    let out = build(
        &start,
        &format!("{ext}temp.Icon = \"lightbulb-3\"\n"),
        &mut lock,
    );
    assert_eq!(io(&out, TEMP).unwrap(), with(icon));
    let back = build(&out, &ext, &mut lock);
    assert_eq!(back.to_bytes(), start.to_bytes());
}

#[test]
fn a_type_keeps_the_stars_loxone_config_starts_it_with() {
    let src = "k = AcControl(\"K\")\nk.room = \"Pool\"\n";
    let out = fresh(src);
    let entry = io(&out, "K").unwrap();
    assert!(entry.starts_with(r#"<IoData Visu="true" Pr=""#), "{entry}");
    assert!(entry.ends_with(r#" Rating="5"/>"#), "{entry}");
}

#[test]
fn an_unbound_setting_is_carried_and_a_bound_one_is_written() {
    let mut lock = Lockfile::new();
    let bare = "p = PushButton(\"P\")\n";
    let full = "p = PushButton(\"P\", Rating: 4)\n";
    let out = build(&base(), full, &mut lock);
    let gui = edited(
        &out,
        r#"<IoData Visu="true" Rating="4"/>"#,
        r#"<IoData Visu="true" Rating="7" UseInFav="true" IconV="0000015c-00ff-0000-0000000000000000"/>"#,
    );
    // Left out: every edit in Loxone Config stays.
    assert_eq!(build(&gui, bare, &mut lock).to_bytes(), gui.to_bytes());
    // Bound: only the stars go back.
    let claimed = build(&gui, full, &mut lock);
    assert_eq!(
        io(&claimed, "P").as_deref(),
        Some(
            r#"<IoData Visu="true" Rating="4" UseInFav="true" IconV="0000015c-00ff-0000-0000000000000000"/>"#
        )
    );
    let off = build(&gui, "p = PushButton(\"P\", UseFav: off)\n", &mut lock);
    assert!(!io(&off, "P").unwrap().contains("UseInFav"));
}

#[test]
fn defaults_and_constants_reach_the_settings() {
    let out = fresh(
        "let stars = 3\n\
         defaults PushButton(UseFav: on, Rating: stars)\n\
         p = PushButton(\"P\")\n\
         q = PushButton(\"Q\", UseFav: off)\n",
    );
    assert!(io(&out, "P").unwrap().contains(r#"Rating="3" UseInFav"#));
    assert_eq!(
        io(&out, "Q").as_deref(),
        Some(r#"<IoData Visu="true" Rating="3"/>"#)
    );
}

#[test]
fn virtual_inputs_and_outputs_have_them_too() {
    let caption = "\t\t<C Type=\"VirtualInCaption\"";
    let folder = "\t\t<C Type=\"VirtualOutCaption\" V=\"175\" \
                  U=\"300000aa-0000-0aa0-ffff504f94112233\" Title=\"Ausgänge\"/>\r\n";
    let base = edited(&base(), caption, &format!("{folder}{caption}"));
    let out = build(
        &base,
        "v = VirtualIn(\"V\", Rating: 2, UseFav: on)\n\
         aus = VirtualOut(\"Aus\", Address: \"http://192.0.2.10\")\n\
         o = VirtualOutCmd(\"O\", device: aus, CmdOn: \"/on\", Visu: on, Rating: 1)\n",
        &mut Lockfile::new(),
    );
    assert_eq!(
        io(&out, "V").as_deref(),
        Some(r#"<IoData Visu="true" Rating="2" UseInFav="true" St="2"/>"#)
    );
    let entry = io(&out, "O").unwrap();
    assert!(
        entry.starts_with(r#"<IoData Visu="true" Rating="1""#),
        "{entry}"
    );
}

#[test]
fn an_extern_is_claimed_and_given_back() {
    let mut lock = Lockfile::new();
    let ext = format!(
        "extern temp = LoxAIRAsensor(uuid: \"{TEMP}\")\n\
         extern batterie = LoxAIRsensor(uuid: \"{BATTERY}\")\n"
    );
    let src = format!("{ext}temp.Rating = 5\ntemp.UseFav = on\nbatterie.Visu = on\n");
    let before = base();
    let out = build(&before, &src, &mut lock);
    assert!(
        io(&out, TEMP)
            .unwrap()
            .ends_with(r#" Rating="5" UseInFav="true" St="4"/>"#)
    );
    assert!(
        io(&out, BATTERY)
            .unwrap()
            .starts_with(r#"<IoData Visu="true" Cr="#)
    );
    // The claims gone, the values from before are back.
    let back = build(&out, &ext, &mut lock);
    assert_eq!(io(&back, TEMP), io(&before, TEMP));
    assert_eq!(io(&back, BATTERY), io(&before, BATTERY));
    assert!(lock.set_originals.is_empty());
}

#[test]
fn refusals_name_what_a_setting_takes() {
    let e = err("p = PushButton(Rating: 11)\n");
    assert!(e.contains("`p.Rating` takes 0 to 10 stars"), "{e}");
    assert!(err("p = PushButton(Rating: 2.5)\n").contains("0 to 10 stars"));
    assert!(err("p = PushButton(Rating: on)\n").contains("0 to 10 stars"));
    let e = err("p = PushButton(UseFav: 1)\n");
    assert!(e.contains("is on or off"), "{e}");
    let e = err("p = PushButton(Icon: \"lightbulb3\")\n");
    assert!(e.contains("did you mean `lightbulb-3`?"), "{e}");
    assert!(err("p = PushButton(Icon: on)\n").contains("the name of an icon in quotes"));
    // A gate has no entry in the app.
    let e = err("g = And(Rating: 1)\n");
    assert!(e.contains("Rating"), "{e}");
    let switch = "extern s = Switch(uuid: \"30000005-0000-0050-ffff504f94112233\")\n";
    let e = err(&format!("{switch}s.Rating = 1\n"));
    assert!(
        e.contains("does not know the app settings of a Switch"),
        "{e}"
    );
    // An input Loxone Config never gave an entry.
    let e = err("extern w = VirtualIn(iname: \"VI1\")\nw.Rating = 1\n");
    assert!(e.contains("Save the project once in Loxone Config"), "{e}");
}

/// The password is asked for where Loxone Config has the field (oracle
/// session 128), and written where a save writes it.
#[test]
fn the_password_goes_where_loxone_config_has_the_field() {
    let out = fresh(
        "p = PushButton(\"P\", VisuPwd: on, Rating: 4)\n\
         q = PushButton(\"Q\", VisuPwd: off)\n\
         v = VirtualIn(\"V\", VisuPwd: on)\n",
    );
    assert_eq!(
        io(&out, "P").unwrap(),
        r#"<IoData Visu="true" VisuPwd="true" Rating="4"/>"#
    );
    assert_eq!(io(&out, "Q").unwrap(), r#"<IoData Visu="true"/>"#);
    assert!(io(&out, "V").unwrap().contains(r#"VisuPwd="true""#));
    let text = adopt(&out).unwrap().0.to_text();
    assert_eq!(text.matches("VisuPwd: on").count(), 1, "{text}");
    assert!(!text.contains("VisuPwd: off"), "{text}");
    for ty in ["SmokeAlarm", "State", "StateV", "WindowsMonitor", "Ping"] {
        let e = err(&format!("b = {ty}(\"B\", VisuPwd: on)\n"));
        assert!(e.contains("unknown port `VisuPwd`"), "{ty}: {e}");
    }
}

const ALL: &str = "\
p = PushButton(\"P\", Rating: 4, UseFav: on, Icon: \"garage\")
q = PushButton(\"Q\", Visu: off)
k = AcControl(\"K\", Rating: 0)
m = Memory(\"M\", Visu: on)
v = VirtualIn(\"V\", UseFav: on)
";

#[test]
fn decompile_lifts_what_differs_from_a_new_block() {
    let out = fresh(ALL);
    for scope in [DecompileScope::Full, DecompileScope::ManagedOnly] {
        let options = DecompileOptions {
            scope,
            ..Default::default()
        };
        let text = decompile(&out, &options).unwrap().0.to_text();
        for want in [
            "Rating: 4",
            "UseFav: on",
            "Icon: \"garage\"",
            "Visu: off",
            "Rating: 0",
            "Visu: on",
        ] {
            assert!(text.contains(want), "{want}: {text}");
        }
    }
    let plain = fresh("p = PushButton(\"P\", Visu: on)\nm = Memory(\"M\", Visu: off)\n");
    let text = decompile(&plain, &DecompileOptions::default())
        .unwrap()
        .0
        .to_text();
    assert!(!text.contains("Visu"), "{text}");
}

#[test]
fn an_adopted_page_compiles_to_the_same_bytes() {
    let out = fresh(ALL);
    let (module, mut lock, _) = adopt(&out).unwrap();
    let text = module.to_text();
    assert!(text.contains("Rating: 4"), "{text}");
    let again = build(&out, &text, &mut lock);
    assert_eq!(out.to_bytes(), again.to_bytes());
}

#[test]
fn the_diff_and_the_fingerprint_see_them() {
    use loxone_config::diff;
    let a = fresh(ALL);
    let changes = [
        (r#" Rating="4""#, r#" Rating="5""#, "Rating", Some("5")),
        (
            r#" Rating="4" UseInFav="true""#,
            r#" Rating="4""#,
            "UseFav",
            None,
        ),
        (
            "<IoData></IoData>",
            r#"<IoData Visu="true"/>"#,
            "Visu",
            Some("true"),
        ),
        (
            r#" IconV="0000011d-00ff-"#,
            r#" IconV="00000153-00ff-"#,
            "Icon",
            Some("lightbulb-3"),
        ),
    ];
    for (from, to, name, value) in changes {
        let b = edited(&a, from, to);
        let d = diff::diff(&a, &b);
        assert_eq!(d.param_changes.len(), 1, "{name}");
        assert_eq!(d.param_changes[0].port_key, name);
        assert_eq!(d.param_changes[0].to.as_deref(), value);
        assert_ne!(
            diff::semantic_fingerprint(&a),
            diff::semantic_fingerprint(&b)
        );
        // An older lock's fingerprint is blind to them, so an upgrade
        // alone never reads as drift.
        assert_eq!(
            diff::semantic_fingerprint_v19(&a),
            diff::semantic_fingerprint_v19(&b)
        );
    }
}

/// A block minted without a room or a setting has no app entry, and a save
/// gives it the type's own: no change to the diff or the fingerprint.
#[test]
fn the_entry_a_save_fills_in_is_no_change() {
    use loxone_config::diff;
    let a = fresh("p = PushButton(\"Bare\")\nk = AcControl(\"Bare AC\")\n");
    assert_eq!(io(&a, "Bare"), None);
    assert_eq!(io(&a, "Bare AC"), None);
    // What a save of such a file holds, from the blocks minted with their
    // default settings bound.
    let b = fresh("p = PushButton(\"Bare\", Visu: on)\nk = AcControl(\"Bare AC\", Visu: on)\n");
    assert_eq!(io(&b, "Bare").as_deref(), Some(r#"<IoData Visu="true"/>"#));
    assert_eq!(
        io(&b, "Bare AC").as_deref(),
        Some(r#"<IoData Visu="true" Rating="5"/>"#)
    );
    assert!(diff::diff(&a, &b).param_changes.is_empty());
    assert_eq!(
        diff::semantic_fingerprint(&a),
        diff::semantic_fingerprint(&b)
    );
    // Hiding the block is still one.
    let hidden = fresh("p = PushButton(\"Bare\", Visu: off)\nk = AcControl(\"Bare AC\")\n");
    assert_eq!(diff::diff(&a, &hidden).param_changes.len(), 1);
}

/// What a save writes for a setting nobody made is no change either: Loxone
/// Config 17.3.12.11 saved each of these blocks with the attributes below.
#[test]
fn a_default_a_save_writes_is_no_change() {
    use loxone_config::diff;
    let a = fresh(
        "m = Memory(\"Flag\")\np = PulseAt(\"Pulse\")\nf = Formula(\"Sum\")\nc = Code16(\"Program\")\n",
    );
    let set = |text: String, ty: &str, attrs: &str| {
        let tag = format!("<C Type=\"{ty}\" ");
        assert_eq!(text.matches(&tag).count(), 1, "{ty}");
        text.replace(&tag, &format!("{tag}{attrs} "))
    };
    let mut saved = String::from_utf8(a.to_bytes()).unwrap();
    for (ty, attrs) in [
        ("Memory", r#"Tp="0""#),
        ("PulseAt", r#"Sec="0" Typ="0""#),
        ("Formula", r#"Formula="""#),
        ("Code16", r#"Code="""#),
    ] {
        saved = set(saved, ty, attrs);
    }
    let b = LoxoneDoc::parse(saved.as_bytes()).unwrap();
    let changes = diff::diff(&a, &b).param_changes;
    assert!(changes.is_empty(), "{changes:?}");
    assert_eq!(
        diff::semantic_fingerprint(&a),
        diff::semantic_fingerprint(&b)
    );
    // Another value is one.
    let later = LoxoneDoc::parse(saved.replace(r#"Sec="0""#, r#"Sec="60""#).as_bytes()).unwrap();
    assert_eq!(diff::diff(&a, &later).param_changes.len(), 1);
    assert_ne!(
        diff::semantic_fingerprint(&a),
        diff::semantic_fingerprint(&later)
    );
}

/// A lock of an older release is blind to a setting that joined later, and
/// must stay so: the settings of v21 do not enter v20. And the first such
/// setting in a file must not read as in sync against a lock of today.
#[test]
fn the_fingerprint_v21_is_apart_from_the_older_forms() {
    use loxone_config::diff::{semantic_fingerprint, semantic_fingerprint_v20};
    let without = fresh("p = PushButton(\"Bell\")\n");
    let with = fresh("p = PushButton(\"Bell\", Hint: \"Press\")\n");
    let old = semantic_fingerprint_v20(&with);
    assert_eq!(old, semantic_fingerprint_v20(&without));
    assert_ne!(old, semantic_fingerprint(&without));
    assert_ne!(semantic_fingerprint(&with), semantic_fingerprint(&without));
}
