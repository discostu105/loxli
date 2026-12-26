//! Messages, the firewall, backups, firmware and restarts, against a
//! Miniserver that has them.

use std::collections::VecDeque;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use loxone_client::ftp::{DirRead, EntryKind, FileRead, RemoteEntry};

use super::*;
use crate::backup::Source;

const CENTER: &str = "1f000000-001a-0000-ffff000000000000";
/// Open. Offers "Stop monitoring this device" (2009) before "Confirm" (1005)
const DEVICE1: &str = "1f000000-0000-0000-ffff000000000000";
/// Its login is blocked
const LAN: &str = "ref:0:33333333333333333333333333333333";
const OLD: &str = "16.1.11.6";
const NEW: &str = "16.2.1.4";

/// What a Miniserver has to say about itself.
#[derive(Default)]
pub struct Care {
    /// `None`: no message center
    pub messages: Mutex<Option<Value>>,
    /// `None`: no firewall
    pub firewall: Mutex<Option<Value>>,
    /// The commands it got
    pub sent: Mutex<Vec<String>>,
    /// What it answers next when asked for its firmware, `None` while it is
    /// offline. The last one stays.
    pub firmware: Mutex<VecDeque<Option<&'static str>>>,
    /// Those after an update was asked for
    pub update: Mutex<Vec<Option<&'static str>>>,
    /// How long reading a file takes
    pub slow_file: Mutex<Duration>,
    /// A file that cannot be read
    pub lost_file: Mutex<Option<String>>,
}

fn ll(value: Value) -> Response {
    Json(json!({"LL": {"value": value, "Code": "200"}})).into_response()
}

impl Care {
    /// Messages, a firewall that blocks somebody, and an update.
    pub fn fill(&self) {
        let fixture = |s: &str| Some(serde_json::from_str(s).unwrap());
        *self.messages.lock().unwrap() = fixture(include_str!(
            "../../../crates/loxone-client/tests/fixtures/message_center.json"
        ));
        *self.firewall.lock().unwrap() = fixture(include_str!(
            "../../../crates/loxone-client/tests/fixtures/firewallstatus.json"
        ));
        *self.update.lock().unwrap() = vec![Some(OLD), Some(OLD), None, None, Some(NEW)];
    }

    /// The answer to a command for a control, when it is the message center.
    pub fn io(&self, command: &str) -> Option<Response> {
        let command = command.strip_prefix(CENTER)?.trim_start_matches('/');
        let mut messages = self.messages.lock().unwrap();
        let messages = messages.as_mut()?;
        if let Some(action) = command.strip_prefix("action/") {
            self.sent.lock().unwrap().push(action.into());
            let (entry, id) = action.split_once('/').unwrap();
            for m in messages["entries"].as_array_mut().unwrap() {
                if m["entryUuid"] == entry && id == "1005" {
                    m["confirmedAt"] = 1_767_229_300.into();
                }
            }
            return Some(ll(1.into()));
        }
        Some(ll(messages.to_string().into()))
    }

