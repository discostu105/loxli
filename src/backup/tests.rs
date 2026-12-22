use super::*;
use loxone_client::ftp::RemoteEntry;
use std::collections::{BTreeMap, VecDeque};
use std::io::Read;

const OLD: &str = "/prog/sps_0100_20260101120000.zip";
const NEW: &str = "/prog/sps_0101_20260201120000.LoxCC";

/// What a request for a file gets.
#[derive(Clone)]
enum Answer {
    Sends(Vec<u8>),
    Refuses,
    /// The connection breaks.
    Breaks,
}

use Answer::{Breaks, Refuses, Sends};

/// A Miniserver with these files. Each request for a file takes its next
/// answer; the last one stays.
#[derive(Default)]
struct Fake {
    files: BTreeMap<String, (u64, VecDeque<Answer>)>,
    empty_dirs: Vec<&'static str>,
    unlistable: Option<&'static str>,
    listed: Vec<String>,
    read: Vec<String>,
}

fn loxcc(xml: &str) -> Vec<u8> {
    loxone_config::archive::compress_loxcc(xml.as_bytes()).unwrap()
}

fn program_zip() -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("sps0.LoxCC", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&loxcc("<ControlList Version=\"1\"/>"))
        .unwrap();
    zip.finish().unwrap().into_inner()
}

impl Fake {
    /// A small Miniserver: two program files, settings, a log, and what is
    /// left out by default.
    fn miniserver() -> Self {
        Fake::default()
            .with(OLD, &program_zip())
            .with(NEW, &loxcc("<ControlList Version=\"2\"/>"))
            .with("/sys/config.xml", b"<config/>")
            .with("/sys/custom/K\u{fc}che S\u{fc}d.LoxCC", b"custom")
            .with("/log/def.log", b"log line 1\n")
            .with("/update/firmware.upd", b"firmware")
            .with("/web/index.html", b"<html/>")
            .with("/temp/x", b"x")
    }

    fn with(self, path: &str, content: &[u8]) -> Self {
        self.answering(path, content.len(), [Sends(content.into())])
    }

    fn answering<const N: usize>(mut self, path: &str, size: usize, answers: [Answer; N]) -> Self {
        self.files
            .insert(path.into(), (size as u64, answers.into()));
        self
    }
}

impl Source for Fake {
    fn list(&mut self, dir: &str) -> Result<DirRead> {
        self.listed.push(dir.into());
        if self.unlistable == Some(dir) {
            return Ok(DirRead::Refused("451 read error".into()));
        }
        let prefix = if dir == "/" {
            "/".into()
        } else {
            format!("{dir}/")
        };
        let mut entries: Vec<RemoteEntry> = Vec::new();
        // An empty directory is a path that ends with a slash.
        let empty: Vec<_> = self.empty_dirs.iter().map(|d| format!("{d}/")).collect();
        let files = self.files.iter().map(|(path, (size, _))| (path, size));
        for (path, size) in files.chain(empty.iter().map(|d| (d, &0))) {
            let Some(rest) = path.strip_prefix(&prefix).filter(|r| !r.is_empty()) else {
                continue;
            };
            let (name, kind) = match rest.split_once('/') {
                Some((name, _)) => (name, EntryKind::Directory),
                None if rest.starts_with("link") => (rest, EntryKind::Other),
                None => (rest, EntryKind::File),
            };
            if entries.iter().all(|e| e.name != name) {
                entries.push(RemoteEntry {
                    name: name.into(),
                    kind,
                    size: *size,
                });
            }
        }
        Ok(DirRead::Entries(entries))
    }

    fn read(&mut self, path: &str, on_bytes: &mut dyn FnMut(usize)) -> Result<FileRead> {
        self.read.push(path.into());
        let answers = &mut self.files.get_mut(path).expect("a listed file").1;
        let answer = if answers.len() > 1 {
            answers.pop_front().unwrap()
        } else {
            answers[0].clone()
        };
        match answer {
            Sends(data) => {
                on_bytes(data.len());
                Ok(FileRead::Content(data))
            }
            Refuses => Ok(FileRead::Refused("550 No such file".into())),
            Breaks => bail!("Failed to download {path}: connection closed"),
        }
    }
}

fn plan_all(fake: &mut Fake) -> Result<Plan> {
    plan(fake, &Selection::default(), &mut |_| {})
}

