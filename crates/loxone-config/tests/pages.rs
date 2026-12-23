//! Pages from source: `page "T" (room: "…")` creates the page a base
//! lacks (D56), `(was: "…")` renames one (D140) and `removed page "T"`
//! deletes an empty one (D154).

use loxone_config::logic::{CompileOptions, Module, compile, lint_removed_pages};
use loxone_config::uuid::parse_serial;
use loxone_config::{Lockfile, LoxoneDoc};

const BASE: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n\
<ControlList Version=\"1\" NextObj=\"50\" NextConst=\"1\" NextNote=\"1\" NextMem=\"1\">\r\n\
\t<C Type=\"Document\" V=\"17020000\" U=\"20000000-0000-0001-ffff504f94112233\" Title=\"Haus\" ConfigVersion=\"17020000\">\r\n\
\t\t<C Type=\"CategoryCaption\" V=\"178\" U=\"20000000-0000-0002-ffff504f94112233\" Title=\"Kategorien\">\r\n\
\t\t\t<C Type=\"Category\" V=\"178\" U=\"20000000-0000-0003-ffff504f94112233\" Title=\"Nicht zugeordnet\" First=\"true\"/>\r\n\
\t\t\t<C Type=\"Category\" V=\"178\" U=\"20000000-0000-0004-ffff504f94112233\" Title=\"Beleuchtung\"/>\r\n\
\t\t</C>\r\n\
\t\t<C Type=\"PlaceCaption\" V=\"178\" U=\"20000000-0000-0005-ffff504f94112233\" Title=\"R\u{e4}ume\">\r\n\
\t\t\t<C Type=\"Place\" V=\"178\" U=\"20000000-0000-0006-ffff504f94112233\" Title=\"Nicht zugeordnet\" First=\"true\"/>\r\n\
\t\t\t<C Type=\"Place\" V=\"178\" U=\"20000000-0000-0007-ffff504f94112233\" Title=\"K\u{fc}che\"/>\r\n\
\t\t</C>\r\n\
\t\t<C Type=\"Program\" V=\"178\" U=\"20000000-0000-0008-ffff504f94112233\" Title=\"Loxone Miniserver\">\r\n\
\t\t\t<C Type=\"Page\" V=\"178\" U=\"20000000-0000-0009-ffff504f94112233\" Title=\"Automatik-Regeln\" SpNo=\"1\">\r\n\
\t\t\t\t<IoData Cr=\"20000000-0000-0003-ffff504f94112233\" Pr=\"20000000-0000-0006-ffff504f94112233\"/>\r\n\
\t\t\t</C>\r\n\
\t\t\t<C Type=\"Page\" V=\"178\" U=\"20000000-0000-000a-ffff504f94112233\" Title=\"K\u{fc}che\">\r\n\
\t\t\t\t<IoData Cr=\"20000000-0000-0003-ffff504f94112233\" Pr=\"20000000-0000-0007-ffff504f94112233\"/>\r\n\
\t\t\t</C>\r\n\
\t\t\t<C Type=\"Page\" V=\"178\" U=\"20000000-0000-000b-ffff504f94112233\" Title=\"Zentral\">\r\n\
\t\t\t\t<IoData Cr=\"20000000-0000-0003-ffff504f94112233\" Pr=\"20000000-0000-0007-ffff504f94112233\"/>\r\n\
\t\t\t</C>\r\n\
\t\t</C>\r\n\
\t</C>\r\n\
</ControlList>";

/// Two files of one module: `a` on the page "Küche", `b` on a page the
/// source creates. The second file's `page` line is where the tests
/// below vary the title and the arguments.
const SRC: &str = "page \"K\u{fc}che\"\n\n\
                   a = Not()\n\n\
                   page \"K\u{fc}che Logik\" (room: \"K\u{fc}che\")\n\n\
                   b = Not(In: a.Q)\n";