    /// The answer to anything else it knows.
    pub fn other(&self, path: &str) -> Option<Response> {
        let sent = |c: &str| self.sent.lock().unwrap().push(c.into());
        if path == "/data/LoxApp3.json" {
            let mut s = structure();
            if self.messages.lock().unwrap().is_some() {
                s["messageCenter"] = json!({CENTER: {
                    "name": "Nachrichten", "uuidAction": CENTER, "states": {"changed": "s9"},
                }});
            }
            return Some(Json(s).into_response());
        }
        if path == "/dev/cfg/version" || path == "/jdev/cfg/version" {
            let mut next = self.firmware.lock().unwrap();
            let now = match next.len() {
                0 => Some(OLD),
                1 => next[0],
                _ => next.pop_front().unwrap(),
            };
            return Some(match now {
                Some(v) if path.starts_with("/j") => ll(v.into()),
                Some(v) => format!(r#"<LL value="{v}" Code="200"/>"#).into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            });
        }
        if path == "/dev/cfg/mac" {
            return Some(r#"<LL value="50:4F:94:11:22:33" Code="200"/>"#.into_response());
        }
        if path == "/jdev/cfg/mac" {
            return Some(ll("50:4F:94:11:22:33".into()));
        }
        if path == "/jdev/sys/updatetolatestrelease" {
            sent("update");
            *self.firmware.lock().unwrap() = self.update.lock().unwrap().iter().copied().collect();
            return Some(ll(1.into()));
        }
        if path == "/updatecheck.xml" {
            return Some(
                format!(
                    r#"<Miniserversoftware><Release Version="{NEW}" Path="https://example.com/config.zip"/></Miniserversoftware>"#
                )
                .into_response(),
            );
        }
        let command = path.strip_prefix("/jdev/sys/firewall")?;
        let mut status = self.firewall.lock().unwrap();
        let Some(status) = status.as_mut() else {
            return Some(StatusCode::NOT_FOUND.into_response());
        };
        if command == "status" {
            return Some(Json(status.clone()).into_response());
        }
        let command = command.trim_start_matches('/');
        sent(command);
        if command == "endlockdown" {
            status["lockdown"] = json!({"active": false, "remaining": 0});
        }
        for c in status["clients"].as_array_mut().unwrap() {
            let own = format!("unblock/{}", c["ref"].as_str().unwrap());
            if command == own || command == "unblock/all" {
                c["measure"] = json!("allow");
                c["blockRemaining"] = json!(0);
                c["loginBlockRemaining"] = json!(0);
            }
        }
        Some(ll(1.into()))
    }
}

/// The files of the Miniserver.
struct Card(Arc<Fake>);

const FILES: [(&str, &str); 3] = [
    ("/prog", "sps_0001_20260101000000.zip"),
    ("/sys", "config.xml"),
    ("/log", "def.log"),
];

impl Source for Card {
    fn list(&mut self, dir: &str) -> Result<DirRead> {
        let entry = |name: &str, kind, size| RemoteEntry {
            name: name.into(),
            kind,
            size,
        };
        let program = self.0.zip.lock().unwrap().len() as u64;
        Ok(DirRead::Entries(match dir {
            "/" => (FILES.iter())
                .map(|(d, _)| entry(&d[1..], EntryKind::Directory, 0))
                .collect(),
            _ => (FILES.iter())
                .filter(|(d, _)| *d == dir)
                .map(|(d, f)| {
                    let size = if *d == "/prog" { program } else { 4 };
                    entry(f, EntryKind::File, size)
                })
                .collect(),
        }))
    }

    fn read(&mut self, path: &str, on_bytes: &mut dyn FnMut(usize)) -> Result<FileRead> {
        std::thread::sleep(*self.0.care.slow_file.lock().unwrap());
        if self.0.care.lost_file.lock().unwrap().as_deref() == Some(path) {
            return Ok(FileRead::Refused("426 Connection closed".into()));
        }
        let data = match path.starts_with("/prog") {
            true => self.0.zip.lock().unwrap().clone(),
            false => b"file".to_vec(),
        };
        on_bytes(data.len());
        Ok(FileRead::Content(data))
    }
}

pub fn upkeep(ms: Arc<Fake>, host: &str) -> upkeep::Upkeep {
    let mut u = upkeep::Upkeep::default();
    u.files = Arc::new(move |_| Ok(Box::new(Card(ms.clone()))));
    u.server = format!("{host}/updatecheck.xml");
    // the demo is to be watched
    let demo = std::env::var_os("LOX_DEMO").is_some();
    u.pace = Duration::from_millis(if demo { 2000 } else { 10 });
    u
}

async fn filled() -> House {
    let h = start().await;
    h.ms.care.fill();
    h
}

impl House {
    fn told(&self) -> Vec<String> {
        self.ms.care.sent.lock().unwrap().clone()
    }

    /// The job once it is like that.
    async fn job(&self, is: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..500 {
            let v = self.get("upkeep").await["job"].clone();
            if is(&v) {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the job does not get there");
    }

    async fn job_done(&self) -> Value {
        self.job(|job| job["running"] == false).await
    }

    async fn yes(&self, path: &str, body: Value) -> Value {
        let (status, v) = self.send("POST", path, Some(body)).await;
        assert_eq!(status, 200, "{path}: {v}");
        v
    }

    async fn no_to(&self, path: &str, body: Value) -> String {
        let (status, v) = self.send("POST", path, Some(body)).await;
        assert!(status >= 400, "{path}: {v}");
        v["error"].as_str().unwrap().to_string()
    }
}

// ── Messages ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn messages_show_what_can_be_done_about_them() {
    let h = filled().await;
    let v = h.get("messages").await;
    let now = v["now"].as_array().unwrap();
    assert_eq!(now.iter().filter(|m| m["state"] == "open").count(), 5);
    assert_eq!(now.iter().filter(|m| m["state"] == "confirmed").count(), 1);
    assert_eq!(now[0]["state"], "open", "what is left to do comes first");
    assert_eq!(v["over"], 3);
    let m = now.iter().find(|m| m["uuid"] == DEVICE1).unwrap();
    assert_eq!(m["name"], "Device 1");
    assert_eq!(
        m["about"],
        json!([
            "1f000000-0003-0000-ffff000000000000",
            "1f000000-0004-0000-ffff000000000000",
            "1f000000-0005-0000-ffff000000000000"
        ])
    );
    assert_eq!(m["confirm"], 1005);
    let past = &v["past"][0];
    assert_eq!(past["actions"], json!([]), "nothing is left to do");
}

#[tokio::test]
async fn a_message_is_confirmed_at_once() {
    let h = filled().await;
    let v = h
        .yes(&format!("messages/{DEVICE1}"), json!({"action": 1005}))
        .await;
    assert_eq!(v["warnings"], json!([]));
    assert_eq!(h.told(), [format!("{DEVICE1}/1005")]);
    let v = h.get("messages").await;
    let m = (v["now"].as_array().unwrap().iter())
        .find(|m| m["uuid"] == DEVICE1)
        .unwrap();
    assert_eq!(m["state"], "confirmed");
    assert_eq!(m["confirm"], Value::Null, "once is enough");
}

#[tokio::test]
async fn anything_else_a_message_offers_is_asked_about() {
    let h = filled().await;
    let path = format!("messages/{DEVICE1}");
    let v = h.yes(&path, json!({"action": 2009})).await;
    let title = v["ask"]["title"].as_str().unwrap();
    assert!(title.ends_with('?'), "{title}");
    assert!(h.told().is_empty());
    h.yes(&path, json!({"action": 2009, "confirmed": true}))
        .await;
    assert_eq!(h.told(), [format!("{DEVICE1}/2009")]);
    let e = h
        .no_to(&path, json!({"action": 77, "confirmed": true}))
        .await;
    assert_eq!(e, "The message does not offer this any more.");
    let e = h
        .no_to(
            "messages/1f000000-0000-0000-ffff0000000000aa",
            json!({"action": 1005}),
        )
        .await;
    assert_eq!(e, "The message is not there any more.");
}

#[tokio::test]
async fn a_miniserver_without_messages_or_a_firewall_has_none() {
    let h = start().await;
    assert_eq!(h.get("messages").await, Value::Null);
    assert_eq!(h.get("firewall").await, Value::Null);
    let e = h.no_to("firewall", json!({"do": "all"})).await;
    assert_eq!(e, "This Miniserver has no firewall.");
}

// ── Firewall ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_blocked_client_gets_in_again_after_a_yes() {
    let h = filled().await;
    let kept = h.get("firewall").await["kept"].clone();
    let kept = kept.as_array().unwrap();
    let lan = kept.iter().find(|c| c["ref"] == LAN).unwrap();
    assert_eq!(lan["state"], "Login blocked for 55 s");
    let one = json!({"do": "one", "ref": LAN});
    let v = h.yes("firewall", one.clone()).await;
    let title = v["ask"]["title"].as_str().unwrap();
    assert!(title.starts_with("Let ") && title.ends_with(" in again?"));
    assert!(h.told().is_empty());
    let mut yes = one.clone();
    yes["confirmed"] = true.into();
    h.yes("firewall", yes).await;
    assert_eq!(h.told(), [format!("unblock/{LAN}")]);
    let left = h.get("firewall").await["kept"].clone();
    assert_eq!(left.as_array().unwrap().len(), kept.len() - 1);
    // it is free already
    assert_eq!(h.yes("firewall", one).await, json!({"warnings": []}));
    h.yes("firewall", json!({"do": "all", "confirmed": true}))
        .await;
    assert_eq!(h.get("firewall").await["kept"], json!([]));
}

#[tokio::test]
async fn a_lockdown_can_be_ended() {
    let h = filled().await;
    h.ms.care.firewall.lock().unwrap().as_mut().unwrap()["lockdown"] =
        json!({"active": true, "remaining": 300});
    assert_eq!(h.get("firewall").await["lockdown"], "5 min");
    let v = h.yes("firewall", json!({"do": "lockdown"})).await;
    assert_eq!(v["ask"]["title"], "End the lockdown?");
    h.yes("firewall", json!({"do": "lockdown", "confirmed": true}))
        .await;
    assert_eq!(h.told(), ["endlockdown"]);
    assert_eq!(h.get("firewall").await["lockdown"], Value::Null);
}

// ── Backups ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_backup_is_kept_downloaded_and_deleted() {
    let h = filled().await;
    assert_eq!(h.get("backups").await, json!([]));
    assert_eq!(h.get("upkeep").await["job"], Value::Null);
    let v = h.yes("backups", json!({})).await;
    assert_eq!(v["job"]["kind"], "backup");
    let job = h.job_done().await;
    assert_eq!(job["error"], Value::Null);
    assert_eq!(
        job["done"],
        "The backup is done, and every file in it can be read."
    );
    let list = h.get("backups").await;
    let b = &list[0];
    assert_eq!(b["files"], 3);
    assert_eq!(b["broken"], false);
    let name = b["name"].as_str().unwrap();
    assert!(name.starts_with("miniserver-"), "{name}");

    let r = reqwest::get(format!("{}backups/{name}", h.url))
        .await
        .unwrap();
    assert_eq!(
        r.headers()["content-disposition"],
        format!("attachment; filename=\"{name}\"")
    );
    let bytes = r.bytes().await.unwrap();
    assert_eq!(bytes.len() as u64, b["bytes"].as_u64().unwrap());
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), &bytes).unwrap();
    assert!(
        crate::backup::Archive::open(file.path())
            .unwrap()
            .verify()
            .ok()
    );

    let (status, left) = h.send("DELETE", &format!("backups/{name}"), None).await;
    assert_eq!((status, left), (200, json!([])));
}

#[tokio::test]
async fn an_incomplete_backup_says_so() {
    let h = filled().await;
    *h.ms.care.lost_file.lock().unwrap() = Some("/log/def.log".into());
    h.yes("backups", json!({})).await;
    let job = h.job_done().await;
    assert_eq!(job["done"], Value::Null);
    assert_eq!(
        job["error"],
        "The backup is not complete. loxli keeps what it could read."
    );
    let note = job["notes"][0].as_str().unwrap();
    assert!(note.starts_with("/log/def.log could not be read"), "{note}");
    let b = &h.get("backups").await[0];
    assert_eq!(b["incomplete"], true);
    assert!(b["name"].as_str().unwrap().ends_with("-incomplete.zip"));
    // it is none to rely on
    h.yes("firmware/check", json!({})).await;
    let v = h.yes("firmware/install", json!({})).await;
    assert!(v["ask"].to_string().contains("There is no backup here yet"));
}

#[tokio::test]
async fn only_a_backup_can_be_downloaded_or_deleted() {
    let h = filled().await;
    h.draft("Buch").await;
    for name in ["..%2Fdraft.json", "draft.json", "%2Fetc%2Fpasswd"] {
        assert_eq!(h.status(&format!("backups/{name}")).await, 404, "{name}");
        let (status, _) = h.send("DELETE", &format!("backups/{name}"), None).await;
        assert_eq!(status, 404, "{name}");
    }
    assert_eq!(h.get("draft").await["files"].as_object().unwrap().len(), 1);
}

#[tokio::test]
async fn saves_wait_for_a_backup_that_can_be_stopped() {
    let h = filled().await;
    *h.ms.care.slow_file.lock().unwrap() = Duration::from_millis(400);
    h.draft("Buch").await;
    h.yes("backups", json!({})).await;
    let (status, v) = h.send("POST", "save", None).await;
    assert_eq!(status, 422, "{v}");
    let e = v["error"].as_str().unwrap();
    assert!(e.contains("Wait for the backup"), "{e}");
    let e = h.no_to("backups", json!({})).await;
    assert_eq!(e, "A backup is being made. Wait for it, or stop it.");
    // the draft itself does not wait
    h.draft("Heft").await;
    let copies = |job: &Value| job["step"].as_str().unwrap().starts_with("Copying");
    h.job(copies).await;
    h.send("DELETE", "upkeep", None).await;
    let job = h.job_done().await;
    assert_eq!(job["done"], "The backup was stopped. Nothing was kept.");
    assert_eq!(h.get("backups").await, json!([]));
    let shelf = h._dir.path().join("backups");
    assert_eq!(std::fs::read_dir(shelf).unwrap().count(), 0);
    assert_eq!(h.save().await["error"], Value::Null);
}

// ── Firmware and restart ──────────────────────────────────────────────────────

#[tokio::test]
async fn an_update_is_offered_asked_about_and_followed() {
    let h = filled().await;
    let e = h.no_to("firmware/install", json!({})).await;
    assert_eq!(e, "Check for an update first.");
    let c = h.yes("firmware/check", json!({})).await["check"].clone();
    assert_eq!(c["current"], OLD);
    assert_eq!(c["new"], NEW);
    assert_eq!(c["main"], true);

    let q = h.yes("firmware/install", json!({})).await["ask"].clone();
    assert_eq!(q["title"], format!("Install firmware {NEW}?"));
    let text = q["text"].to_string();
    assert!(text.contains("There is no backup here yet"), "{text}");
    assert!(text.contains("new main version"), "{text}");
    assert!(h.told().is_empty());

    let v = h.yes("firmware/install", json!({"confirmed": true})).await;
    assert_eq!(v["job"]["kind"], "update");
    let job = h.job_done().await;
    assert_eq!(job["error"], Value::Null);
    assert_eq!(
        job["done"],
        format!("Firmware {NEW} is installed, and the program runs.")
    );
    assert_eq!(h.told(), ["update"]);
    // what was found is installed now
    h.hub.set_restarting(false);
    assert_eq!(h.get("upkeep").await["check"], Value::Null);
    let c = h.yes("firmware/check", json!({})).await["check"].clone();
    assert_eq!(c["new"], Value::Null);
}

#[tokio::test]
async fn nothing_changes_the_miniserver_during_an_update() {
    let h = people::house("127.0.0.1:0", Duration::ZERO, false).await;
    h.ms.care.fill();
    *h.ms.care.update.lock().unwrap() = vec![Some(OLD)];
    h.draft("Buch").await;
    h.yes("firmware/check", json!({})).await;
    h.yes("firmware/install", json!({"confirmed": true})).await;
    let wait = "Wait until its program runs again.";
    for (path, body) in [
        ("save", json!({"confirmed": true})),
        ("firewall", json!({"do": "all"})),
        (&*format!("messages/{DEVICE1}"), json!({"action": 1005})),
        (
            &*format!("users/{}", people::ALICE),
            json!({"do": "rename", "name": "alicia"}),
        ),
    ] {
        let e = h.no_to(path, body).await;
        assert!(e.contains(wait), "{path}: {e}");
    }
    let e = h.no_to("restart", json!({"confirmed": true})).await;
    assert!(e.contains("Wait until it is back"), "{e}");
    // the Miniserver ignores the request: nobody has to wait for ever
    h.job(|job| job["can_stop"] == true).await;
    h.send("DELETE", "upkeep", None).await;
    let job = h.job_done().await;
    let done = job["done"].as_str().unwrap();
    assert!(done.starts_with("loxli no longer waits."), "{done}");
    assert_eq!(h.told(), ["update"]);
}

#[tokio::test]
async fn an_update_made_elsewhere_is_not_repeated() {
    let h = filled().await;
    h.yes("firmware/check", json!({})).await;
    *h.ms.care.firmware.lock().unwrap() = [Some(NEW)].into();
    h.yes("firmware/install", json!({"confirmed": true})).await;
    let e = h.job_done().await["error"].clone();
    assert_eq!(
        e,
        format!("The Miniserver has firmware {NEW} by now. Check for an update again.")
    );
    assert!(h.told().is_empty());
}

#[tokio::test]
async fn a_restart_is_asked_about() {
    let h = filled().await;
    let v = h.yes("restart", json!({})).await;
    assert_eq!(v["ask"]["title"], "Restart the Miniserver?");
    assert!(h.told().is_empty());
    h.yes("restart", json!({"confirmed": true})).await;
    let job = h.job_done().await;
    assert_eq!(job["done"], "The Miniserver is back.");
    assert_eq!(h.told(), ["reboot"]);
}

// ── Operating modes ───────────────────────────────────────────────────────────

#[tokio::test]
async fn the_calendar_says_when_a_mode_is_on() {
    let h = with_tiles().await;
    let v = h.get("automations").await;
    let planned = v["planned"].as_array().unwrap();
    let heating = planned.iter().find(|p| p["mode"] == "Heizperiode").unwrap();
    assert_eq!(heating["days"], "1 October to 30 April every year");
}