fn plan_with(fake: &mut Fake, all: bool, exclude: &[&str]) -> Result<Plan> {
    let exclude: Vec<String> = exclude.iter().map(ToString::to_string).collect();
    plan(fake, &Selection::new(all, &exclude)?, &mut |_| {})
}

fn paths(plan: &Plan) -> Vec<&str> {
    plan.files.iter().map(|f| f.path.as_str()).collect()
}

fn back_up(fake: &mut Fake, target: &Path) -> Result<Created> {
    let plan = plan_all(fake)?;
    let about = About {
        created: Local::now(),
        serial: Some("504F94AABBCC".into()),
        firmware: Some("17.3.12.11".into()),
    };
    create(fake, plan, &about, target, &mut |_| {})
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// `source` with the manifest changed by `edit`, and more files.
fn rewrite(source: &Path, edit: impl FnOnce(&mut Manifest), add: &[(&str, &[u8])]) -> PathBuf {
    let mut zip = zip::ZipArchive::new(File::open(source).unwrap()).unwrap();
    let target = source.with_file_name("tampered.zip");
    let mut writer = zip::ZipWriter::new(File::create(&target).unwrap());
    let options = SimpleFileOptions::default();
    let mut manifest = None;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if name == MANIFEST {
            manifest = Some(serde_json::from_slice(&data).unwrap());
        } else if add.iter().all(|(added, _)| *added != name) {
            writer.start_file(name, options).unwrap();
            writer.write_all(&data).unwrap();
        }
    }
    for (name, data) in add {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    let mut manifest = manifest.unwrap();
    edit(&mut manifest);
    writer.start_file(MANIFEST, options).unwrap();
    writer
        .write_all(&serde_json::to_vec(&manifest).unwrap())
        .unwrap();
    writer.finish().unwrap();
    target
}

fn record(path: &str, data: &[u8]) -> FileRecord {
    FileRecord {
        path: path.into(),
        size: data.len() as u64,
        sha256: sha256(data),
        changed: false,
    }
}

// ── What is read ──────────────────────────────────────────────────────────

#[test]
fn the_firmware_and_temporary_files_stay_out_unless_asked_for() {
    let mut fake = Fake::miniserver().with("/web-custom/a", b"a");
    let plan = plan_all(&mut fake).unwrap();
    assert_eq!(
        paths(&plan),
        [
            "/log/def.log",
            OLD,
            NEW,
            "/sys/config.xml",
            "/sys/custom/K\u{fc}che S\u{fc}d.LoxCC",
            "/web-custom/a",
        ]
    );
    let left_out: Vec<_> = plan
        .left_out
        .iter()
        .map(|l| (l.path.as_str(), l.reason))
        .collect();
    assert_eq!(
        left_out,
        [
            ("/temp", Reason::Temporary),
            ("/update", Reason::Firmware),
            ("/web", Reason::Firmware)
        ]
    );
    assert!(!fake.listed.contains(&"/web".to_string()));
    assert!(fake.read.is_empty(), "a plan reads no file");

    let all = plan_with(&mut fake, true, &[]).unwrap();
    assert_eq!(all.files.len(), 9);
    assert!(all.left_out.is_empty());
}

/// The names a Gen 2 with firmware 17.3.12.11 has.
#[test]
fn large_parts_of_the_firmware_in_sys_stay_out_and_the_rest_is_kept() {
    let mut fake = Fake::miniserver()
        .with("/updateweb/commonv2.agz", b"web bundle")
        .with("/sys/sys_DEU.zip", b"language")
        .with("/sys/sys_ENG.zip", b"language")
        .with("/sys/IconLibrary.zip", b"icons")
        .with("/sys/licenses.txt", b"licences")
        .with("/sys/licenses-mscompact.txt", b"licences")
        .with("/sys/remoteconnect/sshconnectkeyRc", b"never sent")
        .with("/sys/sys_backup.zip", b"no language")
        .with("/sys/tokens.xml", b"tokens")
        .with("/sys/addons.json", b"small, may be replaceable")
        .with("/backup/sps_new.zip", b"unknown");
    let plan = plan_all(&mut fake).unwrap();
    let kept: Vec<_> = paths(&plan)
        .into_iter()
        .filter(|p| p.starts_with("/sys/") || p.starts_with("/backup/"))
        .collect();
    assert_eq!(
        kept,
        [
            "/backup/sps_new.zip",
            "/sys/addons.json",
            "/sys/config.xml",
            "/sys/custom/K\u{fc}che S\u{fc}d.LoxCC",
            "/sys/sys_backup.zip",
            "/sys/tokens.xml",
        ]
    );
    assert_eq!(plan.left_out.len(), 10);
    assert_eq!(plan_with(&mut fake, true, &[]).unwrap().left_out, []);
}

#[test]
fn empty_directories_and_files_are_normal() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ms.zip");
    let mut fake = Fake::miniserver().with("/backup/weatheru.bin", b"");
    fake.files
        .retain(|path, _| !path.starts_with("/sys/custom/"));
    fake.empty_dirs = vec!["/sys/custom", "/docs"];
    let created = back_up(&mut fake, &target).unwrap();
    assert!(created.verification.ok());
    assert!(created.verification.notes.is_empty());
    assert_eq!(created.manifest.empty_directories, ["/docs", "/sys/custom"]);
    let empty = record("/backup/weatheru.bin", b"");
    assert!(created.manifest.files.contains(&empty));
    let err = Archive::open(&target)
        .unwrap()
        .select(Some("/sys/custom"))
        .unwrap_err();
    assert!(err.to_string().contains("it was empty"), "{err}");
}

