//! `loxli messages`, and the messages in `loxli status` and `loxli health`,
//! against a mock Miniserver that keeps a message center: an action it
//! accepts shows in the next `getEntries`.

use assert_cmd::Command;
use httpmock::prelude::*;
use httpmock::{HttpMockRequest, HttpMockResponse, Mock};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const CENTER: &str = "1f000000-001a-0000-ffff000000000000";
/// Lists "Stop monitoring this device" (2009) before "Confirm" (1005).
const DEVICE1: &str = "1f000000-0000-0000-ffff000000000000";
/// Offers "OK" (1003) only.
const DEVICE2: &str = "1f000000-0006-0000-ffff000000000000";
/// Confirmed, offers 2009 only.
const DEVICE6: &str = "1f000000-000e-0000-ffff000000000000";

fn sample() -> Value {
    serde_json::from_str(include_str!(
        "../crates/loxone-client/tests/fixtures/message_center.json"
    ))
    .unwrap()
}

/// What the Miniserver does with an action.
#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Runs,
    /// Answers 200 and leaves the message as it is.
    Ignores,
    /// Answers with Code 403.
    Refuses,
    /// Runs it, and refuses to list the messages afterwards.
    RunsThenFails,
}

struct Miniserver {
    server: MockServer,
    dir: tempfile::TempDir,
    /// `entry/action` of every action received.
    actions: Arc<Mutex<Vec<String>>>,
}

fn reply(body: String) -> HttpMockResponse {
    HttpMockResponse::builder().status(200).body(body).build()
}

fn envelope(value: Value, code: &str) -> String {
    json!({ "LL": { "control": "dev/sps/io", "value": value, "Code": code } }).to_string()
}

impl Miniserver {
    fn new(answer: Answer) -> Self {
        Self::with(answer, sample())
    }

    fn with(answer: Answer, messages: Value) -> Self {
        let m = Self::without_center();
        let messages = Arc::new(Mutex::new(messages));
        let read = messages.clone();
        let sent = m.actions.clone();
        m.server.mock(|when, then| {
            when.method(GET)
                .path(format!("/jdev/sps/io/{CENTER}/getEntries/2"));
            then.respond_with(move |_: &HttpMockRequest| {
                if answer == Answer::RunsThenFails && !sent.lock().unwrap().is_empty() {
                    return reply(envelope(json!(""), "403"));
                }
                // the Miniserver sends the JSON as text
                let text = read.lock().unwrap().to_string();
                reply(envelope(Value::String(text), "200"))
            });
        });
        let actions = m.actions.clone();
        m.server.mock(|when, then| {
            when.method(GET)
                .path_includes(format!("/jdev/sps/io/{CENTER}/action/"));
            then.respond_with(move |req: &HttpMockRequest| {
                let path = req.uri().path().to_string();
                let call = path.split("/action/").nth(1).unwrap().to_string();
                let (entry, _) = call.split_once('/').unwrap();
                if answer == Answer::Runs {
                    let mut v = messages.lock().unwrap();
                    for e in v["entries"].as_array_mut().unwrap() {
                        if e["entryUuid"] == *entry {
                            e["confirmedAt"] = json!(1_767_300_000);
                        }
                    }
                }
                actions.lock().unwrap().push(call);
                reply(envelope(
                    json!("1"),
                    if answer == Answer::Refuses {
                        "403"
                    } else {
                        "200"
                    },
                ))
            });
        });
        m.structure(json!({ CENTER: {
            "name": "Systemstatus", "uuidAction": CENTER,
            "states": { "changed": "1f000000-001b-0000-ffff000000000000" },
        } }));
        m
    }