/// [`SRC`] (or a variation of it) as the module of its files: the text
/// splits before every `page` line but the first.
fn parse_paged(src: &str) -> Module {
    let mut files: Vec<String> = Vec::new();
    for line in src.lines() {
        if line.starts_with("page \"") || files.is_empty() {
            files.push(String::new());
        }
        let file = files.last_mut().unwrap();
        file.push_str(line);
        file.push('\n');
    }
    assert!(files.len() >= 2, "two page lines");
    Module::from_fragments(files.iter().map(|f| Module::parse_fragment(f).unwrap()))
}

fn base() -> LoxoneDoc {
    LoxoneDoc::parse(BASE.as_bytes()).unwrap()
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

/// Program's pages in document order, as (title, uuid).
fn pages(doc: &LoxoneDoc) -> Vec<(String, String)> {
    doc.objects()
        .into_iter()
        .filter(|o| o.block_type == "Page")
        .map(|o| (o.title.unwrap_or_default(), o.uuid))
        .collect()
}

fn page_of(doc: &LoxoneDoc, lock: &Lockfile, slug: &str) -> String {
    let objs = doc.objects();
    let block = objs
        .iter()
        .find(|o| o.uuid == lock.objects[slug].uuid)
        .unwrap();
    objs.iter()
        .filter(|o| o.block_type == "Page" && block.path.starts_with(&o.path))
        .max_by_key(|o| o.path.len())
        .and_then(|o| o.title.clone())
        .unwrap()
}

fn text(doc: &LoxoneDoc) -> String {
    String::from_utf8(doc.to_bytes()).unwrap()
}

#[test]
fn a_missing_page_with_a_room_is_created_sorted_in() {
    let module = parse_paged(SRC);
    let mut lock = Lockfile::new();
    let out = compile(&base(), &module, &mut lock, &opts()).unwrap();

    let titles: Vec<String> = pages(&out).into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        titles,
        [
            "Automatik-Regeln",
            "K\u{fc}che",
            "K\u{fc}che Logik",
            "Zentral"
        ]
    );
    let uuid = &lock.pages["K\u{fc}che Logik"];
    assert!(uuid.ends_with("-ffff504f94112233"), "minted: {uuid}");
    assert_eq!(page_of(&out, &lock, "a"), "K\u{fc}che");
    assert_eq!(page_of(&out, &lock, "b"), "K\u{fc}che Logik");
    // The element Loxone Config's "Neue Seite" writes: room and the
    // unassigned category through IoData.
    let xml = text(&out);
    assert!(
        xml.contains(&format!(
            "<C Type=\"Page\" V=\"178\" U=\"{uuid}\" Title=\"K\u{fc}che Logik\" WF=\"16384\">\r\n\
             \t\t\t\t<IoData Cr=\"20000000-0000-0003-ffff504f94112233\" \
             Pr=\"20000000-0000-0007-ffff504f94112233\"/>\r\n"
        )),
        "{xml}"
    );

    // A recompile against the same (undeployed) base: same page, same
    // bytes, same lock.
    let mut again = lock.clone();
    let out2 = compile(&base(), &module, &mut again, &opts()).unwrap();
    assert_eq!(out2.to_bytes(), out.to_bytes());
    assert_eq!(again, lock);

    // Against the deployed output: nothing more is created.
    let mut deployed = lock.clone();
    let out3 = compile(&out, &module, &mut deployed, &opts()).unwrap();
    assert_eq!(pages(&out3), pages(&out));
    assert_eq!(deployed.pages, lock.pages);
}

/// The GUI does not re-sort, so a base's page list need not be sorted: a
/// new page goes behind the last page sorting at or before it, and never
/// ahead of the special pages.
#[test]
fn a_created_page_follows_its_predecessor_in_title_order() {
    let unsorted = BASE.replace("Title=\"Zentral\"", "Title=\"Diele\"");
    let unsorted = LoxoneDoc::parse(unsorted.as_bytes()).unwrap();
    for (title, want) in [
        (
            "Abstellraum",
            ["Automatik-Regeln", "Abstellraum", "K\u{fc}che", "Diele"],
        ),
        // Diele is out of order; what sorts after it follows it.
        (
            "Keller",
            ["Automatik-Regeln", "K\u{fc}che", "Diele", "Keller"],
        ),
        (
            "Zimmer",
            ["Automatik-Regeln", "K\u{fc}che", "Diele", "Zimmer"],
        ),
    ] {
        let src = SRC.replace("K\u{fc}che Logik", title);
        let out = compile(&unsorted, &parse_paged(&src), &mut Lockfile::new(), &opts()).unwrap();
        let titles: Vec<String> = pages(&out).into_iter().map(|(t, _)| t).collect();
        assert_eq!(titles, want, "{title}");
    }
}

