//! `loxli user add/edit/rm/group/password/visu-password` against a fake
//! Miniserver that keeps its users: what is sent, what is refused, and that
//! the result is read back. The fake follows the reference
//! `usermanagement-1700`, not observed behaviour.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use assert_cmd::Command;
use serde_json::{Value, json};

const BOSS: &str = "1a2b3c4d-0001-0001-ffff000000000001";
const ALICE: &str = "1a2b3c4d-0001-0002-ffff000000000002";
const BOB: &str = "1a2b3c4d-0001-0003-ffff000000000003";
const NEW: &str = "1a2b3c4d-0001-0009-ffff000000000009";
const FULL: &str = "1a2b3c4d-0002-0001-ffff000000000011";
const FAMILY: &str = "1a2b3c4d-0002-0002-ffff000000000012";
const STAFF: &str = "1a2b3c4d-0002-0003-ffff000000000013";
const ALL: &str = "1a2b3c4d-0002-0004-ffff000000000014";
const CONFIG: &str = "1a2b3c4d-0002-0005-ffff000000000015";

const PASSWORD: &str = "correct horse";
const SALT: &str = "73616c7479";
/// printf 'correct horse:73616c7479' | sha256sum, upper case
const HASH: &str = "6D98AA401FF6A816BA397496E172F873B97A788B08967D43F45058B2B7E01866";

/// How the fake misbehaves at a command.
#[derive(Clone)]
enum Fault {
    /// Answer with this code and value
    Refuse(u16, Value),
    /// Answer 200 and change nothing
    Ignore,
    /// Do it, and answer 200 with an empty value
    EmptyAnswer,
    /// Do it, then close the connection without an answer
    LoseAnswer,
    /// Do it, and drop the user's NFC tags too
    DropTags,
}

#[derive(Default)]
struct State {
    users: Vec<Value>,
    groups: Vec<Value>,
    faults: HashMap<String, Fault>,
    /// Every request, percent-decoded
    log: Vec<String>,
}

struct Fake {
    state: Arc<Mutex<State>>,
    dir: tempfile::TempDir,
}