    /// Everything but the structure file and the message center.
    fn without_center() -> Self {
        let server = MockServer::start();
        for (path, value) in [
            ("/dev/cfg/version", "17.3.12.11"),
            ("/dev/sps/state", "5"),
            ("/dev/sys/heap", "1000/4000kB"),
            ("/dev/sys/check", "3"),
        ] {
            server.mock(|when, then| {
                when.method(GET).path(path);
                then.status(200)
                    .body(format!(r#"<LL control="x" value="{value}" Code="200"/>"#));
            });
        }
        server.mock(|when, then| {
            when.method(GET).path("/data/status");
            then.status(200).body(
                r#"<Status><Miniserver Name="House" IP="192.0.2.1" Offline="false"/></Status>"#,
            );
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
            actions: Arc::default(),
        }
    }

    fn structure(&self, message_center: Value) -> Mock<'_> {
        self.server.mock(|when, then| {
            when.method(GET).path("/data/LoxApp3.json");
            then.status(200).json_body(json!({
                "rooms": {
                    "1f000000-0002-0000-ffff000000000000": { "name": "Kitchen" },
                    "1f000000-0009-0000-ffff000000000000": { "name": "Office" },
                },
                "controls": {},
                "messageCenter": message_center,
            }));
        })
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

    /// stdout of a command that works.
    fn ok(&self, args: &[&str]) -> String {
        let out = self.lox(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(&[&["-o", "json"], args].concat())).unwrap()
    }

    /// The JSON error of a command that fails.
    fn error(&self, args: &[&str]) -> Value {
        let out = self.lox(&[&["-o", "json"], args].concat());
        assert!(!out.status.success(), "{args:?}: {out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn actions(&self) -> Vec<String> {
        self.actions.lock().unwrap().clone()
    }
}

#[test]
fn the_open_messages_are_listed_newest_first() {
    let m = Miniserver::new(Answer::Runs);
    let text = m.ok(&["messages"]);
    assert!(text.contains("5 open messages"), "{text}");
    assert!(
        text.contains("Device 1: Device Offline") && text.contains("Kitchen, Hall"),
        "{text}"
    );
    assert!(!text.contains("Device 6") && !text.contains("Device 7"));

    let v = m.json(&["messages"]);
    let names: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Device 5", "Device 4", "Device 3", "Device 2", "Device 1"]
    );
    let d1 = &v[4];
    let local = chrono::DateTime::from_timestamp(1_767_229_200, 0)
        .unwrap()
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    for (key, expected) in [
        ("uuid", json!(DEVICE1)),
        ("severity", json!(3)),
        ("severity_text", json!("important")),
        ("state", json!("open")),
        ("room", json!("Kitchen")),
        ("place", json!("Hall")),
        ("time", json!(1_767_229_200)),
        ("time_text", json!(local)),
        ("confirm_action", json!(1005)),
    ] {
        assert_eq!(d1[key], expected, "{key}");
    }
    assert!(m.actions().is_empty());
}

#[test]
fn all_adds_the_confirmed_and_the_past_ones() {
    let m = Miniserver::new(Answer::Runs);
    let v = m.json(&["messages", "--all"]);
    assert_eq!(v.as_array().unwrap().len(), 9);
    let text = m.ok(&["messages", "--all"]);
    assert!(text.contains("9 messages, 5 open"), "{text}");
    let shown = m.ok(&["messages", "show", "Device 7"]);
    assert!(shown.contains("past") && shown.contains("Synthetic description."));
    let shown = m.ok(&["messages", "show", DEVICE1]);
    assert!(
        shown.contains("2009   Stop monitoring this device (needs further rights)\n")
            && shown.contains("1005   Confirm (loxli messages confirm)"),
        "{shown}"
    );
}

#[test]
fn confirm_runs_the_messages_own_confirm() {
    for (query, expected) in [
        ("device 1", format!("{DEVICE1}/1005")),
        (DEVICE2, format!("{DEVICE2}/1003")),
        ("1f000000-0006", format!("{DEVICE2}/1003")),
    ] {
        let m = Miniserver::new(Answer::Runs);
        let v = m.json(&["messages", "confirm", query, "--yes"]);
        assert_eq!(v["ok"], true);
        assert_eq!(v["message"]["state"], "confirmed", "{v}");
        assert_eq!(m.actions(), [expected]);
        assert_eq!(m.json(&["messages"]).as_array().unwrap().len(), 4);
    }
}

#[test]
fn nothing_is_sent_without_a_yes_or_in_a_dry_run() {
    let m = Miniserver::new(Answer::Runs);
    let e = m.error(&["messages", "confirm", "Device 1"]);
    assert_eq!(e["error"], "confirmation_required", "{e}");
    let e = m.error(&["messages", "run", "Device 1", "2009"]);
    assert_eq!(e["error"], "confirmation_required", "{e}");
    let v = m.json(&["--dry-run", "messages", "confirm", "Device 1", "--yes"]);
    assert_eq!(v["dry_run"], true);
    assert_eq!(
        v["request"],
        format!("GET /jdev/sps/io/{CENTER}/action/{DEVICE1}/1005")
    );
    assert!(m.actions().is_empty());
}

#[test]
fn stop_monitoring_needs_its_id() {
    let m = Miniserver::new(Answer::Runs);
    // confirmed already: only "stop monitoring" is left to run
    let e = m.error(&["messages", "confirm", DEVICE6, "--yes"]);
    assert_eq!(e["error"], "message_not_open", "{e}");
    let e = m.error(&["messages", "run", "Device 2", "2009", "--yes"]);
    assert_eq!(e["error"], "action_not_available", "{e}");
    assert!(e["message"].as_str().unwrap().contains("1003 \"OK\""));
    assert!(m.actions().is_empty());
    m.ok(&["messages", "run", "Device 1", "2009", "--yes"]);
    assert_eq!(m.actions(), [format!("{DEVICE1}/2009")]);
}

#[test]
fn an_open_message_without_a_confirm_is_not_confirmed_another_way() {
    let mut messages = sample();
    messages["entries"][0]["actions"]
        .as_array_mut()
        .unwrap()
        .retain(|a| a["actionId"] == 2009);
    let m = Miniserver::with(Answer::Runs, messages);
    let e = m.error(&["messages", "confirm", "Device 1", "--yes"]);
    assert_eq!(e["error"], "action_not_available", "{e}");
    assert!(e["message"].as_str().unwrap().contains("2009"), "{e}");
    assert!(m.actions().is_empty());
}

#[test]
fn a_name_that_fits_several_messages_is_not_guessed() {
    let m = Miniserver::new(Answer::Runs);
    let e = m.error(&["messages", "confirm", "device", "--yes"]);
    assert_eq!(e["error"], "ambiguous_message", "{e}");
    assert!(e["message"].as_str().unwrap().contains(DEVICE1), "{e}");
    let e = m.error(&["messages", "confirm", "1f000000", "--yes"]);
    assert_eq!(e["error"], "ambiguous_message", "{e}");
    for query in ["nothing", ""] {
        let e = m.error(&["messages", "confirm", query, "--yes"]);
        assert_eq!(e["error"], "message_not_found", "{e}");
    }
    assert!(m.actions().is_empty());
}

#[test]
fn a_message_that_stays_open_is_reported() {
    let m = Miniserver::new(Answer::Ignores);
    let e = m.error(&["messages", "confirm", "Device 1", "--yes"]);
    assert_eq!(e["error"], "not_confirmed", "{e}");
    assert_eq!(m.actions().len(), 1, "sent once");
    let m = Miniserver::new(Answer::Refuses);
    let e = m.error(&["messages", "confirm", "Device 1", "--yes"]);
    assert!(e["message"].as_str().unwrap().contains("forbidden"), "{e}");
    assert_eq!(m.actions().len(), 1);
}

/// The command was sent: a second one on an error exit would be wrong.
#[test]
fn a_failed_check_after_the_action_is_a_note() {
    let m = Miniserver::new(Answer::RunsThenFails);
    let v = m.json(&["messages", "confirm", "Device 1", "--yes"]);
    let note = v["note"].as_str().unwrap();
    assert!(note.contains("Reading the messages again failed"), "{note}");
    assert_eq!(v["message"]["state"], "open", "as last read");
    assert_eq!(m.actions().len(), 1);
}

#[test]
fn status_and_health_show_the_open_messages() {
    let m = Miniserver::new(Answer::Runs);
    let text = m.ok(&["status"]);
    assert!(
        text.contains("Messages:    5 open, worst: critical"),
        "{text}"
    );
    let text = m.ok(&["health"]);
    assert!(
        text.contains("System messages: 5 open, worst: critical"),
        "{text}"
    );
    for cmd in ["status", "health"] {
        let v = m.json(&[cmd]);
        assert_eq!(
            v["messages"],
            json!({ "open": 5, "worst_severity": 4, "worst_severity_text": "critical",
                "by_severity": { "critical": 1, "important": 2, "warning": 2 } }),
            "{cmd}"
        );
    }
}

#[test]
fn status_and_health_work_without_open_messages() {
    let m = Miniserver::with(Answer::Runs, json!({ "entries": [] }));
    assert!(m.ok(&["status"]).contains("Messages:    none open"));
    assert_eq!(m.json(&["health"])["messages"]["open"], 0);
    assert!(m.ok(&["messages"]).contains("No open messages."));
    assert_eq!(m.json(&["messages"]), json!([]));
}

#[test]
fn older_firmware_has_no_messages_and_no_failure() {
    let m = Miniserver::without_center();
    m.structure(Value::Null);
    let text = m.ok(&["status"]);
    assert!(
        text.contains("17.3.12.11") && !text.contains("Messages"),
        "{text}"
    );
    for cmd in ["status", "health"] {
        assert_eq!(m.json(&[cmd])["messages"], Value::Null, "{cmd}");
    }
    let e = m.error(&["messages"]);
    assert_eq!(e["error"], "no_message_center", "{e}");
}

#[test]
fn status_and_health_work_for_a_user_without_the_right() {
    let m = Miniserver::without_center();
    m.structure(json!({ CENTER: { "uuidAction": CENTER } }));
    m.server.mock(|when, then| {
        when.method(GET).path_includes("/getEntries/2");
        then.status(200).body(envelope(json!(""), "403"));
    });
    let text = m.ok(&["status"]);
    assert!(text.contains("Messages:    not readable"), "{text}");
    for cmd in ["status", "health"] {
        let v = m.json(&[cmd]);
        assert_eq!(v["messages"]["open"], Value::Null);
        let reason = v["messages"]["error"].as_str().unwrap();
        assert!(reason.contains("forbidden"), "{reason}");
    }
    assert!(!m.lox(&["messages"]).status.success());
}

#[test]
fn an_unreadable_structure_file_does_not_stop_the_status() {
    let m = Miniserver::without_center();
    m.server.mock(|when, then| {
        when.method(GET).path("/data/LoxApp3.json");
        then.status(403);
    });
    assert!(m.ok(&["status"]).contains("Messages:    not readable"));
}