#[test]
fn all_takes_a_second_copy_of_the_statistics_once() {
    let mut fake = Fake::miniserver()
        .with("/stats/a.xml", b"aa")
        .with("/stats/b/c.xml", b"c")
        .with("/web/stats/a.xml", b"aa")
        .with("/web/stats/b/c.xml", b"c")
        .with("/web/data/x", b"only here");
    let plan = plan_with(&mut fake, true, &[]).unwrap();
    assert_eq!(
        plan.left_out,
        [LeftOut {
            path: "/web/stats".into(),
            reason: Reason::Duplicate
        }]
    );
    assert!(paths(&plan).contains(&"/stats/b/c.xml"));
    assert!(paths(&plan).contains(&"/web/data/x"));

    // Another size: it may be another file, so both are read.
    let mut fake = fake.with("/web/stats/a.xml", b"aaa");
    let plan = plan_with(&mut fake, true, &[]).unwrap();
    assert!(plan.left_out.is_empty());
    assert!(paths(&plan).contains(&"/web/stats/a.xml"));
}

#[test]
fn exclude_takes_files_and_directories_and_reports_a_typo() {
    let mut fake = Fake::miniserver().with("/logbook", b"no log");
    let plan = plan_with(&mut fake, false, &["log/", OLD, "/lgo", "/web/index.html"]).unwrap();
    assert!(!paths(&plan).contains(&"/log/def.log"));
    assert!(!paths(&plan).contains(&OLD));
    assert!(paths(&plan).contains(&"/logbook"));
    // /web is left out anyway, so its file is no typo
    assert_eq!(plan.unused_exclude, ["/lgo"]);
}

#[test]
fn a_backup_cannot_go_without_the_program_and_the_settings() {
    for exclude in ["/prog", "/sys", "/sys/config.xml"] {
        let err = plan_with(&mut Fake::miniserver(), false, &[exclude]).unwrap_err();
        assert!(err.to_string().starts_with("A backup needs /"), "{err}");
    }
    for exclude in ["/", "", "/log/../prog"] {
        assert!(plan_with(&mut Fake::miniserver(), false, &[exclude]).is_err());
    }
    let mut fake = Fake::default().with("/sys/config.xml", b"<config/>");
    let err = plan_all(&mut fake).unwrap_err().to_string();
    assert!(err.contains("no program file in /prog"), "{err}");
}

#[test]
fn a_directory_that_is_not_listed_ends_the_backup() {
    let mut fake = Fake::miniserver();
    fake.unlistable = Some("/sys/custom");
    let err = plan_all(&mut fake).unwrap_err().to_string();
    assert!(
        err.contains("does not list /sys/custom: 451 read error"),
        "{err}"
    );
    assert!(err.contains("`--exclude /sys/custom`"), "{err}");
    assert!(plan_with(&mut fake, false, &["/sys/custom"]).is_ok());

    // No advice to leave out what a backup needs.
    for dir in ["/", "/prog", "/sys"] {
        fake.unlistable = Some(dir);
        let err = plan_all(&mut fake).unwrap_err().to_string();
        assert!(err.contains(&format!("does not list {dir}: 451")), "{err}");
        assert!(!err.contains("--exclude"), "{err}");
    }
}