fn user(name: &str, uuid: &str, admin: bool, groups: &[(&str, &str)]) -> Value {
    let groups: Vec<Value> = groups
        .iter()
        .map(|(name, uuid)| json!({ "name": name, "uuid": uuid }))
        .collect();
    json!({
        "name": name, "desc": "", "uuid": uuid, "userid": "", "isAdmin": admin,
        "changePassword": true, "userState": 0, "usergroups": groups, "nfcTags": [],
        "keycodes": [], "scorePWD": 2, "scoreVisuPWD": -2, "lastEdit": 1,
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

impl State {
    fn user(&mut self, uuid: &str) -> Option<&mut Value> {
        self.users.iter_mut().find(|u| u["uuid"] == uuid)
    }

    fn group_ref(&self, uuid: &str) -> Value {
        let g = self.groups.iter().find(|g| g["uuid"] == uuid).unwrap();
        json!({ "name": g["name"], "uuid": uuid })
    }

    /// Code and value of the answer to a command.
    fn answer(&mut self, path: &str) -> (u16, Value) {
        let parts: Vec<&str> = path.trim_start_matches("/jdev/").splitn(4, '/').collect();
        let arg = |i: usize| parts.get(i).copied().unwrap_or_default();
        match arg(1) {
            "getuserlist2" => {
                let keys = ["name", "uuid", "isAdmin", "userState"];
                let short = |u: &Value| -> Value {
                    keys.iter()
                        .map(|k| (k.to_string(), u[*k].clone()))
                        .collect::<serde_json::Map<_, _>>()
                        .into()
                };
                (200, self.users.iter().map(short).collect())
            }
            "getgrouplist" => (200, json!(self.groups)),
            "getuser" => match self.user(arg(2)) {
                Some(u) => (200, u.clone()),
                None => (404, json!("")),
            },
            "getkey2" | "getvisusalt" => (
                200,
                json!({ "key": "00".repeat(32), "salt": SALT, "hashAlg": "SHA256" }),
            ),
            "addoredituser" => {
                let mut json: Value = serde_json::from_str(arg(2)).unwrap();
                if let Some(groups) = json["usergroups"].as_array().cloned() {
                    json["usergroups"] = groups
                        .iter()
                        .map(|g| self.group_ref(g.as_str().unwrap()))
                        .collect();
                }
                let name = json["name"].as_str().unwrap().replace(':', "_");
                json["name"] = json!(name);
                if json.get("uuid").is_none() {
                    let mut u = user("", NEW, false, &[]);
                    u["scorePWD"] = json!(-1);
                    self.users.push(u);
                    json["uuid"] = json!(NEW);
                }
                let uuid = json["uuid"].as_str().unwrap().to_string();
                let Some(u) = self.user(&uuid) else {
                    return (500, json!("user not found"));
                };
                for (k, v) in json.as_object().unwrap() {
                    u[k] = v.clone();
                }
                (200, u.clone())
            }
            "deleteuser" => {
                self.users.retain(|u| u["uuid"] != arg(2));
                (200, json!(""))
            }
            "assignusertogroup" => {
                let g = self.group_ref(arg(3));
                let u = self.user(arg(2)).unwrap();
                u["usergroups"].as_array_mut().unwrap().push(g);
                (200, json!(""))
            }
            "removeuserfromgroup" => {
                let u = self.user(arg(2)).unwrap();
                let groups = u["usergroups"].as_array_mut().unwrap();
                groups.retain(|g| g["uuid"] != arg(3));
                (200, json!(""))
            }
            "updateuserpwdh" | "updateuservisupwdh" => {
                let key = match arg(1) {
                    "updateuserpwdh" => ["pwd", "scorePWD"],
                    _ => ["visu", "scoreVisuPWD"],
                };
                let u = self.user(arg(2)).unwrap();
                u[key[1]] = json!(-2);
                (200, json!(""))
            }
            _ => (404, json!("")),
        }
    }
}

fn serve(state: &Mutex<State>, stream: TcpStream) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let path = percent_decode(line.split(' ').nth(1).unwrap());
    while reader.read_line(&mut line).unwrap_or(0) > 2 {}

    let mut state = state.lock().unwrap();
    state.log.push(path.clone());
    let cmd = path.split('/').nth(3).unwrap_or_default().to_string();
    let fault = state.faults.get(&cmd).cloned();
    let (code, value) = match &fault {
        Some(Fault::Refuse(code, value)) => (*code, value.clone()),
        Some(Fault::Ignore) => (200, json!("")),
        Some(Fault::EmptyAnswer) => (state.answer(&path).0, json!("")),
        _ => state.answer(&path),
    };
    match fault {
        Some(Fault::LoseAnswer) => return,
        Some(Fault::DropTags) => state
            .users
            .iter_mut()
            .for_each(|u| u["nfcTags"] = json!([])),
        _ => {}
    }
    let value = match value {
        Value::String(s) => s,
        v => v.to_string(),
    };
    // it echoes the path, as a Miniserver does
    let control = path.trim_start_matches("/j");
    let body = json!({ "LL": { "control": control, "value": value, "Code": code.to_string() } })
        .to_string();
    let _ = write!(
        reader.get_mut(),
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{}",
        body.len(),
        body
    );
}

/// boss is the only administrator and the user loxli connects as. alice has a
/// tag, two codes and a group.
fn fake() -> Fake {
    let group = |name: &str, uuid: &str, typ: i64, rights: i64| json!({ "name": name, "uuid": uuid, "type": typ, "userRights": rights });
    let mut alice = user("alice", ALICE, false, &[("Family", FAMILY)]);
    alice["nfcTags"] = json!([{ "name": "alice phone", "id": "01 02 03 04" }]);
    alice["keycodes"] = json!([{ "code": "AB".repeat(20) }, { "code": "CD".repeat(20) }]);
    let state = Arc::new(Mutex::new(State {
        users: vec![
            user("boss", BOSS, true, &[("Full Access", FULL)]),
            alice,
            user("bob", BOB, false, &[]),
        ],
        groups: vec![
            group("Full Access", FULL, 4, 0xffff_ffff),
            group("Family", FAMILY, 0, 1),
            group("Staff Office", STAFF, 0, 0x101),
            group("All Users", ALL, 2, 0),
            group("Installers", CONFIG, 0, 0x4),
        ],
        ..State::default()
    }));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let shared = state.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            serve(&shared, stream);
        }
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("config.yaml"),
        format!("host: http://127.0.0.1:{port}\nuser: boss\npass: test\n"),
    )
    .unwrap();
    Fake { state, dir }
}

