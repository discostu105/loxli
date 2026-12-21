//! `loxli hw pair` and `loxli hw replace` against a fake Miniserver that keeps
//! a device list. What it answers is what the Loxone App expects; no real
//! Miniserver has been asked.

use assert_cmd::Command;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

const ROOM: &str = "20000000-0000-0001-ffff000000000001";
const OLD: &str = "10000000-0000-0010-ffff000000000001";

#[derive(Default)]
struct State {
    /// The paths asked for, decoded
    asked: Vec<String>,
    devices: Vec<Value>,
    /// The code `create` and `replace` answer; `None` drops the connection
    /// after the change
    write_code: Option<u16>,
}

struct Miniserver {
    url: String,
    state: Arc<Mutex<State>>,
    dir: tempfile::TempDir,
}

fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&path[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn ll(code: u16, value: &str) -> String {
    json!({ "LL": { "control": "x", "value": value, "Code": code.to_string() } }).to_string()
}

fn device(serial: &str, uuid: &str, name: &str, kind: &str, room: Option<&str>) -> Value {
    json!({ "name": name, "type": kind, "serialNr": serial, "msSerial": "504F94000001",
        "extension": { "msSerial": "504F94000001", "serialNr": "13000001" }, "uuid": uuid,
        "deviceState": true, "room": room })
}

impl State {
    fn list(&self, devs: bool) -> String {
        let devices = if devs {
            self.devices.clone()
        } else {
            Vec::new()
        };
        json!([{ "serialNr": "504F94000001", "techtags": [{ "name": "tree", "devices": [{
            "name": "Tree", "type": "TreeBase", "serialNr": "13000001", "msSerial": "504F94000001",
            "captions": [{ "name": "Branch", "type": "LoxCaption.3", "serialNr": "",
                "devices": devices }] }] }] }])
        .to_string()
    }

    /// The answer to `path`; `None` drops the connection.
    fn answer(&mut self, path: &str) -> Option<(u16, String)> {
        let found = json!([{ "serialNr": "B0000009", "name": "Touch", "type": "TouchTree",
            "extension": "13000001", "msSerial": "504F94000001", "capabilities": 81 }]);
        let livelearn = path.strip_prefix("/jdev/sps/livelearn/");
        let body = match livelearn {
            Some("listtree/techs/-1") => json!([{ "serialNr": "504F94000001",
                "techtags": [{ "name": "tree" }] }])
            .to_string(),
            Some("listtree/techs/504F94000001/tree") => self.list(false),
            Some("listtree/techs/504F94000001/tree/devs") => self.list(true),
            Some("search/13000001/lox-cli") => ll(200, "[]"),
            Some("results") => ll(200, &found.to_string()),
            Some("stop" | "keepalive") => ll(200, ""),
            Some(cmd) if cmd.starts_with("create/") || cmd.starts_with("replace/") => {
                let refused = self.write_code.is_some_and(|c| c >= 400);
                let parts: Vec<&str> = cmd.splitn(4, '/').collect();
                match parts.as_slice() {
                    _ if refused => {}
                    ["create", "50:4F:94:00:00:01|13000001", serial, settings] => {
                        let s: Value = serde_json::from_str(settings).unwrap();
                        self.devices.push(device(
                            serial,
                            "10000000-0000-0099-ffff000000000001",
                            s["name"].as_str().unwrap(),
                            "TouchTree",
                            s["roomUuid"].as_str(),
                        ));
                    }
                    ["replace", serial, uuid] => {
                        let old = self.devices.iter_mut().find(|d| d["uuid"] == *uuid);
                        old.unwrap()["serialNr"] = json!(serial);
                    }
                    other => panic!("{other:?}"),
                }
                ll(self.write_code?, "")
            }
            None if path == "/data/LoxApp3.json" => json!({
                "lastModified": "2026-12-01 12:00:00", "softwareVersion": [17, 3, 12, 11],
                "rooms": { ROOM: { "name": "Küche", "uuid": ROOM } }, "controls": {} })
            .to_string(),
            _ => return Some((404, ll(404, ""))),
        };
        Some((200, body))
    }
}

fn serve(stream: TcpStream, state: &Mutex<State>) {
    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
    let Some(Ok(request)) = lines.next() else {
        return;
    };
    // the head ends with an empty line
    while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
    let path = decode(request.split(' ').nth(1).unwrap());
    let mut state = state.lock().unwrap();
    state.asked.push(path.clone());
    if let Some((code, body)) = state.answer(&path) {
        let mut stream = stream;
        let _ = write!(
            stream,
            "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
    }
}

impl Miniserver {
    fn start(write_code: Option<u16>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State {
            devices: vec![device(
                "B0000001",
                OLD,
                "Hall",
                "RoomsensorTree",
                Some(ROOM),
            )],
            write_code,
            ..Default::default()
        }));
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serve(stream, &shared);
            }
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.yaml"),
            format!("host: {url}\nuser: test\npass: test\n"),
        )
        .unwrap();
        Miniserver { url, state, dir }
    }

    fn lox(&self, args: &[&str]) -> (bool, String, String) {
        assert!(self.url.starts_with("http://127.0.0.1:"));
        let out = Command::cargo_bin("loxli")
            .unwrap()
            .env("LOX_CONFIG", self.dir.path().join("config.yaml"))
            .env("HOME", self.dir.path())
            .current_dir(self.dir.path())
            .args(args)
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.success(), text(&out.stdout), text(&out.stderr))
    }

    /// What was asked for that does more than read.
    fn acted(&self) -> Vec<String> {
        let reads = ["listtree", "getoptions", "LoxApp3"];
        let state = self.state.lock().unwrap();
        (state.asked.iter())
            .filter(|p| !reads.iter().any(|r| p.contains(r)))
            .map(|p| p.trim_start_matches("/jdev/sps/livelearn/").to_string())
            .collect()
    }
}