#[test]
fn directories_without_end_are_an_error() {
    struct Endless;
    impl Source for Endless {
        fn list(&mut self, _: &str) -> Result<DirRead> {
            Ok(DirRead::Entries(vec![RemoteEntry {
                name: "a".into(),
                kind: EntryKind::Directory,
                size: 0,
            }]))
        }
        fn read(&mut self, _: &str, _: &mut dyn FnMut(usize)) -> Result<FileRead> {
            unreachable!()
        }
    }
    let err = plan(&mut Endless, &Selection::default(), &mut |_| {}).unwrap_err();
    assert!(err.to_string().contains("do not end"), "{err}");
}

#[test]
fn links_are_named_and_not_followed() {
    let mut fake = Fake::miniserver().with("/link-to-prog", b"");
    let plan = plan_all(&mut fake).unwrap();
    assert!(plan.left_out.contains(&LeftOut {
        path: "/link-to-prog".into(),
        reason: Reason::Special
    }));
}

// ── Creating ──────────────────────────────────────────────────────────────

#[test]
fn a_backup_verifies_and_gives_back_every_byte() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ms.zip");
    let mut fake = Fake::miniserver();
    let created = back_up(&mut fake, &target).unwrap();
    assert!(created.verification.ok());
    assert!(created.verification.notes.is_empty());
    assert_eq!(created.bytes, fs::metadata(&target).unwrap().len());
    assert_eq!(names_in(dir.path()), ["ms.zip"], "no temporary file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let mut archive = Archive::open(&target).unwrap();
    assert_eq!(archive.manifest, created.manifest);
    assert_eq!(archive.manifest.serial.as_deref(), Some("504F94AABBCC"));
    let v = archive.verify();
    assert!(v.ok(), "{:?}", v.damaged);
    assert_eq!(v.files, 5);
    assert_eq!(v.program.as_deref(), Some(NEW), "the newest one");

    let to = dir.path().join("out");
    let targets = archive.targets(None, &to).unwrap();
    let done = archive.extract(&targets).unwrap();
    assert_eq!((done.files, done.damaged.len()), (5, 0));
    for file in &archive.manifest.files {
        let (_, answers) = &fake.files[&file.path];
        let Sends(content) = &answers[0] else {
            unreachable!()
        };
        assert_eq!(&fs::read(to.join(&file.path[1..])).unwrap(), content);
    }
}

#[test]
fn a_file_that_changed_since_the_listing_is_read_once_more() {
    // (listed size, answers, content in the backup, whether it is marked)
    let cases = [
        // grew before it was read
        (
            3,
            [Sends(b"abcd".into()), Sends(b"abcd".into())],
            "abcd",
            false,
        ),
        // cut short the first time
        (3, [Sends(b"a".into()), Sends(b"abc".into())], "abc", false),
        (3, [Refuses, Sends(b"abc".into())], "abc", false),
        // still growing
        (
            3,
            [Sends(b"abcd".into()), Sends(b"abcde".into())],
            "abcde",
            true,
        ),
        // shorter than listed, twice
        (3, [Sends(b"a".into()), Sends(b"a".into())], "a", true),
        // gone after the first read
        (3, [Sends(b"abcd".into()), Refuses], "abcd", true),
    ];
    for (size, answers, content, changed) in cases {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("ms.zip");
        let mut fake = Fake::miniserver().answering("/log/def.log", size, answers);
        let created = back_up(&mut fake, &target).unwrap();
        let reads = fake.read.iter().filter(|p| *p == "/log/def.log").count();
        assert_eq!(reads, 2, "{content}");
        let log = &created.manifest.files[0];
        assert_eq!(log.sha256, sha256(content.as_bytes()), "{content}");
        assert_eq!(log.changed, changed, "{content}");
        assert!(created.verification.ok());
        assert_eq!(created.verification.notes.len(), usize::from(changed));
    }
}