#[test]
fn a_page_loxone_config_has_is_used_not_created() {
    let module = parse_paged(&SRC.replace("K\u{fc}che Logik", "Zentral"));
    let mut lock = Lockfile::new();
    let out = compile(&base(), &module, &mut lock, &opts()).unwrap();
    assert_eq!(pages(&out), pages(&base()));
    assert!(lock.pages.is_empty());
    assert_eq!(page_of(&out, &lock, "b"), "Zentral");
}

#[test]
fn without_a_room_a_missing_page_stays_an_error() {
    let module = parse_paged(&SRC.replace(" (room: \"K\u{fc}che\")", ""));
    let e = compile(&base(), &module, &mut Lockfile::new(), &opts()).unwrap_err();
    assert!(e.to_string().contains("(room: \"…\")"), "{e}");
}

#[test]
fn room_and_category_are_checked() {
    let compile_src =
        |src: String| compile(&base(), &parse_paged(&src), &mut Lockfile::new(), &opts());
    let e = compile_src(SRC.replace("room: \"K\u{fc}che\"", "room: \"Keller\"")).unwrap_err();
    assert!(e.to_string().contains("no room titled \"Keller\""), "{e}");
    let e =
        compile_src(SRC.replace("room: \"K\u{fc}che\"", "room: \"Nicht zugeordnet\"")).unwrap_err();
    assert!(e.to_string().contains("needs a real room"), "{e}");
    let out = compile_src(SRC.replace(
        "room: \"K\u{fc}che\"",
        "room: \"K\u{fc}che\", category: \"Beleuchtung\"",
    ))
    .unwrap();
    assert!(text(&out).contains("<IoData Cr=\"20000000-0000-0004-ffff504f94112233\""));
    let e = compile_src(format!(
        "{SRC}page \"K\u{fc}che Logik\" (room: \"Nicht zugeordnet\")\n"
    ))
    .unwrap_err();
    assert!(e.to_string().contains("two different"), "{e}");
}

#[test]
fn a_created_page_renamed_in_loxone_config_is_refused() {
    let module = parse_paged(SRC);
    let mut lock = Lockfile::new();
    let out = compile(&base(), &module, &mut lock, &opts()).unwrap();
    let renamed = text(&out).replace("Title=\"K\u{fc}che Logik\"", "Title=\"Logik\"");
    let renamed = LoxoneDoc::parse(renamed.as_bytes()).unwrap();
    let e = compile(&renamed, &module, &mut lock.clone(), &opts()).unwrap_err();
    assert!(
        e.to_string()
            .contains("is titled \"Logik\" in the base config"),
        "{e}"
    );

    // Following the rename in source releases the page to Loxone Config.
    let followed = parse_paged(&SRC.replace(
        "page \"K\u{fc}che Logik\" (room: \"K\u{fc}che\")",
        "page \"Logik\"",
    ));
    let out = compile(&renamed, &followed, &mut lock, &opts()).unwrap();
    assert!(lock.pages.is_empty());
    assert_eq!(page_of(&out, &lock, "b"), "Logik");
}

#[test]
fn page_arguments_parse_and_print() {
    let m = Module::parse("page \"P\" (room: \"R\", category: \"C\")  # x\n").unwrap();
    assert_eq!(
        m.to_text(),
        "page \"P\" (room: \"R\", category: \"C\") # x\n"
    );
    for bad in [
        "page \"P\" (category: \"C\")\n",
        "page \"P\" (room: R)\n",
        "page \"P\" (floor: \"R\")\n",
        "page \"P\" (room: \"R\", room: \"S\")\n",
    ] {
        assert!(Module::parse(bad).is_err(), "{bad}");
    }
}

