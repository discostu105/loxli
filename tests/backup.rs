//! `loxli backup verify`, `ls` and `extract` on an archive written here, and
//! what `create` refuses before it opens an FTP connection. Reading a
//! Miniserver is tested in `src/backup/tests.rs` and in loxone-client.

use assert_cmd::Command;
use httpmock::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::process::Output;

const PROGRAM: &str = "/prog/sps_0101_20260201120000.LoxCC";
const CUSTOM: &str = "/sys/custom/K\u{fc}che S\u{fc}d.LoxCC";

fn loxli(dir: &tempfile::TempDir, args: &[&str]) -> Output {
    Command::cargo_bin("loxli")
        .unwrap()
        .env("LOX_CONFIG", dir.path().join("config.yaml"))
        .env("HOME", dir.path())
        .current_dir(dir.path())
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn json_of(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"))
}

/// Write `ms.zip`. `damaged` gets other bytes than the manifest says.
fn backup(damaged: Option<&str>) -> tempfile::TempDir {
    backup_with(damaged, |_| {})
}

/// Like [`backup`], with the manifest changed by `edit`.
fn backup_with(damaged: Option<&str>, edit: impl FnOnce(&mut Value)) -> tempfile::TempDir {
    let program = loxone_config::archive::compress_loxcc(b"<ControlList Version=\"2\"/>").unwrap();
    let files: [(&str, &[u8]); 4] = [
        ("/log/def.log", b"log line 1\n"),
        (PROGRAM, &program),
        ("/sys/config.xml", b"<config/>"),
        (CUSTOM, b"custom"),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(dir.path().join("ms.zip")).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let mut records = Vec::new();
    for (path, data) in files {
        zip.start_file(format!("files{path}"), options).unwrap();
        let written = if damaged == Some(path) {
            b"other"
        } else {
            data
        };
        zip.write_all(written).unwrap();
        let sha256 = hex::encode(Sha256::digest(data));
        records.push(json!({ "path": path, "size": data.len(), "sha256": sha256 }));
    }
    let mut manifest = json!({
        "format": "loxli-miniserver-backup",
        "format_version": 1,
        "created": "2026-12-01T02:03:04+01:00",
        "loxli": "0.1.0",
        "serial": "504F94AABBCC",
        "firmware": "17.3.12.11",
        "files": records,
        "unreadable": [],
        "left_out": [{ "path": "/web", "reason": "firmware" }],
        "empty_directories": ["/docs"],
    });
    edit(&mut manifest);
    zip.start_file("manifest.json", options).unwrap();
    zip.write_all(manifest.to_string().as_bytes()).unwrap();
    zip.finish().unwrap();
    dir
}

#[test]
fn verify_reports_a_good_backup() {
    let dir = backup(None);
    let out = loxli(&dir, &["backup", "verify", "ms.zip"]);
    assert!(out.status.success(), "{out:?}");
    let text = stdout(&out);
    assert!(text.starts_with("✓  4 files"), "{text}");
    assert!(text.contains(PROGRAM), "{text}");
    assert!(
        text.ends_with("Miniserver 504F94AABBCC, firmware 17.3.12.11, 2026-12-01 02:03\n"),
        "{text}"
    );

    let out = loxli(&dir, &["-o", "json", "backup", "verify", "ms.zip"]);
    let report = json_of(&out);
    assert_eq!(report["ok"], true);
    assert_eq!(report["files"], 4);
    assert_eq!(report["program"], PROGRAM);
    assert_eq!(report["problems"], json!([]));
}

#[test]
fn verify_fails_on_a_damaged_backup() {
    let dir = backup(Some("/log/def.log"));
    // With --quiet too, as in a cron job.
    let out = loxli(&dir, &["-q", "backup", "verify", "ms.zip"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "");
    assert_eq!(
        stderr(&out),
        "✗  /log/def.log is not the file the manifest describes\nms.zip is not a complete backup.\n"
    );
    let out = loxli(&dir, &["-o", "json", "backup", "verify", "ms.zip"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json_of(&out)["ok"], false);
}

#[test]
fn ls_shows_directories_and_then_files() {
    let dir = backup(None);
    let text = stdout(&loxli(&dir, &["backup", "ls", "ms.zip", "--no-header"]));
    assert!(text.contains("      1       11 B  /log\n"), "{text}");
    assert!(text.contains("  /sys/custom\n"), "{text}");
    assert!(text.contains("4 files, "), "{text}");
    assert!(
        text.contains("Left out (part of the firmware): /web\n"),
        "{text}"
    );

    let out = loxli(&dir, &["-o", "csv", "backup", "ls", "ms.zip", "/sys"]);
    let rows: Vec<String> = stdout(&out).lines().map(String::from).collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], "path,size,sha256");
    assert!(rows[2].starts_with(&format!("\"{CUSTOM}\",6,")), "{rows:?}");

    let listing = json_of(&loxli(&dir, &["-o", "json", "backup", "ls", "ms.zip"]));
    assert_eq!(listing["files"][3]["path"], CUSTOM);
    assert_eq!(listing["left_out"][0]["path"], "/web");

    let out = loxli(&dir, &["backup", "ls", "ms.zip", "/docs"]);
    assert!(
        stderr(&out).contains("was empty on the Miniserver"),
        "{out:?}"
    );
}

#[test]
fn extract_writes_next_to_the_archive_by_default() {
    let dir = backup(None);
    let out = loxli(&dir, &["--dry-run", "backup", "extract", "ms.zip"]);
    assert!(stdout(&out).starts_with("Would extract 4 files"), "{out:?}");
    assert!(!dir.path().join("ms").exists());

    let out = loxli(&dir, &["backup", "extract", "ms.zip"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read(dir.path().join("ms").join(&CUSTOM[1..])).unwrap(),
        b"custom"
    );
    let out = loxli(&dir, &["backup", "extract", "ms.zip"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("already exists"), "{out:?}");

    let args = ["backup", "extract", "ms.zip", "/prog", "--to", "p"];
    assert!(loxli(&dir, &args).status.success());
    assert!(dir.path().join("p").join(&PROGRAM[1..]).exists());
    assert!(!dir.path().join("p/sys").exists());
}

#[test]
fn extract_says_what_it_did_not_write() {
    let dir = backup(Some(CUSTOM));
    let out = loxli(&dir, &["-o", "json", "backup", "extract", "ms.zip"]);
    assert_eq!(out.status.code(), Some(1));
    let report = json_of(&out);
    assert_eq!(report["ok"], false);
    assert_eq!(report["files"], 3);
    assert_eq!(report["damaged"].as_array().unwrap().len(), 1);
    assert!(!dir.path().join("ms").join(&CUSTOM[1..]).exists());
}

#[test]
fn a_backup_of_someone_else_cannot_control_the_terminal() {
    const ESC: &str = "\u{1b}[2J\u{9b}31m";
    let controls = |out: &Output| {
        let text = stdout(out) + &stderr(out);
        text.contains(|c: char| c.is_control() && c != '\n')
    };
    let dir = backup_with(None, |m| {
        m["firmware"] = format!("17{ESC}").into();
        m["unreadable"] = json!([{ "path": "/log/a", "size": 1, "answer": format!("550{ESC}") }]);
        m["left_out"][0]["path"] = format!("/web{ESC}").into();
        m["files"][0]["path"] = format!("/log/{ESC}").into();
    });
    for args in [
        &["backup", "verify", "ms.zip"][..],
        &["backup", "ls", "ms.zip"],
        &["backup", "ls", "ms.zip", "/log"],
        &["backup", "ls", "ms.zip", "/log/a"],
        &["-o", "csv", "backup", "ls", "ms.zip"],
        &["backup", "extract", "ms.zip"],
    ] {
        let out = loxli(&dir, args);
        assert!(!controls(&out), "{args:?}: {out:?}");
    }
    assert!(!dir.path().join("ms").exists(), "nothing was extracted");

    // An unknown reason is quoted in the error.
    let dir = backup_with(None, |m| m["left_out"][0]["reason"] = ESC.into());
    let out = loxli(&dir, &["backup", "ls", "ms.zip"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("unknown variant"), "{out:?}");
    assert!(!controls(&out), "{out:?}");
}

/// Both are refused before anything is read over FTP.
#[test]
fn create_refuses_an_existing_file_and_a_backup_without_the_program() {
    let dir = backup(None);
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/jdev/cfg/version");
        then.status(200)
            .body(r#"{"LL":{"control":"dev/cfg/version","value":"17.3.12.11","Code":"200"}}"#);
    });
    let config = format!(
        "host: {}\nuser: test\npass: test\nserial: 504F94AABBCC\n",
        server.base_url()
    );
    fs::write(dir.path().join("config.yaml"), config).unwrap();

    let before = fs::read(dir.path().join("ms.zip")).unwrap();
    let out = loxli(&dir, &["backup", "create", "--save-as", "ms.zip"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("ms.zip already exists"), "{out:?}");
    assert_eq!(fs::read(dir.path().join("ms.zip")).unwrap(), before);

    let out = loxli(&dir, &["backup", "create", "--exclude", "/prog"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("A backup needs /prog"), "{out:?}");
}