#[test]
fn pair_sends_the_settings_and_reports_the_listed_device() {
    let ms = Miniserver::start(Some(200));
    let (ok, stdout, stderr) = ms.lox(&[
        "-o",
        "json",
        "hw",
        "pair",
        "b0000009",
        "--name",
        "Taster Küche",
        "--room",
        "küche",
        "--place",
        "Tür & Wand",
        "--yes",
    ]);
    assert!(ok, "{stdout}\n{stderr}");
    let create = format!(
        "create/50:4F:94:00:00:01|13000001/B0000009/\
         {{\"name\":\"Taster Küche\",\"place\":\"Tür & Wand\",\"roomUuid\":\"{ROOM}\"}}"
    );
    assert_eq!(
        ms.acted(),
        [
            "search/13000001/lox-cli",
            "results",
            "keepalive",
            &create,
            "stop"
        ]
    );
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["device"]["name"], "Taster Küche");
    assert_eq!(v["device"]["room_name"], "Küche");
    assert_eq!(v["found"]["capability_names"][0], "place");
    assert_eq!(v["answer"], "");
    assert!(
        v["next"].as_str().unwrap().contains("loxli config push"),
        "{v}"
    );
}

#[test]
fn replace_keeps_the_uuid_and_warns_about_another_type() {
    let ms = Miniserver::start(Some(200));
    let (ok, stdout, stderr) = ms.lox(&["hw", "replace", "B0000001", "B0000009", "--yes"]);
    assert!(ok, "{stdout}\n{stderr}");
    assert!(ms.acted().contains(&format!("replace/B0000009/{OLD}")));
    assert!(stdout.contains("took the place of"), "{stdout}");
    assert!(stdout.contains("Before the next `loxli config push`"));
    assert_eq!(
        stderr.matches("warning:").count(),
        1,
        "once, not again at the end: {stderr}"
    );
    assert!(stderr.contains("Hall is a RoomsensorTree, but B0000009 is a TouchTree"));
}

#[test]
fn a_dropped_connection_does_not_send_the_pairing_twice() {
    let ms = Miniserver::start(None);
    let (ok, stdout, stderr) = ms.lox(&["-o", "json", "hw", "pair", "B0000009", "--yes"]);
    assert!(ok, "{stdout}\n{stderr}");
    let sent = ms.acted();
    assert_eq!(
        sent.iter().filter(|c| c.starts_with("create/")).count(),
        1,
        "{sent:?}"
    );
    assert_eq!(sent.last().unwrap(), "stop");
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["answer"], Value::Null);
    assert_eq!(v["device"]["name"], "Touch");
    assert!(stderr.contains("got lost"), "{stderr}");
}

#[test]
fn a_refused_pairing_fails_and_ends_the_search() {
    let ms = Miniserver::start(Some(406));
    let (ok, stdout, _) = ms.lox(&["-o", "json", "hw", "pair", "B0000009", "--yes"]);
    assert!(!ok);
    assert!(stdout.contains("no room for another device"), "{stdout}");
    assert_eq!(ms.acted().last().unwrap(), "stop");
}

#[test]
fn nothing_is_searched_without_a_yes_a_free_serial_or_a_real_run() {
    let ms = Miniserver::start(Some(200));
    let refused = |args: &[&str], says: &str| {
        let (ok, stdout, stderr) = ms.lox(args);
        assert!(!ok, "{stdout}");
        assert!(
            format!("{stdout}{stderr}").contains(says),
            "{stdout}{stderr}"
        );
    };
    refused(
        &["-o", "json", "hw", "pair", "B0000009"],
        "confirmation_required",
    );
    refused(&["hw", "replace", "B0000001", "B0000009"], "requires --yes");
    refused(&["hw", "pair", "B0000001", "--yes"], "already paired as");
    refused(
        &["hw", "replace", "B0000007", "B0000009", "--yes"],
        "no paired device",
    );
    refused(
        &["hw", "pair", "B0000009", "--room", "Bad", "--yes"],
        "No room is called 'Bad'",
    );
    refused(
        &["hw", "pair", "B0000009", "--name", "a/b", "--yes"],
        "--name cannot contain",
    );
    refused(&["hw", "pair", "B0000009", "--row", "2"], "--switchboard");

    let (ok, stdout, stderr) = ms.lox(&[
        "--dry-run",
        "hw",
        "pair",
        "B0000009",
        "--room",
        "Küche",
        "--name",
        "Hall",
    ]);
    assert!(ok, "{stderr}");
    assert!(
        stdout.contains("create/50:4F:94:00:00:01|13000001/B0000009/{\"name\":\"Hall\""),
        "{stdout}"
    );
    let (ok, stdout, _) = ms.lox(&["--dry-run", "hw", "replace", "B0000001", "B0000009"]);
    assert!(ok && stdout.contains(&format!("replace/B0000009/{OLD}")));
    assert!(ms.acted().is_empty(), "{:?}", ms.acted());
}