/// The module of a directory: each fragment parsed alone, then merged.
fn fragments(files: &[&str]) -> Module {
    Module::from_fragments(files.iter().map(|f| Module::parse_fragment(f).unwrap()))
}

#[test]
fn a_page_governs_only_its_own_fragment() {
    // `b` comes after `page "Zentral"` in the merged item list, but in
    // another file: it takes the default page (the document's first),
    // as it would on its own. Within one file the page still carries.
    let module = fragments(&[
        "page \"Zentral\"\n\na = Not()\n\nc = Not(In: a.Q)\n",
        "b = Not(In: a.Q)\n",
    ]);
    module.validate().unwrap();
    let mut lock = Lockfile::new();
    let out = compile(&base(), &module, &mut lock, &opts()).unwrap();
    assert_eq!(page_of(&out, &lock, "a"), "Zentral");
    assert_eq!(page_of(&out, &lock, "c"), "Zentral");
    assert_eq!(page_of(&out, &lock, "b"), "Automatik-Regeln");
    // The compile options' default page is the default for every file.
    let mut lock = Lockfile::new();
    let out = compile(
        &base(),
        &module,
        &mut lock,
        &CompileOptions {
            page_title: Some("K\u{fc}che".into()),
            ..opts()
        },
    )
    .unwrap();
    assert_eq!(page_of(&out, &lock, "b"), "K\u{fc}che");
    // The fragment boundary is not printed.
    assert_eq!(
        module.to_text(),
        "page \"Zentral\"\n\na = Not()\nc = Not(In: a.Q)\nb = Not(In: a.Q)\n"
    );
}

#[test]
fn a_fragment_without_a_page_in_a_paged_module_is_linted() {
    use loxone_config::logic::{LintKind, lint_source};
    let lint = |m: &Module| -> Vec<String> {
        lint_source(m)
            .unwrap()
            .into_iter()
            .filter(|f| f.kind == LintKind::DefaultPage)
            .map(|f| format!("{}: {}", f.slug, f.detail))
            .collect()
    };
    let module = fragments(&[
        "page \"Zentral\"\n\na = Not()\n",
        "# no page\nv = VirtualIn()\n\nb = Not(In: v.Q)\n\nc = Not(In: b.Q)\n",
        "page \"K\u{fc}che\"\n\nd = Not(In: c.Q)\n",
    ]);
    let found = lint(&module);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("b: 2 blocks before any"), "{found:?}");
    // Object-tree items (a VirtualIn, a Mode) take no page: not flagged.
    let module = fragments(&[
        "page \"Zentral\"\n\na = Not(In: v.Q)\n",
        "v = VirtualIn()\n",
    ]);
    assert!(lint(&module).is_empty());
    // A module without any `page` uses the default page throughout.
    let module = fragments(&["a = Not()\n", "b = Not(In: a.Q)\n"]);
    assert!(lint(&module).is_empty());
    // A `page` line below a statement is a parse error, not a lint.
    let e = Module::parse("a = Not()\n\npage \"Zentral\"\n\nb = Not(In: a.Q)\n").unwrap_err();
    assert!(e.to_string().contains("file's header"), "{e}");
}

// Renames: `page "New" (was: "Old")`.

const PLAIN: &[&str] = &[
    "page \"K\u{fc}che\"\n\na = Not()\n",
    "page \"Zentral\"\n\nb = Not(In: a.Q)\n",
];

/// The pages swap titles along a chain: "Küche" becomes "Büro", and
/// "Zentral" takes the title "Küche" gives up.
const RENAMED: &[&str] = &[
    "page \"B\u{fc}ro\" (was: \"K\u{fc}che\")\n\na = Not()\n",
    "page \"K\u{fc}che\" (was: \"Zentral\")\n\nb = Not(In: a.Q)\n",
];

const KUECHE: &str = "20000000-0000-000a-ffff504f94112233";
const ZENTRAL: &str = "20000000-0000-000b-ffff504f94112233";

