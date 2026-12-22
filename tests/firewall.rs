//! `loxli firewall` against a mock Miniserver that keeps a firewall status:
//! a lifted block is gone in the next status.

use assert_cmd::Command;
use httpmock::prelude::*;
use httpmock::{HttpMockRequest, HttpMockResponse};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// Login blocked, on the LAN.
const LAN: &str = "ref:0:33333333333333333333333333333333";
/// Blocked, from outside.
const OUTSIDE: &str = "ref:0:44444444444444444444444444444444";

struct Miniserver {
    server: MockServer,
    dir: tempfile::TempDir,
    status: Arc<Mutex<Value>>,
    /// The part after `firewall/` of every command received.
    commands: Arc<Mutex<Vec<String>>>,
}

fn reply(body: String) -> HttpMockResponse {
    HttpMockResponse::builder().status(200).body(body).build()
}

impl Miniserver {
    /// `obeys`: whether a command changes the status.
    fn new(obeys: bool) -> Self {
        let server = MockServer::start();
        let status: Value = serde_json::from_str(include_str!(
            "../crates/loxone-client/tests/fixtures/firewallstatus.json"
        ))
        .unwrap();
        let status = Arc::new(Mutex::new(status));
        let commands: Arc<Mutex<Vec<String>>> = Arc::default();
        let read = status.clone();
        server.mock(|when, then| {
            when.method(GET).path("/jdev/sys/firewallstatus");
            then.respond_with(move |_: &HttpMockRequest| reply(read.lock().unwrap().to_string()));
        });
        let (changed, sent) = (status.clone(), commands.clone());
        server.mock(|when, then| {
            when.method(GET).path_includes("/jdev/sys/firewall/");
            then.respond_with(move |req: &HttpMockRequest| {
                let path = req.uri().path().to_string();
                let command = path.split("/firewall/").nth(1).unwrap().to_string();
                if obeys {
                    let mut s = changed.lock().unwrap();
                    if command == "endlockdown" {
                        s["lockdown"] = json!({ "active": false, "remaining": 0 });
                    }
                    for c in s["clients"].as_array_mut().unwrap() {
                        let own = format!("unblock/{}", c["ref"].as_str().unwrap());
                        if command == own || command == "unblock/all" {
                            c["measure"] = json!("allow");
                            c["blockRemaining"] = json!(0);
                            c["loginBlockRemaining"] = json!(0);
                        }
                    }
                }
                sent.lock().unwrap().push(command);
                reply(r#"{"LL":{"control":"x","value":"1","Code":"200"}}"#.into())
            });
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.yaml"),
            format!("host: {}\nuser: test\npass: test\n", server.base_url()),
        )
        .unwrap();
        Self {
            server,
            dir,
            status,
            commands,
        }
    }

    fn lox(&self, args: &[&str]) -> std::process::Output {
        Command::cargo_bin("loxli")
            .unwrap()
            .env("LOX_CONFIG", self.dir.path().join("config.yaml"))
            .env("HOME", self.dir.path())
            .current_dir(self.dir.path())
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.lox(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// stderr of a command that fails.
    fn fails(&self, args: &[&str]) -> String {
        let out = self.lox(args);
        assert!(!out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stderr).unwrap()
    }

    fn commands(&self) -> Vec<String> {
        self.commands.lock().unwrap().clone()
    }
}

#[test]
fn the_status_lists_restricted_clients_first() {
    let m = Miniserver::new(true);
    let text = m.ok(&["firewall"]);
    assert!(text.contains("Firewall: on"), "{text}");
    assert!(!text.contains("Lockdown"), "{text}");
    assert!(text.contains("4 clients, 2 restricted"), "{text}");
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}: {text}"));
    assert!(at("login blocked for 55 s") < at("192.0.2.35"), "{text}");
    assert!(at("blocked for 15 min") < at("192.0.2.35"), "{text}");

    let v: Value = serde_json::from_str(&m.ok(&["-o", "json", "firewall"])).unwrap();
    assert_eq!(v["mode"], "enforce");
    assert_eq!(v["channels"][1]["blocked"], 2);
    assert_eq!(v["clients"][3]["ref"], OUTSIDE);
    assert_eq!(v["clients"][3]["restricted"], true);
    assert_eq!(v["clients"][0]["restricted"], false);
    assert!(m.commands().is_empty());
}

#[test]
fn one_client_is_unblocked_by_address_or_ref() {
    let m = Miniserver::new(true);
    let text = m.ok(&["firewall", "unblock", "198.51.100.7", "--yes"]);
    assert!(text.contains("no longer blocked"), "{text}");
    m.ok(&["firewall", "unblock", LAN, "--yes"]);
    assert_eq!(
        m.commands(),
        [format!("unblock/{OUTSIDE}"), format!("unblock/{LAN}")]
    );
    assert!(m.ok(&["firewall"]).contains("0 restricted"));
}

#[test]
fn unblock_all_lifts_every_block() {
    let m = Miniserver::new(true);
    m.ok(&["firewall", "unblock", "--all", "--yes"]);
    assert_eq!(m.commands(), ["unblock/all"]);
    let text = m.ok(&["firewall", "unblock", "--all", "--yes"]);
    assert!(text.contains("No client is blocked"), "{text}");
    assert_eq!(m.commands().len(), 1);
}

#[test]
fn nothing_is_sent_without_a_yes_in_a_dry_run_or_for_a_free_client() {
    let m = Miniserver::new(true);
    assert!(m.fails(&["firewall", "unblock", "--all"]).contains("--yes"));
    let dry = m.ok(&["--dry-run", "firewall", "unblock", "198.51.100.7"]);
    assert!(dry.contains(&format!("unblock/{OUTSIDE}")), "{dry}");
    let free = m.ok(&["firewall", "unblock", "192.0.2.35", "--yes"]);
    assert!(free.contains("is not blocked"), "{free}");
    let unknown = m.fails(&["firewall", "unblock", "all", "--yes"]);
    assert!(unknown.contains("knows no client"), "{unknown}");
    m.ok(&["firewall", "end-lockdown", "--yes"]);
    assert!(m.commands().is_empty(), "{:?}", m.commands());
}

#[test]
fn a_block_that_stays_is_an_error() {
    let m = Miniserver::new(false);
    let e = m.fails(&["firewall", "unblock", "198.51.100.7", "--yes"]);
    assert!(e.contains("still blocked"), "{e}");
    let e = m.fails(&["firewall", "unblock", "--all", "--yes"]);
    assert!(e.contains("2 clients are still blocked"), "{e}");
}

#[test]
fn an_address_in_two_channels_needs_the_ref() {
    let m = Miniserver::new(true);
    m.status.lock().unwrap()["clients"][2]["key"] = json!("198.51.100.7");
    let e = m.fails(&["firewall", "unblock", "198.51.100.7", "--yes"]);
    assert!(e.contains(LAN) && e.contains(OUTSIDE), "{e}");
    assert!(m.commands().is_empty());
}

#[test]
fn a_lockdown_shows_and_ends() {
    let m = Miniserver::new(true);
    m.status.lock().unwrap()["lockdown"] = json!({ "active": true, "remaining": 90 });
    assert!(m.ok(&["firewall"]).contains("Lockdown: active, 90 s left"));
    m.ok(&["firewall", "end-lockdown", "--yes"]);
    assert_eq!(m.commands(), ["endlockdown"]);
    assert!(!m.ok(&["firewall"]).contains("Lockdown"));
}

#[test]
fn a_firmware_without_a_firewall_says_so() {
    let mut m = Miniserver::new(true);
    m.server.reset();
    let e = m.fails(&["firewall"]);
    assert!(e.contains("has no application firewall"), "{e}");
    // a refusal is not an old firmware
    m.server = MockServer::start();
    m.server.mock(|when, then| {
        when.method(GET).path("/jdev/sys/firewallstatus");
        then.status(200)
            .body(r#"{"LL":{"control":"x","value":"","Code":"403"}}"#);
    });
    std::fs::write(
        m.dir.path().join("config.yaml"),
        format!("host: {}\nuser: test\npass: test\n", m.server.base_url()),
    )
    .unwrap();
    let e = m.fails(&["firewall"]);
    assert!(e.contains("403") && !e.contains("no application"), "{e}");
}