#[test]
fn a_backup_without_a_file_that_is_still_there_is_incomplete() {
    let (_dir, target) = backup();
    let without = |answer: &str| {
        let tampered = rewrite(
            &target,
            |m| {
                m.unreadable.push(Unreadable {
                    path: "/log/other.log".into(),
                    size: 11,
                    answer: answer.into(),
                })
            },
            &[],
        );
        Archive::open(&tampered).unwrap().verify()
    };
    assert!(without("550 No such file").ok());
    let v = without("425 Can't open data connection");
    assert_eq!(
        v.incomplete,
        ["/log/other.log could not be read from the Miniserver \
             (425 Can't open data connection)"]
    );
}

#[test]
fn settings_that_are_shorter_than_listed_are_incomplete() {
    let dir = tempfile::tempdir().unwrap();
    let mut fake = Fake::miniserver().answering(
        SETTINGS,
        517,
        [Sends(b"<cut".into()), Sends(b"<cut".into())],
    );
    let created = back_up(&mut fake, &dir.path().join("ms.zip")).unwrap();
    assert_eq!(
        created.verification.incomplete,
        [format!("{SETTINGS} changed while it was read")]
    );
}

#[test]
fn a_file_that_vanished_is_recorded_and_the_backup_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ms.zip");
    let mut fake = Fake::miniserver().answering("/log/def.log", 11, [Refuses]);
    let created = back_up(&mut fake, &target).unwrap();
    assert_eq!(
        created.manifest.unreadable,
        [Unreadable {
            path: "/log/def.log".into(),
            size: 11,
            answer: "550 No such file".into()
        }]
    );
    let mut archive = Archive::open(&target).unwrap();
    let v = archive.verify();
    assert!(v.ok());
    assert_eq!(v.files, 4);
    assert_eq!(
        v.notes,
        ["/log/def.log could not be read from the Miniserver (550 No such file)"]
    );
    let err = archive.select(Some("/log/def.log")).unwrap_err();
    assert!(err.to_string().contains("answered 550"), "{err}");
}

#[test]
fn a_backup_without_the_newest_program_or_the_settings_is_not_complete() {
    let broken = b"\xee\xcc\xbb\xaa and nothing that unpacks";
    let cases = [
        (NEW, Refuses, "could not be read"),
        (SETTINGS, Refuses, "could not be read"),
        (NEW, Sends(broken.to_vec()), "does not open"),
    ];
    for (path, answer, problem) in cases {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("ms.zip");
        let mut fake = Fake::miniserver().answering(path, broken.len(), [answer]);
        let created = back_up(&mut fake, &target).unwrap();
        // What could be read may be all there is, so the archive stays.
        let v = Archive::open(&target).unwrap().verify();
        for v in [v, created.verification] {
            assert!(!v.ok());
            assert!(v.damaged.is_empty());
            assert_eq!(v.incomplete.len(), 1, "{:?}", v.incomplete);
            assert!(v.incomplete[0].starts_with(path), "{:?}", v.incomplete);
            assert!(v.incomplete[0].contains(problem), "{:?}", v.incomplete);
        }
    }
    // An older program file that does not open is only a note.
    let dir = tempfile::tempdir().unwrap();
    let mut fake = Fake::miniserver().with(OLD, broken);
    let created = back_up(&mut fake, &dir.path().join("ms.zip")).unwrap();
    assert!(created.verification.ok());
    assert!(created.verification.notes[0].contains("older program file"));
}

#[test]
fn a_dropped_connection_leaves_no_archive() {
    let dir = tempfile::tempdir().unwrap();
    let mut fake = Fake::miniserver().answering("/sys/config.xml", 9, [Breaks]);
    let err = back_up(&mut fake, &dir.path().join("ms.zip"))
        .err()
        .unwrap();
    assert!(err.to_string().contains("connection closed"), "{err}");
    assert!(fake.read.len() > 1, "some files were read before");
    assert!(
        names_in(dir.path()).is_empty(),
        "{:?}",
        names_in(dir.path())
    );
}