struct Run {
    ok: bool,
    stdout: String,
    stderr: String,
}

impl Run {
    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|e| panic!("{e}: {}", self.all()))
    }

    fn all(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

impl Fake {
    fn run_with(&self, args: &[&str], stdin: &str) -> Run {
        let out = Command::cargo_bin("loxli")
            .unwrap()
            .env("LOX_CONFIG", self.dir.path().join("config.yaml"))
            .env("HOME", self.dir.path())
            .env("TZ", "UTC")
            .current_dir(self.dir.path())
            .args(args)
            .write_stdin(stdin)
            .output()
            .unwrap();
        Run {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn run(&self, args: &[&str]) -> Run {
        self.run_with(args, "")
    }

    /// Run a command that has to work, with `-o json`.
    fn done(&self, args: &[&str]) -> Value {
        let run = self.run(&[&["-o", "json"], args].concat());
        assert!(run.ok, "{args:?}: {}", run.all());
        run.json()
    }

    /// Run a command that has to fail without a change being sent, and return
    /// the message.
    fn refused(&self, args: &[&str], error: &str) -> String {
        let run = self.run(&[&["-o", "json"], args].concat());
        assert!(!run.ok, "{args:?}: {}", run.all());
        let v = run.json();
        assert_eq!(v["error"], error, "{args:?}: {v}");
        assert_eq!(self.changes(), Vec::<String>::new(), "{args:?}");
        v["message"].as_str().unwrap().to_string()
    }

    fn fault(&self, cmd: &str, fault: Fault) {
        let mut state = self.state.lock().unwrap();
        state.faults.insert(cmd.into(), fault);
    }

    /// The requests that change something.
    fn changes(&self) -> Vec<String> {
        let state = self.state.lock().unwrap();
        let reads = |p: &&String| !p.contains("/get");
        state.log.iter().filter(reads).cloned().collect()
    }

    fn user(&self, uuid: &str) -> Value {
        let mut state = self.state.lock().unwrap();
        state.user(uuid).cloned().unwrap_or_default()
    }

    fn set(&self, uuid: &str, key: &str, value: Value) {
        self.state.lock().unwrap().user(uuid).unwrap()[key] = value;
    }
}

/// The JSON of the one `addoredituser` that was sent.
fn sent_user(fake: &Fake) -> Value {
    let changes = fake.changes();
    assert_eq!(changes.len(), 1, "{changes:?}");
    let json = changes[0]
        .strip_prefix("/jdev/sps/addoredituser/")
        .unwrap_or_else(|| panic!("{changes:?}"));
    serde_json::from_str(json).unwrap()
}

fn warnings(v: &Value) -> String {
    v["warnings"].to_string()
}

// ── add ───────────────────────────────────────────────────────────────────────

#[test]
fn add_creates_a_user_with_groups_and_validity_in_one_request() {
    let fake = fake();
    let v = fake.done(&[
        "user",
        "add",
        "cleo",
        "--group",
        "family",
        "-g",
        "staff",
        "--from",
        "2030-01-02",
        "--until",
        "2030-01-03",
        "--yes",
    ]);
    // 2030-01-02 00:00:00 and 2030-01-03 23:59:59 in seconds since 2009
    assert_eq!(
        sent_user(&fake),
        json!({
            "name": "cleo", "userState": 4, "validFrom": 662_774_400, "validUntil": 662_947_199,
            "expirationAction": 0, "usergroups": [FAMILY, STAFF],
        })
    );
    assert_eq!(v["user_uuid"], NEW);
    assert_eq!(v["groups"][1]["name"], "Staff Office");
    assert!(warnings(&v).contains("no password yet"), "{v}");
    // this group can manage users, which is worth a word
    assert!(warnings(&v).contains("delete other users"), "{v}");
    assert!(v.get("grants_admin").is_none(), "{v}");
}

#[test]
fn add_says_when_the_miniserver_changed_the_name() {
    let fake = fake();
    let run = fake.run(&["user", "add", "cleo:x", "--disabled", "--yes"]);
    assert!(run.ok, "{}", run.all());
    assert!(run.stdout.contains("Created the user cleo_x (disabled)"));
    assert!(run.stderr.contains("'cleo:x' as 'cleo_x'"), "{}", run.all());
    assert_eq!(sent_user(&fake)["userState"], 1);
}

#[test]
fn add_finds_the_new_user_when_the_answer_does_not_name_them() {
    let fake = fake();
    fake.fault("addoredituser", Fault::EmptyAnswer);
    let v = fake.done(&["user", "add", "cleo", "--yes"]);
    assert_eq!(v["user_uuid"], NEW);
}

#[test]
fn a_lost_answer_is_not_called_a_failure() {
    let fake = fake();
    fake.fault("addoredituser", Fault::LoseAnswer);
    let run = fake.run(&["user", "add", "cleo", "--yes"]);
    assert!(!run.ok);
    assert!(run.stderr.contains("it may be done"), "{}", run.all());
    assert_eq!(fake.changes().len(), 1, "sent once, never repeated");
}

#[test]
fn add_refuses_what_cannot_work() {
    let fake = fake();
    let e = fake.refused(&["user", "add", "Alice", "--yes"], "error");
    assert!(e.contains("already"), "{e}");
    fake.refused(&["user", "add", "a/b", "--yes"], "error");
    fake.refused(&["user", "add", " ", "--yes"], "error");
    fake.refused(
        &["user", "add", "cleo", "-g", "nobody", "--yes"],
        "group_not_found",
    );
    fake.refused(
        &["user", "add", "cleo", "-g", "a", "--yes"],
        "ambiguous_group",
    );
    let e = fake.refused(
        &["user", "add", "cleo", "-g", "All Users", "--yes"],
        "error",
    );
    assert!(e.contains("built-in"), "{e}");
    let e = fake.refused(
        &[
            "user",
            "add",
            "cleo",
            "--from",
            "2030-02-01",
            "--until",
            "2030-01-01",
            "--yes",
        ],
        "error",
    );
    assert!(e.contains("before it begins"), "{e}");
    fake.refused(&["user", "add", "cleo"], "confirmation_required");
}

#[test]
fn a_group_that_makes_an_administrator_is_named_as_such() {
    let fake = fake();
    for args in [
        &["--dry-run", "user", "add", "cleo", "-g", "Full Access"][..],
        &["--dry-run", "user", "group", "add", "alice", "Full Access"],
        // no full access, but the right to log in with Loxone Config
        &["--dry-run", "user", "group", "add", "alice", "Installers"],
    ] {
        let run = fake.run(args);
        assert!(run.ok, "{}", run.all());
        assert!(run.stdout.contains("an ADMINISTRATOR"), "{}", run.all());
        let v = fake.done(args);
        assert_eq!(v["grants_admin"], true, "{v}");
    }
    let run = fake.run(&["--dry-run", "user", "group", "add", "bob", "Family"]);
    assert!(!run.stdout.contains("ADMINISTRATOR"), "{}", run.all());
    assert!(fake.changes().is_empty());
    // with --yes nobody reads the question, so the result says it
    let run = fake.run(&["user", "group", "add", "bob", "Full Access", "--yes"]);
    assert!(run.stdout.contains("bob is an administrator now"));
}

// ── edit ──────────────────────────────────────────────────────────────────────

#[test]
fn edit_sends_only_what_changes_and_never_the_groups() {
    let fake = fake();
    fake.done(&["user", "edit", "alice", "--name", "alicia", "--yes"]);
    assert_eq!(sent_user(&fake), json!({ "uuid": ALICE, "name": "alicia" }));
    assert_eq!(fake.user(ALICE)["usergroups"][0]["uuid"], FAMILY);
}

#[test]
fn edit_changes_one_end_of_a_validity_and_keeps_the_other() {
    let fake = fake();
    fake.set(ALICE, "userState", json!(4));
    fake.set(ALICE, "validFrom", json!(662_774_400));
    fake.set(ALICE, "validUntil", json!(662_947_199));
    fake.set(ALICE, "expirationAction", json!(1));
    let v = fake.done(&[
        "user",
        "edit",
        "alice",
        "--until",
        "2030-02-01 18:30",
        "--yes",
    ]);
    // the user is deleted at the end, as somebody chose before
    assert_eq!(
        sent_user(&fake),
        json!({
            "uuid": ALICE, "name": "alice", "userState": 4, "validFrom": 662_774_400,
            "validUntil": 665_433_000, "expirationAction": 1,
        })
    );
    assert!(warnings(&v).contains("deletes alice"), "{v}");
}

#[test]
fn edit_enables_disables_and_clears() {
    let fake = fake();
    fake.done(&["user", "edit", "alice", "--disable", "--yes"]);
    assert_eq!(fake.user(ALICE)["userState"], 1);
    fake.done(&["user", "edit", "alice", "--enable", "--yes"]);
    assert_eq!(fake.user(ALICE)["userState"], 0);
    fake.done(&["user", "edit", "alice", "--until", "2030-01-03", "--yes"]);
    assert_eq!(fake.user(ALICE)["userState"], 2);
    fake.done(&["user", "edit", "alice", "--clear-validity", "--yes"]);
    assert_eq!(fake.user(ALICE)["userState"], 0);
}

#[test]
fn edit_refuses_a_change_without_effect_or_with_a_surprise() {
    let fake = fake();
    let e = fake.refused(&["user", "edit", "alice", "--enable", "--yes"], "error");
    assert!(e.contains("nothing to change"), "{e}");
    let e = fake.refused(
        &["user", "edit", "alice", "--name", "bob", "--yes"],
        "error",
    );
    assert!(e.contains("already"), "{e}");
    fake.set(ALICE, "userState", json!(1));
    let e = fake.refused(
        &["user", "edit", "alice", "--until", "2030-01-03", "--yes"],
        "error",
    );
    assert!(e.contains("--enable"), "{e}");
    // clap: at least one change
    assert!(!fake.run(&["user", "edit", "alice", "--yes"]).ok);
}

#[test]
fn an_edit_that_damages_something_else_is_reported() {
    let fake = fake();
    fake.fault("addoredituser", Fault::DropTags);
    let run = fake.run(&[
        "-o", "json", "user", "edit", "alice", "--name", "alicia", "--yes",
    ]);
    assert!(!run.ok);
    let v = run.json();
    assert_eq!(v["error"], "change_not_verified", "{v}");
    let message = v["message"].as_str().unwrap();
    assert!(message.contains("also changed: nfcTags"), "{message}");
    assert!(!message.contains("alice phone"), "{message}");
}

// ── rm ────────────────────────────────────────────────────────────────────────

#[test]
fn rm_names_what_is_lost_and_checks_that_the_user_is_gone() {
    let fake = fake();
    let run = fake.run(&["--dry-run", "user", "rm", "alice"]);
    for lost in ["alice phone", "access codes: 2", "membership in Family"] {
        assert!(run.stdout.contains(lost), "{lost}: {}", run.all());
    }
    assert!(fake.changes().is_empty());
    fake.done(&["user", "rm", "alice", "--yes"]);
    assert_eq!(fake.changes(), [format!("/jdev/sps/deleteuser/{ALICE}")]);
    assert_eq!(fake.user(ALICE), Value::Null);
}

#[test]
fn rm_wants_the_full_name() {
    let fake = fake();
    let e = fake.refused(&["user", "rm", "ali", "--yes"], "error");
    assert!(e.contains("full name"), "{e}");
    fake.refused(&["user", "rm", "nobody", "--yes"], "user_not_found");
    fake.refused(&["user", "rm", "alice"], "confirmation_required");
}

#[test]
fn a_change_the_miniserver_ignored_is_not_a_success() {
    for (cmd, args) in [
        ("deleteuser", &["user", "rm", "alice", "--yes"][..]),
        ("addoredituser", &["user", "add", "cleo", "--yes"]),
        (
            "addoredituser",
            &["user", "edit", "bob", "--disable", "--yes"],
        ),
        (
            "addoredituser",
            &["user", "edit", "bob", "--name", "rob", "--yes"],
        ),
        (
            "assignusertogroup",
            &["user", "group", "add", "bob", "Family", "--yes"],
        ),
        (
            "removeuserfromgroup",
            &["user", "group", "rm", "alice", "Family", "--yes"],
        ),
    ] {
        let fake = fake();
        fake.fault(cmd, Fault::Ignore);
        let run = fake.run(&[&["-o", "json"], args].concat());
        assert!(!run.ok, "{args:?}: {}", run.all());
        let v = run.json();
        assert_eq!(v["error"], "change_not_verified", "{args:?}: {v}");
        assert_eq!(fake.changes().len(), 1, "sent once: {args:?}");
    }
}

// ── Locking out ───────────────────────────────────────────────────────────────

#[test]
fn loxlis_own_user_keeps_its_access() {
    let fake = fake();
    // a second administrator, so that only the own user is the reason
    fake.set(BOB, "isAdmin", json!(true));
    for args in [
        &["user", "rm", "boss", "--yes"][..],
        &["user", "edit", "boss", "--disable", "--yes"],
        &["user", "edit", "boss", "--until", "2030-01-01", "--yes"],
        &["user", "edit", "boss", "--name", "chief", "--yes"],
        &["user", "group", "rm", "boss", "Full Access", "--yes"],
        &["user", "password", "set", "boss", "--yes"],
    ] {
        let e = fake.refused(args, "would_lock_out");
        assert!(e.contains("connects as boss"), "{args:?}: {e}");
    }
    // a group without rights is no loss
    fake.done(&["user", "group", "add", "boss", "Family", "--yes"]);
    fake.done(&["user", "group", "rm", "boss", "Family", "--yes"]);
}

#[test]
fn the_last_administrator_stays() {
    let fake = fake();
    // loxli connects as a user manager; boss is the only administrator who
    // counts, because bob is one but disabled
    let config = fake.dir.path().join("config.yaml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replace("user: boss", "user: alice")).unwrap();
    fake.set(BOB, "isAdmin", json!(true));
    fake.set(BOB, "userState", json!(1));
    for args in [
        &["user", "rm", "boss", "--yes"][..],
        &["user", "edit", "boss", "--disable", "--yes"],
        &["user", "edit", "boss", "--until", "2030-01-01", "--yes"],
        &["user", "group", "rm", "boss", "Full Access", "--yes"],
    ] {
        let e = fake.refused(args, "would_lock_out");
        assert!(e.contains("last administrator"), "{args:?}: {e}");
    }
    fake.set(BOB, "userState", json!(0));
    fake.done(&["user", "rm", "boss", "--yes"]);
}

#[test]
fn an_unknown_connection_user_changes_nothing_dangerous() {
    let fake = fake();
    fake.set(BOSS, "name", json!("chief"));
    let e = fake.refused(&["user", "rm", "alice", "--yes"], "would_lock_out");
    assert!(e.contains("not in the Miniserver's user list"), "{e}");
}

// ── Refusals of the Miniserver ────────────────────────────────────────────────

#[test]
fn a_refusal_keeps_its_code_and_text() {
    let fake = fake();
    let rm = &["-o", "json", "user", "rm", "alice", "--yes"];
    let last = json!("delete of last admin not allowed");
    fake.fault("deleteuser", Fault::Refuse(403, last));
    let v = fake.run(rm).json();
    assert_eq!(v["error"], "forbidden", "{v}");
    let message = v["message"].as_str().unwrap();
    assert!(message.contains("delete of last admin"), "{message}");
    assert!(message.contains("right to manage users"), "{message}");

    // the document shows failures with a code 200 too
    for key in ["error", "errortext"] {
        fake.fault("deleteuser", Fault::Refuse(200, json!({ key: "no way" })));
        let run = fake.run(rm);
        assert!(!run.ok, "{}", run.all());
        assert!(run.stdout.contains("no way"), "{}", run.all());
    }
}

// ── Passwords ─────────────────────────────────────────────────────────────────

/// Neither the password nor its hash may show up anywhere.
fn assert_secret(run: &Run) {
    let all = run.all();
    assert!(!all.contains(PASSWORD), "{all}");
    assert!(!all.to_uppercase().contains(HASH), "{all}");
}

#[test]
fn a_password_goes_out_as_a_hash_that_no_log_shows() {
    for (cmd, request, salt) in [
        ("password", "updateuserpwdh", "getkey2"),
        ("visu-password", "updateuservisupwdh", "getvisusalt"),
    ] {
        let fake = fake();
        let args = ["-vv", "user", cmd, "set", "bob", "--yes"];
        let run = fake.run_with(&args, &format!("{PASSWORD}\r\n"));
        assert!(run.ok, "{}", run.all());
        assert_eq!(
            fake.changes(),
            [format!("/jdev/sps/{request}/{BOB}/{HASH}")]
        );
        let log = fake.state.lock().unwrap().log.join("\n");
        assert!(log.contains(&format!("/jdev/sys/{salt}/bob")), "{log}");
        assert!(run.stderr.contains(request), "-vv logs the call");
        assert!(run.stderr.contains("log in with it"), "{}", run.all());
        assert_secret(&run);
        // the read-back does not show access code hashes either
        let run = fake.run(&["-vv", "user", "show", "alice"]);
        assert!(!run.all().contains(&"AB".repeat(20)), "{}", run.all());
    }
}

#[test]
fn a_failed_password_change_does_not_show_it() {
    for fault in [
        Fault::Refuse(403, json!("")),
        Fault::Refuse(504, json!("")),
        Fault::Refuse(500, json!(format!("bad value {HASH}"))),
        Fault::LoseAnswer,
    ] {
        let fake = fake();
        fake.fault("updateuserpwdh", fault);
        for format in ["table", "json"] {
            let args = [
                "-vv", "-o", format, "user", "password", "set", "bob", "--yes",
            ];
            let run = fake.run_with(&args, PASSWORD);
            assert!(!run.ok, "{}", run.all());
            assert_secret(&run);
        }
        assert_eq!(fake.changes().len(), 2, "once per run");
    }
}

#[test]
fn a_password_dry_run_neither_asks_nor_sends() {
    let fake = fake();
    let v = fake.done(&["--dry-run", "user", "password", "set", "bob"]);
    assert_eq!(v["dry_run"], true);
    assert_eq!(
        v["requests"],
        json!([
            "GET /jdev/sys/getkey2/bob",
            format!("GET /jdev/sps/updateuserpwdh/{BOB}/****")
        ])
    );
    assert!(fake.changes().is_empty());
}

#[test]
fn a_password_needs_yes_and_content() {
    let fake = fake();
    let run = fake.run_with(
        &["-o", "json", "user", "password", "set", "bob"],
        &format!("{PASSWORD}\n"),
    );
    assert_eq!(run.json()["error"], "confirmation_required");
    let run = fake.run_with(&["user", "password", "set", "bob", "--yes"], "\n");
    assert!(run.stderr.contains("the password is empty"));
    // there is no argument for it
    assert!(!fake.run(&["user", "password", "set", "bob", "secret"]).ok);
    assert!(fake.changes().is_empty());
}

/// `loxli user password set bob` on a terminal, answering its prompts in turn.
/// Returns what the terminal showed.
#[cfg(unix)]
fn on_a_terminal(fake: &Fake, answers: &[(&str, &str)]) -> String {
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};
    use std::io::Read;

    let pty = native_pty_system().openpty(PtySize::default()).unwrap();
    let mut cmd = CommandBuilder::new(assert_cmd::cargo::cargo_bin("loxli"));
    cmd.args(["user", "password", "set", "bob"]);
    cmd.env("LOX_CONFIG", fake.dir.path().join("config.yaml"));
    cmd.env("HOME", fake.dir.path());
    cmd.cwd(fake.dir.path());
    let mut child = pty.slave.spawn_command(cmd).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    let mut writer = pty.master.take_writer().unwrap();
    let mut shown = Vec::new();
    let mut answers = answers.iter();
    let mut next = answers.next();
    let mut from = 0;
    let mut buf = [0u8; 256];
    // the read fails once the child has closed the terminal
    while let Ok(n @ 1..) = reader.read(&mut buf) {
        shown.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&shown[from..]).into_owned();
        if let Some((prompt, answer)) = next
            && text.contains(prompt)
        {
            from = shown.len();
            // the prompt shows up just before the terminal stops echoing (ECHO, 8)
            let echoes = || pty.master.get_termios().unwrap().local_flags.bits() & 8 != 0;
            let start = std::time::Instant::now();
            while prompt.contains("password") && echoes() {
                assert!(start.elapsed().as_secs() < 5, "'{prompt}' echoes");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            writeln!(writer, "{answer}").unwrap();
            next = answers.next();
        }
    }
    child.wait().unwrap();
    assert!(next.is_none(), "never asked: {next:?}");
    String::from_utf8_lossy(&shown).into_owned()
}

#[cfg(unix)]
#[test]
fn the_prompt_hides_the_password_and_asks_twice() {
    let fake = fake();
    let shown = on_a_terminal(
        &fake,
        &[
            ("New password:", PASSWORD),
            ("Repeat the password:", "wrong"),
        ],
    );
    assert!(shown.contains("the two entries differ"), "{shown}");
    assert!(fake.changes().is_empty());

    let twice = [
        ("New password:", PASSWORD),
        ("Repeat the password:", PASSWORD),
    ];
    let shown = on_a_terminal(&fake, &[&twice[..], &[("[y/N]", "n")]].concat());
    assert!(shown.contains("nothing was changed"), "{shown}");
    assert!(fake.changes().is_empty());

    let shown = on_a_terminal(&fake, &[&twice[..], &[("[y/N]", "y")]].concat());
    assert!(shown.contains("Set a new password for bob"), "{shown}");
    assert!(!shown.contains(PASSWORD), "{shown}");
    assert_eq!(fake.changes().len(), 1);
}
