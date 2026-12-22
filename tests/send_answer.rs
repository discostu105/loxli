//! `loxli send`: an answer that is not quite JSON.

use assert_cmd::Command;
use httpmock::prelude::*;
use serde_json::Value;

const BLOCK: &str = "1f000000-0000-0000-ffff000000000000";

/// A program block that stopped: the Miniserver writes the compiler's text
/// into the answer with raw line breaks.
#[test]
fn the_error_text_of_a_stopped_program_is_readable() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path(format!("/jdev/sps/io/{BLOCK}/all"));
        then.status(200).body(
            r#"{"LL": { "control": "dev/sps/io/x/all", "value": "0", "Code": "200",
 "output1": {"name": "Etxt", "nr": 16, "value": "  n = 1;
      ^
Main:56:43 invalid operation
"}}}"#,
        );
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("config.yaml"),
        format!("host: {}\nuser: test\npass: test\n", server.base_url()),
    )
    .unwrap();
    let out = Command::cargo_bin("loxli")
        .unwrap()
        .env("LOX_CONFIG", dir.path().join("config.yaml"))
        .env("HOME", dir.path())
        .current_dir(dir.path())
        .args(["-o", "json", "send", BLOCK, "all"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["LL"]["output1"]["value"],
        "  n = 1;\n      ^\nMain:56:43 invalid operation\n"
    );
}