#[test]
fn an_existing_file_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ms.zip");
    fs::write(&target, "last week's backup").unwrap();
    let mut fake = Fake::miniserver();
    let err = back_up(&mut fake, &target).err().unwrap();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert!(fake.read.is_empty(), "nothing is downloaded for nothing");

    // The file appeared while the backup was running.
    let partial = Partial::next_to(&target).unwrap();
    fs::write(&partial.path, "new").unwrap();
    assert!(partial.keep_as(&target).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"last week's backup");
    assert_eq!(names_in(dir.path()), ["ms.zip"]);
}

// ── Reading a backup back ─────────────────────────────────────────────────

/// A backup in a new directory.
fn backup() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ms.zip");
    back_up(&mut Fake::miniserver(), &target).unwrap();
    (dir, target)
}

#[test]
fn verify_finds_every_kind_of_tampering() {
    let (_dir, target) = backup();
    let log = "files/log/def.log";
    let damage = |edit: fn(&mut Manifest), add: &[(&str, &[u8])]| {
        let tampered = rewrite(&target, edit, add);
        let v = Archive::open(&tampered).unwrap().verify();
        assert!(!v.ok());
        v.damaged
    };
    assert_eq!(
        damage(|_| {}, &[(log, b"log line 2\n")]),
        ["/log/def.log is not the file the manifest describes"]
    );
    assert_eq!(
        damage(|_| {}, &[(log, b"log line 1\nand more")]),
        ["/log/def.log is not the file the manifest describes"]
    );
    assert_eq!(
        damage(|_| {}, &[("files/sys/extra", b"x")]),
        ["files/sys/extra is not in the manifest"]
    );
    assert_eq!(
        damage(|m| m.files.push(record("/stats/a.xml", b"a")), &[]),
        ["/stats/a.xml is missing"]
    );
    assert_eq!(
        damage(|m| m.files.push(m.files[0].clone()), &[]),
        ["/log/def.log is in the manifest twice"]
    );
    assert_eq!(
        damage(
            |m| m.files.push(record("/../x", b"x")),
            &[("files/../x", b"x")]
        ),
        ["'/../x' is not a path on a Miniserver"]
    );
}

#[test]
fn verify_wants_the_program_and_the_settings() {
    let (_dir, target) = backup();
    let tampered = rewrite(
        &target,
        |m| {
            m.files.retain(|f| f.path != NEW);
            m.left_out.push(LeftOut {
                path: NEW.into(),
                reason: Reason::Excluded,
            });
        },
        &[],
    );
    let v = Archive::open(&tampered).unwrap().verify();
    assert_eq!(v.incomplete, [format!("{NEW} was left out")]);

    // A Miniserver without the settings file is no fault of the backup.
    let dir = tempfile::tempdir().unwrap();
    let mut fake = Fake::miniserver();
    fake.files.remove(SETTINGS);
    let created = back_up(&mut fake, &dir.path().join("ms.zip")).unwrap();
    assert!(created.verification.ok());
    assert!(created.verification.notes[0].contains("had no /sys/config.xml"));
}

#[test]
fn a_cut_off_or_foreign_file_does_not_open() {
    let (dir, target) = backup();
    let whole = fs::read(&target).unwrap();
    let cut = dir.path().join("cut.zip");
    for len in [0, 100, whole.len() / 2, whole.len() - 1] {
        fs::write(&cut, &whole[..len]).unwrap();
        assert!(Archive::open(&cut).is_err(), "{len} bytes");
    }
    fs::write(&cut, program_zip()).unwrap();
    let err = Archive::open(&cut).err().unwrap();
    assert!(err.to_string().contains("is not a backup"), "{err}");
    let newer = rewrite(&target, |m| m.format_version = 2, &[]);
    let err = Archive::open(&newer).err().unwrap();
    assert!(err.to_string().contains("newer loxli"), "{err}");
}

#[test]
fn extract_never_leaves_its_directory() {
    let (dir, target) = backup();
    for path in [
        "/../evil",
        "/log/../../evil",
        "../evil",
        "/log//evil",
        "/./evil",
        "/..\\evil",
        "/evil\0",
        "/log/\u{1b}[2Jevil",
        "/log/\u{9b}2Jevil",
        "/log/evil\n",
        "evil",
    ] {
        let name = entry_name(path);
        let tampered = rewrite(
            &target,
            |m| m.files.push(record(path, b"evil")),
            &[(name.as_str(), b"evil")],
        );
        let archive = Archive::open(&tampered).unwrap();
        let err = archive
            .targets(None, &dir.path().join("out"))
            .err()
            .unwrap_or_else(|| panic!("{path:?} was accepted"));
        assert!(err.to_string().contains("Nothing was extracted"), "{err}");
    }
    assert_eq!(names_in(dir.path()), ["ms.zip", "tampered.zip"]);
}