#[test]
fn a_page_is_renamed_and_its_blocks_stay() {
    let mut lock = Lockfile::new();
    let first = compile(&base(), &fragments(PLAIN), &mut lock, &opts()).unwrap();
    let out = compile(&first, &fragments(RENAMED), &mut lock, &opts()).unwrap();
    assert_eq!(
        pages(&out)[1..],
        [
            ("B\u{fc}ro".to_string(), KUECHE.to_string()),
            ("K\u{fc}che".to_string(), ZENTRAL.to_string()),
        ]
    );
    assert_eq!(page_of(&out, &lock, "a"), "B\u{fc}ro");
    assert_eq!(page_of(&out, &lock, "b"), "K\u{fc}che");
    assert_eq!(lock.page_renames["K\u{fc}che"], ZENTRAL);
    // Only the titles changed.
    assert_eq!(
        text(&out),
        text(&first)
            .replace("Title=\"K\u{fc}che\">", "Title=\"B\u{fc}ro\">")
            .replace("Title=\"Zentral\">", "Title=\"K\u{fc}che\">")
    );

    // Again onto the same base, and onto the output (after the push).
    let again = compile(&first, &fragments(RENAMED), &mut lock.clone(), &opts()).unwrap();
    assert_eq!(again.to_bytes(), out.to_bytes());
    let pushed = compile(&out, &fragments(RENAMED), &mut lock.clone(), &opts()).unwrap();
    assert_eq!(pushed.to_bytes(), out.to_bytes());

    // Once the base carries the new titles, `was:` can go.
    let done = [
        "page \"B\u{fc}ro\"\n\na = Not()\n",
        "page \"K\u{fc}che\"\n\nb = Not(In: a.Q)\n",
    ];
    let mut released = lock.clone();
    let kept = compile(&out, &fragments(&done), &mut released, &opts()).unwrap();
    assert_eq!(kept.to_bytes(), out.to_bytes());
    assert!(released.page_renames.is_empty());
    // Before the push it cannot: nothing renames the page.
    let e = compile(&first, &fragments(&done), &mut lock.clone(), &opts()).unwrap_err();
    assert!(e.to_string().contains("B\u{fc}ro"), "{e}");
}

#[test]
fn a_new_block_goes_on_the_page_under_its_new_title() {
    let mut lock = Lockfile::new();
    let first = compile(&base(), &fragments(PLAIN), &mut lock, &opts()).unwrap();
    let more = [
        RENAMED[0],
        "page \"K\u{fc}che\" (was: \"Zentral\")\n\nb = Not(In: a.Q)\nc = Not(In: b.Q)\n",
    ];
    let out = compile(&first, &fragments(&more), &mut lock, &opts()).unwrap();
    assert_eq!(page_of(&out, &lock, "c"), "K\u{fc}che");
    let c = &lock.objects["c"];
    assert_eq!(c.page_uuid.as_deref(), Some(ZENTRAL));
}

#[test]
fn a_created_page_keeps_its_uuid_when_renamed() {
    let mut lock = Lockfile::new();
    let created = compile(&base(), &parse_paged(SRC), &mut lock, &opts()).unwrap();
    let uuid = lock.pages["K\u{fc}che Logik"].clone();
    let renamed = SRC.replace(
        "page \"K\u{fc}che Logik\" (room: \"K\u{fc}che\")",
        "page \"Logik\" (was: \"K\u{fc}che Logik\", room: \"K\u{fc}che\")",
    );
    let out = compile(&created, &parse_paged(&renamed), &mut lock, &opts()).unwrap();
    assert!(pages(&out).contains(&("Logik".to_string(), uuid.clone())));
    assert_eq!(lock.pages["Logik"], uuid);
    assert_eq!(page_of(&out, &lock, "b"), "Logik");
    // A base from before the page was pushed gets it under its new title.
    let fresh = compile(&base(), &parse_paged(&renamed), &mut lock.clone(), &opts()).unwrap();
    assert!(pages(&fresh).contains(&("Logik".to_string(), uuid)));
}

