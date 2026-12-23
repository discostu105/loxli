//! `loxli send`: an answer that is not quite JSON.

use std::process::Output;

use assert_cmd::Command;
use httpmock::prelude::*;
use serde_json::Value;

const BLOCK: &str = "1f000000-0000-0000-ffff000000000000";

/// `loxli <args>` against a Miniserver that answers `body` to
/// `/jdev/sps/io/<BLOCK>/<command>`.
fn loxli(body: &str, command: &str, args: &[&str]) -> Output {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET)
            .path(format!("/jdev/sps/io/{BLOCK}/{command}"));
        then.status(200).body(body);
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("config.yaml"),
        format!("host: {}\nuser: test\npass: test\n", server.base_url()),
    )
    .unwrap();
    Command::cargo_bin("loxli")
        .unwrap()
        .env("LOX_CONFIG", dir.path().join("config.yaml"))
        .env("HOME", dir.path())
        .current_dir(dir.path())
        .args(args)
        .output()
        .unwrap()
}

/// A program block that stopped: the Miniserver writes the compiler's text
/// into the answer with raw line breaks.
const STOPPED: &str = r#"{"LL": { "control": "dev/sps/io/x/all", "value": "0", "Code": "200",
 "output10": {"name": "AQ10", "nr": 10, "value": 21.5},
 "output2": {"name": "AQ2", "nr": 2, "value": 0},
 "output16": {"name": "Etxt", "nr": 16, "value": "  n = 1;
      ^
Main:56:43 invalid operation
"},
 "output17": {"name": "TQ1", "nr": 17, "value": ""}}}"#;

#[test]
fn the_error_text_of_a_stopped_program_is_readable() {
    let out = loxli(STOPPED, "all", &["-o", "json", "send", BLOCK, "all"]);
    assert!(out.status.success(), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["LL"]["output16"]["value"],
        "  n = 1;\n      ^\nMain:56:43 invalid operation\n"
    );
}

#[test]
fn the_table_output_lists_every_output_of_all() {
    let out = loxli(STOPPED, "all", &["send", BLOCK, "all"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!(
            "✓  {BLOCK} → all = 0\n   \
             AQ2 = 0\n   \
             AQ10 = 21.5\n   \
             Etxt =\n      \x20 n = 1;\n      \x20     ^\n      Main:56:43 invalid operation\n   \
             TQ1 =\n"
        )
    );
}

/// The text is the Miniserver's: no escape sequence of it reaches the
/// terminal.
#[test]
fn an_escape_sequence_in_an_output_is_not_printed() {
    let body = "{\"LL\": {\"value\": \"0\", \"Code\": \"200\", \
                \"output1\": {\"name\": \"Etxt\", \"value\": \"a\u{1b}[2Jb\nc\"}}}";
    let out = loxli(body, "all", &["send", BLOCK, "all"]);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.ends_with("   Etxt =\n      ab\n      c\n"), "{text:?}");
}

#[test]
fn a_command_without_outputs_prints_one_line() {
    let body = r#"{"LL": {"control": "x", "value": "1", "Code": "200"}}"#;
    let out = loxli(body, "on", &["send", BLOCK, "on"]);
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("✓  {BLOCK} → on = 1\n")
    );
}