#[test]
fn extract_takes_a_file_or_directory_and_replaces_nothing() {
    let (dir, target) = backup();
    let mut archive = Archive::open(&target).unwrap();
    let to = dir.path().join("out");
    for (path, files) in [
        ("sys/", 2),
        (NEW, 1),
        ("/sys/custom/K\u{fc}che S\u{fc}d.LoxCC", 1),
    ] {
        assert_eq!(archive.targets(Some(path), &to).unwrap().len(), files);
    }
    let err = archive.targets(Some("/lo"), &to).err().unwrap();
    assert!(err.to_string().contains("does not have /lo."), "{err}");
    let err = archive.targets(Some("/web/index.html"), &to).err().unwrap();
    assert!(err.to_string().contains("/web was left out"), "{err}");

    fs::create_dir_all(to.join("log")).unwrap();
    fs::write(to.join("log/def.log"), "mine").unwrap();
    let err = archive.targets(None, &to).err().unwrap();
    assert!(err.to_string().contains("already exists"), "{err}");
    let targets = archive.targets(Some("/sys"), &to).unwrap();
    archive.extract(&targets).unwrap();
    assert_eq!(fs::read(to.join("log/def.log")).unwrap(), b"mine");
    assert_eq!(fs::read(to.join("sys/config.xml")).unwrap(), b"<config/>");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &str| fs::metadata(to.join(p)).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode("sys/config.xml"), mode("sys")), (0o600, 0o700));
    }
}

#[test]
fn a_damaged_file_is_not_extracted_and_the_others_are() {
    let (dir, target) = backup();
    let tampered = rewrite(&target, |_| {}, &[("files/log/def.log", b"log line 2\n")]);
    let mut archive = Archive::open(&tampered).unwrap();
    let to = dir.path().join("out");
    let targets = archive.targets(None, &to).unwrap();
    let done = archive.extract(&targets).unwrap();
    assert_eq!(done.files, 4);
    assert_eq!(done.damaged.len(), 1);
    assert!(!to.join("log/def.log").exists());
    assert!(to.join("sys/config.xml").exists());
}

/// A LoxCC file of 300 KB that unpacks to more than 64 MB: one byte, repeated.
fn program_bomb() -> Vec<u8> {
    let mut data = loxcc("")[..16].to_vec();
    data.extend([0x1f, b'a', 1, 0]);
    data.extend(vec![255; 300_000]);
    data.extend([0, 0]);
    data
}

#[test]
fn a_size_in_the_manifest_is_not_trusted() {
    let (dir, target) = backup();
    // More than an SD card, by one file or by the sum of all.
    for sizes in [
        vec![u64::MAX],
        vec![u64::MAX, u64::MAX],
        vec![archive::MAX_FILE + 1],
        vec![archive::MAX_FILE; 9],
    ] {
        let claim = |m: &mut Manifest| {
            for (n, size) in sizes.iter().enumerate() {
                let mut file = record(&format!("/stats/{n}"), b"small");
                file.size = *size;
                m.files.push(file);
            }
        };
        let tampered = rewrite(&target, claim, &[("files/stats/0", b"small")]);
        let err = Archive::open(&tampered).err().unwrap().to_string();
        assert!(err.contains("more than fits"), "{sizes:?}: {err}");
    }

    // A size that a file can have, over an entry that is small.
    let claim = |m: &mut Manifest| m.files[0].size = archive::MAX_FILE;
    let mut archive = Archive::open(&rewrite(&target, claim, &[])).unwrap();
    let wrong = ["/log/def.log is not the file the manifest describes"];
    assert_eq!(archive.verify().damaged, wrong);
    let to = dir.path().join("out");
    let targets = archive.targets(Some("/log"), &to).unwrap();
    assert_eq!(archive.extract(&targets).unwrap().damaged, wrong);
    assert!(names_in(&to.join("log")).is_empty());
}