#[test]
fn renames_that_would_guess_are_refused() {
    let mut lock = Lockfile::new();
    let first = compile(&base(), &fragments(PLAIN), &mut lock, &opts()).unwrap();
    for (files, want) in [
        (
            // The new title belongs to a page that keeps it.
            vec![
                "page \"Zentral\" (was: \"K\u{fc}che\")\n\na = Not()\n",
                "page \"Zentral\"\n\nb = Not(In: a.Q)\n",
            ],
            "is titled \"Zentral\" already",
        ),
        (
            vec![
                "page \"B\u{fc}ro\" (was: \"K\u{fc}che\")\n\na = Not()\n",
                "page \"Flur\" (was: \"K\u{fc}che\")\n\nb = Not(In: a.Q)\n",
            ],
            "are both renamed from",
        ),
        (
            vec![
                "page \"B\u{fc}ro\" (was: \"K\u{fc}che\")\n\na = Not()\n",
                "page \"B\u{fc}ro\" (was: \"Zentral\")\n\nb = Not(In: a.Q)\n",
            ],
            "renamed from two titles",
        ),
    ] {
        let e = compile(&first, &fragments(&files), &mut lock.clone(), &opts()).unwrap_err();
        assert!(e.to_string().contains(want), "{files:?}: {e}");
    }

    // Renamed again in Loxone Config after the source renamed it.
    let out = compile(&first, &fragments(RENAMED), &mut lock, &opts()).unwrap();
    let gui = text(&out).replace("Title=\"B\u{fc}ro\">", "Title=\"Lager\">");
    let gui = LoxoneDoc::parse(gui.as_bytes()).unwrap();
    let e = compile(&gui, &fragments(RENAMED), &mut lock, &opts()).unwrap_err();
    assert!(
        e.to_string()
            .contains("is titled \"Lager\" in the base config"),
        "{e}"
    );
}

#[test]
fn was_parses_and_prints() {
    let m = Module::parse("page \"P\" (was: \"O\", room: \"R\")\n").unwrap();
    assert_eq!(m.to_text(), "page \"P\" (was: \"O\", room: \"R\")\n");
    let m = Module::parse("page \"P\" (was: \"O\")\n").unwrap();
    assert_eq!(m.to_text(), "page \"P\" (was: \"O\")\n");
    for bad in [
        "page \"P\" (was: \"P\")\n",
        "page \"P\" (was: \"O\", category: \"C\")\n",
        "page \"P\" (was: \"O\", was: \"Q\")\n",
    ] {
        assert!(Module::parse(bad).is_err(), "{bad}");
    }
}

/// [`BASE`] with the page "Zentral" titled `title` and `objects` on it.
fn zentral(title: &str, objects: &str) -> LoxoneDoc {
    let page = "Title=\"Zentral\">\r\n\
                \t\t\t\t<IoData Cr=\"20000000-0000-0003-ffff504f94112233\" Pr=\"20000000-0000-0007-ffff504f94112233\"/>\r\n";
    assert!(BASE.contains(page));
    let new = page.replace("Zentral", title) + objects;
    LoxoneDoc::parse(BASE.replace(page, &new).as_bytes()).unwrap()
}

/// A `Not` drawn in Loxone Config.
const DRAWN: &str = "\t\t\t\t<C Type=\"Not\" V=\"178\" U=\"20000000-0000-0010-ffff504f94112233\" Title=\"Gezeichnet\" Px=\"0\" Py=\"0\" Px2=\"1536\" Py2=\"768\" Nio=\"2\">\r\n\
     \t\t\t\t\t<Co K=\"I\" U=\"20000000-0000-0011-00ff504f94112233\"/>\r\n\
     \t\t\t\t\t<Co K=\"Q\" U=\"20000000-0000-0012-01ff504f94112233\"/>\r\n\
     \t\t\t\t</C>\r\n";

fn run(base: &LoxoneDoc, src: &str, lock: &mut Lockfile) -> Result<LoxoneDoc, String> {
    let module = Module::parse(src).map_err(|e| e.to_string())?;
    compile(base, &module, lock, &opts()).map_err(|e| e.to_string())
}

fn titles(doc: &LoxoneDoc) -> Vec<String> {
    pages(doc).into_iter().map(|(t, _)| t).collect()
}

#[test]
fn an_empty_page_is_deleted() {
    let mut lock = Lockfile::new();
    let out = run(&base(), "removed page \"Zentral\"\n", &mut lock).unwrap();
    assert_eq!(titles(&out), ["Automatik-Regeln", "K\u{fc}che"]);
    // The page's lines and nothing else.
    let before = text(&base());
    let start = before
        .find("\t\t\t<C Type=\"Page\" V=\"178\" U=\"20000000-0000-000b")
        .unwrap();
    let len = before[start..].find("\t\t\t</C>\r\n").unwrap() + "\t\t\t</C>\r\n".len();
    let expected = format!("{}{}", &before[..start], &before[start + len..]);
    assert_eq!(text(&out), expected);
}

/// Until the base has lost the page, every compile deletes it again, also
/// once the statement is gone. Then the lock forgets it.
#[test]
fn a_deleted_page_stays_deleted_until_the_push() {
    let mut lock = Lockfile::new();
    let src = "removed page \"Zentral\"\n";
    let out = run(&base(), src, &mut lock).unwrap();
    let pinned = lock.removed_pages.clone();
    assert_eq!(pinned.values().collect::<Vec<_>>(), ["Zentral"]);

    for src in [src, "", ""] {
        let again = run(&base(), src, &mut lock).unwrap();
        assert_eq!(text(&again), text(&out));
        assert_eq!(lock.removed_pages, pinned);
    }
    let deployed = run(&out, "", &mut lock).unwrap();
    assert_eq!(text(&deployed), text(&out));
    assert!(lock.removed_pages.is_empty());
    // A page of that title made later is another page.
    let new = run(&base(), "", &mut lock).unwrap();
    assert_eq!(titles(&new).len(), 3);
}

#[test]
fn a_page_with_anything_on_it_is_not_deleted() {
    let refused =
        |base: &LoxoneDoc, src: &str, lock: &mut Lockfile| run(base, src, lock).unwrap_err();
    // Drawn in Loxone Config.
    let base_drawn = zentral("Zentral", DRAWN);
    let e = refused(
        &base_drawn,
        "removed page \"Zentral\"\n",
        &mut Lockfile::new(),
    );
    assert!(e.contains("not empty"), "{e}");
    assert!(e.contains("Not \"Gezeichnet\""), "{e}");
    assert!(!e.contains("of the source"), "{e}");

    // Built from source: the block still pinned there.
    let mut lock = Lockfile::new();
    let out = run(&base(), "page \"Zentral\"\n\na = Not()\n", &mut lock).unwrap();
    let e = refused(
        &out,
        "a = Not()\n\nremoved page \"Zentral\"\n",
        &mut lock.clone(),
    );
    assert!(e.contains("`a` of the source"), "{e}");
    assert!(!e.contains("does not manage"), "{e}");
    // Without the block it goes, both in one compile.
    let src = "removed a\nremoved page \"Zentral\"\n";
    let gone = run(&out, src, &mut lock).unwrap();
    assert_eq!(text(&gone), {
        let mut fresh = Lockfile::new();
        let page_only = run(&base(), "removed page \"Zentral\"\n", &mut fresh).unwrap();
        text(&page_only).replace("NextObj=\"50\"", "NextObj=\"51\"")
    });

    // The list ends somewhere.
    let many: String = (0..8)
        .map(|i| DRAWN.replace("20000000-0000-001", &format!("2000000{i}-0000-001")))
        .collect();
    let e = refused(
        &zentral("Zentral", &many),
        "removed page \"Zentral\"\n",
        &mut Lockfile::new(),
    );
    assert!(e.contains("and 3 more"), "{e}");
}