#[test]
fn an_entry_longer_than_its_record_is_cut_off_and_not_kept() {
    let (dir, target) = backup();
    // The recorded content, and then 3 MB more.
    let mut long = b"log line 1\n".to_vec();
    long.resize(3 << 20, b'x');
    let tampered = rewrite(&target, |_| {}, &[("files/log/def.log", &long)]);
    let mut archive = Archive::open(&tampered).unwrap();
    let wrong = "/log/def.log is not the file the manifest describes";
    assert_eq!(archive.verify().damaged, [wrong]);

    let mut log = archive.manifest.files[0].clone();
    let mut out = Vec::new();
    assert_eq!(archive.copy(&log, &mut out).unwrap(), Err(wrong.into()));
    assert!(out.len() as u64 <= log.size);
    // Also when the first pieces fit.
    log.size = 200_000;
    assert!(archive.copy(&log, &mut out).unwrap().is_err());
    assert!((100_000..=200_000).contains(&out.len()), "{}", out.len());

    let to = dir.path().join("out");
    let targets = archive.targets(Some("/log"), &to).unwrap();
    let done = archive.extract(&targets).unwrap();
    assert_eq!((done.files, done.damaged), (0, vec![wrong.to_string()]));
    assert!(names_in(&to.join("log")).is_empty(), "nothing is left");
}

#[test]
fn a_program_that_unpacks_without_end_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut fake = Fake::miniserver().with(NEW, &program_bomb());
    let created = back_up(&mut fake, &dir.path().join("ms.zip")).unwrap();
    let incomplete = created.verification.incomplete;
    assert_eq!(incomplete.len(), 1);
    assert!(
        incomplete[0].contains("unpacks to more than"),
        "{incomplete:?}"
    );
}

#[test]
fn texts_of_the_manifest_cannot_control_the_terminal() {
    const ESC: &str = "550 \u{1b}[2J\u{1b}]0;title\u{7}\u{9b}31mno\r\n";
    let (_dir, target) = backup();
    let tampered = rewrite(
        &target,
        |m| {
            m.firmware = Some(ESC.into());
            m.unreadable.push(Unreadable {
                path: "/log/a".into(),
                size: 1,
                answer: ESC.into(),
            });
            m.unreadable.push(Unreadable {
                path: format!("/log/{ESC}"),
                size: 1,
                answer: ESC.into(),
            });
            m.left_out.push(LeftOut {
                path: format!("/stats/{ESC}"),
                reason: Reason::Excluded,
            });
            m.empty_directories.push(format!("/docs/{ESC}"));
            m.files.push(record(&format!("/x/{ESC}"), b"x"));
        },
        &[(&format!("files/y/{ESC}"), b"y")],
    );
    let mut archive = Archive::open(&tampered).unwrap();
    let v = archive.verify();
    // Four paths that are none, one file that is missing, one too many.
    assert_eq!(v.damaged.len(), 6, "{:?}", v.damaged);
    let mut texts: Vec<String> = v.problems().chain(&v.notes).cloned().collect();
    texts.extend(archive.manifest.firmware.clone());
    for path in ["/log/a", &format!("/stats/{ESC}")] {
        texts.push(format!("{:#}", archive.select(Some(path)).unwrap_err()));
    }
    texts.push(format!(
        "{:#}",
        archive.targets(None, Path::new("out")).err().unwrap()
    ));
    assert!(texts.iter().any(|t| t.contains("answered 550 ")));
    for text in &texts {
        assert!(!text.contains(char::is_control), "{text:?}");
    }
}

#[test]
fn a_name_with_a_byte_that_would_be_a_control_character_is_kept() {
    // A dash in Windows-1252, as `FileSession` hands it on.
    let mut fake = Fake::miniserver().with("/user/a\u{f796}b.txt", b"dash");
    let dir = tempfile::tempdir().unwrap();
    let created = back_up(&mut fake, &dir.path().join("ms.zip")).unwrap();
    assert!(created.verification.ok());
    let last = created.manifest.files.last().unwrap();
    assert_eq!(last.path, "/user/a%96b.txt");
}

#[test]
fn the_default_directory_is_the_name_of_the_archive() {
    let named = |p: &str| default_directory(Path::new(p));
    assert_eq!(named("/backups/ms-1.zip"), Path::new("ms-1"));
    assert_eq!(named("ms-1"), Path::new("files"), "not the archive itself");
}