/// Drawn on after the compile, before the push: with the statement it is
/// refused, without it the page stays.
#[test]
fn a_page_used_again_before_the_push_is_kept() {
    let mut lock = Lockfile::new();
    let src = "removed page \"Zentral\"\n";
    run(&base(), src, &mut lock).unwrap();
    let used = zentral("Zentral", DRAWN);
    let e = run(&used, src, &mut lock.clone()).unwrap_err();
    assert!(e.contains("not empty"), "{e}");
    let mut kept = lock.clone();
    let out = run(&used, "", &mut kept).unwrap();
    assert_eq!(text(&out), text(&used));
    assert!(kept.removed_pages.is_empty());

    // Renamed in Loxone Config, or named in the source again.
    let renamed = zentral("Wichtig", "");
    let mut kept = lock.clone();
    let out = run(&renamed, "", &mut kept).unwrap();
    assert_eq!(text(&out), text(&renamed));
    assert!(kept.removed_pages.is_empty());
    let out = run(&base(), "page \"Zentral\"\n", &mut lock).unwrap();
    assert_eq!(text(&out), text(&base()));
    assert!(lock.removed_pages.is_empty());
}

/// A page the source made: its file goes, the statement comes.
#[test]
fn a_created_page_is_deleted() {
    let mut lock = Lockfile::new();
    let out = compile(&base(), &parse_paged(SRC), &mut lock, &opts()).unwrap();
    let src = "page \"K\u{fc}che\"\n\na = Not()\n\nremoved b\nremoved page \"K\u{fc}che Logik\"\n";
    let gone = run(&out, src, &mut lock).unwrap();
    assert_eq!(titles(&gone), titles(&base()));
    assert!(lock.pages.is_empty());
    // Before it was ever pushed there is nothing to delete.
    let mut lock = Lockfile::new();
    compile(&base(), &parse_paged(SRC), &mut lock, &opts()).unwrap();
    let gone = run(&base(), src, &mut lock).unwrap();
    assert_eq!(titles(&gone), titles(&base()));
    assert!(lock.removed_pages.is_empty());
}

#[test]
fn which_page_must_be_clear() {
    let e = |base: &LoxoneDoc, src: &str| run(base, src, &mut Lockfile::new()).unwrap_err();
    let twice = zentral("K\u{fc}che", "");
    let msg = e(&twice, "removed page \"K\u{fc}che\"\n");
    assert!(msg.contains("2 pages have this title"), "{msg}");
    let msg = e(&base(), "removed page \"Automatik-Regeln\"\n");
    assert!(msg.contains("Only Loxone Config can delete it"), "{msg}");

    for (src, want) in [
        (
            "page \"Zentral\"\n\nremoved page \"Zentral\"\n",
            "contradicts",
        ),
        (
            "page \"Neu\" (was: \"Zentral\")\n\nremoved page \"Zentral\"\n",
            "which renames it",
        ),
        ("removed page \"A\"\nremoved page \"A\"\n", "duplicate"),
        ("removed page\n", "removed page \"<Title>\""),
        ("removed page Zentral\n", "removed page \"<Title>\""),
        ("removed page \"\"\n", "must not be empty"),
        ("removed \"Zentral\"\n", "removed page \"<Title>\""),
    ] {
        let msg = e(&base(), src);
        assert!(msg.contains(want), "{src}: {msg}");
    }
}

#[test]
fn a_finished_page_removal_is_linted() {
    let src = "removed page \"Zentral\"\nremoved page \"Zentrl\" # Tippfehler\n";
    let module = Module::parse(src).unwrap();
    assert_eq!(
        module.to_text(),
        "removed page \"Zentral\"\nremoved page \"Zentrl\" # Tippfehler\n"
    );
    let slugs = |doc: &LoxoneDoc| -> Vec<String> {
        let findings = lint_removed_pages(&module, doc);
        findings.into_iter().map(|f| f.slug).collect()
    };
    assert_eq!(slugs(&base()), ["Zentrl"]);
    let out = compile(&base(), &module, &mut Lockfile::new(), &opts()).unwrap();
    assert_eq!(slugs(&out), ["Zentral", "Zentrl"]);
}
