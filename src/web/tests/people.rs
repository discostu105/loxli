//! A house with users, and the user management of its Miniserver. It keeps
//! what it changes as custom changes, so that the program can take it over.

use futures_util::future::BoxFuture;
use loxone_client::stream::Incoming;
use tokio::sync::mpsc;

use super::*;
use crate::nfc_learn::LearnIo;
use crate::nfc_learn::tests::{reply, text_state};

/// loxli connects as this one.
pub const BOSS: &str = "5a5e0000-0001-1a2b-ffffed57184a04d2";
pub const ALICE: &str = "5a5e0000-0002-1a2b-ffffed57184a04d2";
pub const BOB: &str = "5a5e0000-0003-1a2b-ffffed57184a04d2";
pub const NEW: &str = "5a5e0000-0009-1a2b-ffffed57184a04d2";
/// "Benutzer"
pub const RESIDENTS: &str = "15ea0aa5-0112-3b9f-ffffed57184a04d2";
/// "Vollzugriff"
pub const FULL: &str = "15ea0aa5-0112-3ba3-ffffed57184a04d2";
pub const NOBODY: &str = "15ea0aa5-0112-3ba1-ffffed57184a04d2";
pub const TOUCH: &str = "5a5e0000-0020-1a2b-ffffed57184a04d2";
const TOUCH_RESULT: &str = "5a5e0000-0021-1a2b-ffffed57184a04d2";
pub const TAG: &str = "04 A1 B2 C3 D4 E5 F6";

/// Names alice, and a group of the program.
const RIGHTS: &str = "
permissions familie
\tuser \"alice\"
\tuser \"bob\": internal # at home
\tgroup \"Benutzer\"
end

licht.permissions = familie
";

#[derive(Default)]
pub struct People {
    /// As `getuser` has them
    pub users: Mutex<Vec<Value>>,
    /// The commands that change something
    pub sent: Mutex<Vec<String>>,
    /// The codes for commands it refuses
    pub refuse: Mutex<HashMap<String, u16>>,
    /// What the Code Touch reads: how long it takes, and the result
    pub touch: Mutex<Option<(Duration, Value)>>,
}

fn user(uuid: &str, name: &str, admin: bool, groups: &[&str]) -> Value {
    json!({
        "name": name, "desc": "", "uuid": uuid, "userid": "", "isAdmin": admin,
        "changePassword": true, "userState": 0, "nfcTags": [], "keycodes": [],
        "usergroups": groups.iter().map(|g| group_ref(g)).collect::<Vec<_>>(),
        "scorePWD": 2, "scoreVisuPWD": -2, "lastEdit": 1,
    })
}

const GROUPS: [(&str, &str, i64, i64); 3] = [
    (RESIDENTS, "Benutzer", 0, 129),
    (NOBODY, "Niemand", 3, 0),
    (FULL, "Vollzugriff", 4, 0xffff_ffff),
];

fn group_ref(uuid: &str) -> Value {
    let (_, name, ..) = GROUPS.iter().find(|g| g.0 == uuid).unwrap();
    json!({"name": name, "uuid": uuid})
}

/// Set an attribute of the first tag.
fn with(xml: &str, attr: &str, value: &str) -> String {
    let end = xml.find('>').unwrap();
    let key = format!(" {attr}=\"");
    match xml[..end].find(&key) {
        Some(at) => {
            let from = at + key.len();
            let to = from + xml[from..].find('"').unwrap();
            format!("{}{value}{}", &xml[..from], &xml[to..])
        }
        None => format!("<C{key}{value}\"{}", &xml["<C".len()..]),
    }
}

/// The element of an object in the program.
fn element(xml: &str, uuid: &str) -> Option<String> {
    let start = xml[..xml.find(&format!(" U=\"{uuid}\""))?].rfind("<C ")?;
    let tag = start + xml[start..].find('>')? + 1;
    if xml[..tag].ends_with("/>") {
        return Some(xml[start..tag].into());
    }
    Some(xml[start..tag + xml[tag..].find("</C>")? + 4].into())
}

/// A user as the program or a custom change has them.
fn user_xml(old: Option<String>, u: &Value, wf: i64) -> String {
    let new = "<C Type=\"User\" V=\"178\" UsR=\"32\"><HP H=\"\" Sc=\"-1\" S=\"\"/></C>";
    let tags = u["nfcTags"].as_array().unwrap();
    let names: Vec<&str> = tags.iter().map(|t| t["name"].as_str().unwrap()).collect();
    let codes = u["keycodes"].as_array().unwrap().len();
    let hash = "ab".repeat(32);
    let mut xml = old.unwrap_or(new.into());
    if u["scorePWD"] != -1 {
        xml = xml.replace(
            "<HP H=\"\" Sc=\"-1\" S=\"\"/>",
            "<HP H=\"aa\" Sc=\"3\" S=\"bb\" Alg=\"1\"/>",
        );
    }
    for (attr, value) in [
        ("U", u["uuid"].as_str().unwrap().to_string()),
        ("Title", u["name"].as_str().unwrap().to_string()),
        ("WF", wf.to_string()),
        ("NFCArr", hash.repeat(tags.len())),
        ("NFCNArr", names.join(",")),
        ("CodeArr", hash.repeat(codes)),
        ("LastEdit", u["lastEdit"].to_string()),
    ] {
        xml = with(&xml, attr, &value);
    }
    xml
}

/// The program with its users.
fn add(xml: String) -> String {
    let all = [
        user(BOSS, "u", true, &[FULL]),
        user(ALICE, "alice", false, &[RESIDENTS]),
        user(BOB, "bob", false, &[]),
    ];
    let caption = xml.find("<C Type=\"UserCaption\"").unwrap();
    let at = caption + xml[caption..].find('>').unwrap() + 1;
    let users: String = all.iter().map(|u| user_xml(None, u, 16384)).collect();
    let mut xml = format!("{}{users}{}", &xml[..at], &xml[at..]);
    for (group, member) in [(FULL, BOSS), (RESIDENTS, ALICE)] {
        let old = element(&xml, group).unwrap();
        xml = xml.replace(&old, &with(&old, "User", member));
    }
    xml
}

/// A house with users that its source names.
pub async fn house(listen: &str, slow: Duration, full: bool) -> House {
    let dir = tempfile::tempdir().unwrap();
    let source = format!("{SOURCE}{RIGHTS}");
    let file = project_of(dir.path(), "licht.loxl", &source, add);
    let root = file.parent().unwrap();
    let mut structure = structure();
    structure["controls"][TOUCH] = json!({
        "name": "Haustür", "type": "NfcCodeTouch", "room": "r1",
        "states": {"nfcLearnResult": TOUCH_RESULT},
    });
    let h = if full {
        let uuids = extend(root);
        shown_at_with(listen, slow, dir, file, uuids, None, structure).await
    } else {
        // the program has what the source says
        let ws = Workspace::open(&file, &Draft::default()).unwrap();
        let c = ws.compile().unwrap();
        std::fs::write(root.join("base.Loxone"), c.doc.to_bytes()).unwrap();
        c.lock.save(&ws.project.lock).unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "Rights"]);
        house_at(listen, slow, dir, file, Some(structure), None).await
    };
    *h.ms.people.users.lock().unwrap() = vec![
        user(BOSS, "u", true, &[FULL]),
        user(ALICE, "alice", false, &[RESIDENTS]),
        user(BOB, "bob", false, &[]),
    ];
    h.ms.tell_users();
    h
}

fn percent_decode(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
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

impl Fake {
    /// The list a save compares the program with.
    fn tell_users(&self) {
        let users = self.people.users.lock().unwrap();
        *self.users.lock().unwrap() = (users.iter())
            .map(|u| crate::usermgmt::parse_user(u).unwrap())
            .collect();
    }

    /// Keep a custom change, in the place of an older one of the same object.
    fn keep(&self, xml: &str) {
        let (name, data) = custom(xml);
        let mut all = self.custom.lock().unwrap();
        all.retain(|(n, _)| *n != name);
        all.push((name, data));
    }

    /// The answer to a command of the user management.
    pub fn manage_users(&self, path: &str) -> Value {
        let path = percent_decode(path);
        let parts: Vec<&str> = path.trim_start_matches("/jdev/").splitn(4, '/').collect();
        let arg = |i: usize| parts.get(i).copied().unwrap_or_default();
        let (code, value) = self.managed(arg(1), arg(2), arg(3));
        let value = match value {
            Value::String(s) => s,
            v => v.to_string(),
        };
        json!({"LL": {"control": path.trim_start_matches("/j"), "value": value, "Code": code.to_string()}})
    }

    fn managed(&self, cmd: &str, a: &str, b: &str) -> (u16, Value) {
        match cmd {
            "getuserlist2" => {
                let short = |u: &Value| {
                    json!({
                        "name": u["name"], "uuid": u["uuid"],
                        "isAdmin": u["isAdmin"], "userState": u["userState"],
                    })
                };
                let users = self.people.users.lock().unwrap();
                return (200, users.iter().map(short).collect());
            }
            "getgrouplist" => {
                let all = GROUPS.iter().map(|(uuid, name, typ, rights)| {
                    json!({"uuid": uuid, "name": name, "description": "", "type": typ, "userRights": rights})
                });
                return (200, all.collect());
            }
            "getuser" => {
                let users = self.people.users.lock().unwrap();
                return match users.iter().find(|u| u["uuid"] == a) {
                    Some(u) => (200, u.clone()),
                    None => (404, json!("")),
                };
            }
            "getkey2" | "getvisusalt" => {
                return (
                    200,
                    json!({"key": "00".repeat(32), "salt": "73616c7479", "hashAlg": "SHA256"}),
                );
            }
            _ => {}
        }
        // whatever the password was
        let hashed = cmd.ends_with("pwdh");
        let sent = format!("{cmd}/{a}/{}", if hashed { "****" } else { b });
        self.people.sent.lock().unwrap().push(sent);
        if let Some(code) = self.people.refuse.lock().unwrap().get(cmd) {
            return (*code, json!(""));
        }
        let program = {
            let zip = self.zip.lock().unwrap().clone();
            String::from_utf8(archive::extract_and_decompress(&zip).unwrap()).unwrap()
        };
        let mut users = self.people.users.lock().unwrap();
        let edited = 1 + users
            .iter()
            .map(|u| u["lastEdit"].as_i64().unwrap())
            .max()
            .unwrap();
        let mut answer = json!("");
        let mut uuid = a.to_string();
        if cmd == "addoredituser" {
            let mut new: Value = serde_json::from_str(a).unwrap();
            if let Some(groups) = new["usergroups"].as_array().cloned() {
                let all = groups.iter().map(|g| group_ref(g.as_str().unwrap()));
                new["usergroups"] = all.collect();
            }
            if new.get("uuid").is_none() {
                // each its own, the first is NEW
                let uuid = (9..)
                    .map(|n| NEW.replacen("0009", &format!("{n:04x}"), 1))
                    .find(|uuid| users.iter().all(|u| u["uuid"] != *uuid))
                    .unwrap();
                new["uuid"] = json!(uuid);
                let mut u = self::user(&uuid, "", false, &[]);
                u["scorePWD"] = json!(-1);
                users.push(u);
            }
            uuid = new["uuid"].as_str().unwrap().into();
            let u = users.iter_mut().find(|u| u["uuid"] == uuid).unwrap();
            for (k, v) in new.as_object().unwrap() {
                u[k] = v.clone();
            }
            answer = u.clone();
        }
        let Some(at) = users.iter().position(|u| u["uuid"] == uuid) else {
            return (400, json!(""));
        };
        users[at]["lastEdit"] = json!(edited);
        let old = element(&program, &uuid);
        if cmd == "deleteuser" {
            let gone = users.remove(at);
            self.keep(&user_xml(old, &gone, 33_570_816));
        } else {
            let u = &mut users[at];
            match cmd {
                "assignusertogroup" => {
                    u["usergroups"].as_array_mut().unwrap().push(group_ref(b));
                }
                "removeuserfromgroup" => {
                    let groups = u["usergroups"].as_array_mut().unwrap();
                    groups.retain(|g| g["uuid"] != b);
                }
                "updateuserpwdh" => u["scorePWD"] = json!(3),
                "updateuservisupwdh" => u["scoreVisuPWD"] = json!(3),
                "addusernfc" => {
                    let (id, name) = b.split_once('/').unwrap();
                    let tag = json!({"id": id, "name": name});
                    u["nfcTags"].as_array_mut().unwrap().push(tag);
                }
                "removeusernfc" => {
                    u["nfcTags"]
                        .as_array_mut()
                        .unwrap()
                        .retain(|t| t["id"] != b);
                }
                "updateuseraccesscode" if b.is_empty() => u["keycodes"] = json!([]),
                "updateuseraccesscode" => u["keycodes"] = json!([{"code": "AB"}]),
                _ => {}
            }
            self.keep(&user_xml(old, u, 16_793_600));
        }
        let members = |group: &str| {
            let is_in = |u: &&Value| {
                (u["usergroups"].as_array().unwrap().iter()).any(|g| g["uuid"] == group)
            };
            let all = users.iter().filter(is_in);
            all.map(|u| u["uuid"].as_str().unwrap())
                .collect::<Vec<_>>()
                .join(",")
        };
        for (group, ..) in GROUPS {
            let old = element(&program, group).unwrap();
            let new = with(&old, "User", &members(group));
            // also when it is as before again
            let was_kept = (self.custom.lock().unwrap().iter()).any(|(n, _)| n.starts_with(group));
            if new != old || was_kept {
                self.keep(&with(&new, "WF", "16793600"));
            }
        }
        drop(users);
        self.tell_users();
        (200, answer)
    }
}

/// A Code Touch that reads what [`People::touch`] says.
struct Touch {
    ms: Arc<Fake>,
    say: mpsc::UnboundedSender<Incoming>,
    hear: mpsc::UnboundedReceiver<Incoming>,
}

impl LearnIo for Touch {
    fn send<'a>(&'a mut self, cmd: &'a str) -> BoxFuture<'a, Result<()>> {
        self.ms.people.sent.lock().unwrap().push(cmd.into());
        self.say.send(reply(cmd, "200")).unwrap();
        if cmd.ends_with("startlearn")
            && let Some((wait, tag)) = self.ms.people.touch.lock().unwrap().clone()
        {
            let say = self.say.clone();
            tokio::spawn(async move {
                tokio::time::sleep(wait).await;
                say.send(text_state(TOUCH_RESULT, &tag.to_string())).ok();
            });
        }
        Box::pin(async { Ok(()) })
    }

    fn next(&mut self) -> BoxFuture<'_, Result<Option<Incoming>>> {
        Box::pin(async { Ok(self.hear.recv().await) })
    }
}

/// The users' part of the server, with this Miniserver's Code Touch.
pub fn users(ms: Arc<Fake>) -> users::Users {
    let mut users = users::Users::default();
    users.learn = Arc::new(move |_| {
        let (say, hear) = mpsc::unbounded_channel();
        say.send(text_state(TOUCH_RESULT, "")).unwrap();
        let ms = ms.clone();
        Box::pin(async move { Ok(Box::new(Touch { ms, say, hear }) as Box<dyn LearnIo>) })
    });
    users
}

// ── Tests ─────────────────────────────────────────────────────────────────────

pub(super) async fn start() -> House {
    house("127.0.0.1:0", Duration::ZERO, false).await
}

impl House {
    async fn user(&self, uuid: &str) -> Value {
        self.get(&format!("users/{uuid}")).await
    }

    pub(super) async fn change_user(&self, uuid: &str, change: Value) -> (u16, Value) {
        self.send("POST", &format!("users/{uuid}"), Some(change))
            .await
    }

    /// Ask, look at the title of the question, say yes.
    async fn agree(&self, uuid: &str, mut change: Value, title: &str) -> Value {
        let sent = self.sent();
        let (status, v) = self.change_user(uuid, change.clone()).await;
        assert_eq!((status, &v["ask"]["title"]), (200, &json!(title)), "{v}");
        assert_eq!(self.sent(), sent, "asked before");
        change["confirmed"] = json!(true);
        let (status, v) = self.change_user(uuid, change).await;
        assert_eq!(status, 200, "{v}");
        assert_eq!(v["ask"], Value::Null);
        v
    }

    pub(super) fn sent(&self) -> Vec<String> {
        self.ms.people.sent.lock().unwrap().clone()
    }

    /// The changes in the app, once the server has looked by itself.
    async fn app_changes(&self) -> Value {
        for _ in 0..200 {
            let v = self.get("outside").await;
            if v["app"].as_array().is_some_and(|a| !a.is_empty()) {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the server does not look by itself");
    }

    /// Check. The look after the last change can still run.
    async fn looked(&self) -> Value {
        loop {
            match self.send("POST", "outside/check", Some(json!({}))).await {
                (409, _) => tokio::time::sleep(Duration::from_millis(20)).await,
                (_, v) => return v,
            }
        }
    }

    pub(super) async fn take_users(&self) {
        self.app_changes().await;
        let checked = self.looked().await["checked"].clone();
        let body = json!({"checked": checked, "confirmed": true});
        let (status, e) = self.send("POST", "outside/app", Some(body)).await;
        assert_eq!(status, 200, "{e}");
        assert_eq!(self.saved().await["error"], Value::Null);
        assert_eq!(self.check().await["app"], json!([]));
    }
}

#[tokio::test]
async fn shows_the_users_and_their_groups() {
    let h = start().await;
    let v = h.get("users").await;
    assert_eq!(
        v["users"][0],
        json!({"uuid": BOSS, "name": "u", "state": "on", "admin": true, "me": true})
    );
    assert_eq!(v["users"][1]["me"], false);
    // nobody joins the built-in group of nobody
    let groups: Vec<_> = (v["groups"].as_array().unwrap().iter())
        .map(|g| (g["name"].as_str().unwrap(), g["gives"].clone()))
        .collect();
    assert_eq!(
        groups,
        [
            ("Benutzer", json!([])),
            ("Vollzugriff", json!(["everything"]))
        ]
    );

    let v = h.user(ALICE).await;
    assert_eq!(v["groups"][0]["member"], true);
    assert_eq!(v["groups"][1]["member"], false);
    assert_eq!(v["needed"], Value::Null);
    assert_eq!(v["sets"], json!(["familie"]));
    assert_eq!(
        v["readers"],
        json!([{"uuid": TOUCH, "name": "Haustür", "room": "Wohnzimmer"}])
    );
    let v = h.user(BOSS).await;
    assert_eq!((&v["me"], &v["needed"]), (&json!(true), &json!("loxli")));
    assert_eq!(v["groups"][1]["needed"], "loxli");
    assert_eq!(h.status(&format!("users/{NEW}")).await, 404);
}

#[tokio::test]
async fn a_new_user_has_a_password_and_is_taken_over() {
    let h = start().await;
    let mut new = json!({"name": " cleo ", "password": "secret", "groups": [RESIDENTS]});
    for (key, bad, why) in [
        ("name", "", "The user needs a name."),
        ("name", "a/b", "The name cannot contain '/'."),
        ("name", "ALICE", "There is a user alice already."),
        ("password", "", "The user needs a password."),
    ] {
        let mut new = new.clone();
        new[key] = json!(bad);
        let (status, v) = h.send("POST", "users", Some(new)).await;
        assert_eq!((status, &v["error"]), (422, &json!(why)));
    }
    let (_, v) = h.send("POST", "users", Some(new.clone())).await;
    assert_eq!(v["ask"]["title"], "Add cleo to Benutzer?");
    assert!(h.sent().is_empty());
    new["confirmed"] = json!(true);
    let (status, v) = h.send("POST", "users", Some(new)).await;
    assert_eq!((status, &v), (200, &json!({"uuid": NEW, "warnings": []})));
    assert_eq!(h.sent()[1..], [format!("updateuserpwdh/{NEW}/****")]);
    assert_eq!(h.user(NEW).await["no_password"], false);

    let v = h.app_changes().await;
    assert!(v["app"].to_string().contains("User cleo"), "{v}");
    h.take_users().await;
    assert!(h.program().contains("Title=\"cleo\""));
    let group = element(&h.program(), RESIDENTS).unwrap();
    assert!(
        group.contains(&format!("User=\"{ALICE},{NEW}\"")),
        "{group}"
    );
}

#[tokio::test]
async fn a_user_without_the_password_can_get_it_later() {
    let h = start().await;
    let refuse = |code: Option<u16>| {
        let mut all = h.ms.people.refuse.lock().unwrap();
        match code {
            Some(c) => all.insert("updateuserpwdh".into(), c),
            None => all.remove("updateuserpwdh"),
        };
    };
    refuse(Some(500));
    let new = json!({"name": "cleo", "password": "secret"});
    let (status, v) = h.send("POST", "users", Some(new)).await;
    assert_eq!((status, &v["uuid"]), (200, &json!(NEW)));
    let warning = v["warnings"][0].as_str().unwrap();
    assert!(warning.contains("the password is not set"), "{warning}");
    assert!(!warning.contains("secret"));
    assert_eq!(h.user(NEW).await["no_password"], true);
    refuse(None);
    let set = json!({"do": "password", "password": "secret"});
    assert_eq!(h.change_user(NEW, set).await.0, 200);
    assert_eq!(h.user(NEW).await["no_password"], false);
}

#[tokio::test]
async fn the_source_follows_a_new_name() {
    let h = start().await;
    let (status, v) = h
        .change_user(ALICE, json!({"do": "rename", "name": "alicia"}))
        .await;
    assert_eq!((status, &v["warnings"]), (200, &json!([])), "{v}");
    let v = h.app_changes().await;
    let lines = v["app"].to_string();
    assert!(
        lines.contains("~ Their line in \\\"familie\\\" of your source"),
        "{lines}"
    );
    h.take_users().await;
    let source = h.source();
    assert!(
        source.contains("\tuser \"alicia\"\n\tuser \"bob\": internal # at home"),
        "{source}"
    );
    assert!(h.program().contains("Title=\"alicia\""));
    // and the next save works
    h.draft("Buch").await;
    assert_eq!(h.save().await["error"], Value::Null);
}

#[tokio::test]
async fn the_source_and_the_program_let_a_deleted_user_go() {
    let h = start().await;
    let v = h
        .agree(ALICE, json!({"do": "delete"}), "Delete alice?")
        .await;
    assert_eq!(v["warnings"], json!([]));
    assert_eq!(h.status(&format!("users/{ALICE}")).await, 404);
    let v = h.app_changes().await;
    let lines = v["app"].to_string();
    assert!(
        lines.contains("- Their line in \\\"familie\\\" of your source"),
        "{lines}"
    );
    h.take_users().await;
    assert!(!h.source().contains("alice"));
    assert!(h.source().contains("user \"bob\""));
    assert!(!h.program().contains(ALICE));
    h.draft("Buch").await;
    assert_eq!(h.save().await["error"], Value::Null);
}

#[tokio::test]
async fn loxlis_own_user_and_the_last_administrator_stay() {
    let h = start().await;
    for change in [
        json!({"do": "delete"}),
        json!({"do": "rename", "name": "x"}),
        json!({"do": "password", "password": "x"}),
        json!({"do": "access", "on": false}),
        json!({"do": "access", "on": true, "until": "2040-01-01T00:00"}),
        json!({"do": "leave", "group": FULL}),
    ] {
        let mut change = change;
        change["confirmed"] = json!(true);
        let (status, v) = h.change_user(BOSS, change.clone()).await;
        assert_eq!(status, 422, "{change}");
        let e = v["error"].as_str().unwrap();
        assert!(
            e.starts_with("loxli connects to the Miniserver as u"),
            "{e}"
        );
    }
    assert!(h.sent().is_empty());
}

#[tokio::test]
async fn who_gets_in_and_when() {
    let h = start().await;
    h.agree(BOB, json!({"do": "access", "on": false}), "Disable bob?")
        .await;
    assert_eq!(h.user(BOB).await["state"], "off");
    let (_, v) = h
        .change_user(BOB, json!({"do": "access", "on": false}))
        .await;
    assert_eq!(v["error"], "That is how it is already.");

    let times = json!({"do": "access", "on": true, "from": "2039-12-24T18:00", "until": "2040-01-02T12:30"});
    h.agree(BOB, times.clone(), "Let bob in only at this time?")
        .await;
    let v = h.user(BOB).await;
    assert_eq!(v["state"], "limited");
    assert_eq!((&v["from"], &v["until"]), (&times["from"], &times["until"]));
    assert_eq!(v["over"], false);
    let (_, v) = h.change_user(BOB, times).await;
    assert_eq!(v["error"], "That is how it is already.");

    let wrong = json!({"do": "access", "on": true, "from": "2040-01-02T12:30", "until": "2039-12-24T18:00"});
    let (_, v) = h.change_user(BOB, wrong).await;
    assert_eq!(v["error"], "The access would end before it begins.");
    let past = json!({"do": "access", "on": true, "until": "2020-01-01T00:00"});
    let (_, v) = h.change_user(BOB, past).await;
    assert_eq!(v["ask"]["text"][1], OVER_TEXT);
    h.agree(
        BOB,
        json!({"do": "access", "on": true}),
        "Let bob in without a time limit?",
    )
    .await;
    assert_eq!(h.user(BOB).await["state"], "on");
}

const OVER_TEXT: &str = "This time is over already, so they do not get in.";

#[tokio::test]
async fn groups_tags_and_codes() {
    let h = start().await;
    let join = json!({"do": "join", "group": FULL});
    let (_, v) = h.change_user(BOB, join.clone()).await;
    assert!(
        v["ask"]["text"][1]
            .as_str()
            .unwrap()
            .contains("an administrator"),
        "{v}"
    );
    h.agree(BOB, join, "Add bob to Vollzugriff?").await;
    h.agree(
        BOB,
        json!({"do": "leave", "group": FULL}),
        "Take bob out of Vollzugriff?",
    )
    .await;
    let (status, _) = h
        .change_user(BOB, json!({"do": "join", "group": NOBODY}))
        .await;
    assert_eq!(status, 422);

    let tag = json!({"do": "add-tag", "id": TAG, "name": "Schlüssel"});
    h.agree(BOB, tag.clone(), "Give bob the tag Schlüssel?")
        .await;
    let v = h.user(BOB).await;
    assert_eq!(v["tags"], json!([{"name": "Schlüssel", "id": TAG}]));
    let (_, v) = h.change_user(BOB, tag).await;
    assert_eq!(
        v["error"],
        "bob has this tag already. It is called Schlüssel."
    );
    let (_, v) = h
        .change_user(BOB, json!({"do": "add-tag", "id": "xyz", "name": "a"}))
        .await;
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .starts_with("This is not the ID of a tag.")
    );
    h.agree(
        BOB,
        json!({"do": "remove-tag", "id": TAG}),
        "Remove the tag Schlüssel?",
    )
    .await;

    let (_, v) = h
        .change_user(BOB, json!({"do": "set-code", "code": "1"}))
        .await;
    assert_eq!(v["error"], "A code has 2 to 8 digits.");
    h.agree(
        BOB,
        json!({"do": "set-code", "code": "4711"}),
        "Set a new code for bob?",
    )
    .await;
    assert_eq!(h.user(BOB).await["code"], true);
    h.agree(BOB, json!({"do": "remove-code"}), "Remove the code of bob?")
        .await;
    assert_eq!(h.user(BOB).await["code"], false);

    // all is as before, so there is nothing to take over, and a save works
    assert_eq!(h.looked().await["app"], json!([]));
    h.draft("Buch").await;
    assert_eq!(h.save().await["error"], Value::Null);
}

#[tokio::test]
async fn a_refusal_is_told_in_plain_words() {
    let h = start().await;
    let refuse = |cmd: &str, code: u16| {
        let mut all = h.ms.people.refuse.lock().unwrap();
        all.insert(cmd.into(), code);
    };
    refuse("addoredituser", 403);
    refuse("updateuseraccesscode", 409);
    refuse("addusernfc", 500);
    for (change, why) in [
        (
            json!({"do": "rename", "name": "x"}),
            "The Miniserver refused it.",
        ),
        (
            json!({"do": "set-code", "code": "4711", "confirmed": true}),
            "The code is already used",
        ),
        (
            json!({"do": "add-tag", "id": TAG, "name": "Key ring", "confirmed": true}),
            "The Miniserver refused it, with code 500.",
        ),
    ] {
        let (status, v) = h.change_user(BOB, change).await;
        let e = v["error"].as_str().unwrap();
        assert!(status == 422 && e.starts_with(why), "{e}");
        assert!(!e.contains("`") && !e.contains("4711"), "{e}");
    }
}

#[tokio::test]
async fn a_code_touch_reads_a_tag() {
    let h = start().await;
    let read = || async {
        let (status, v) = h.send("POST", "tag", Some(json!({"reader": TOUCH}))).await;
        assert_eq!((status, &v["runs"]), (200, &json!(true)), "{v}");
        for _ in 0..200 {
            let v = h.get("tag").await;
            if v["runs"] == false {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the reading does not end");
    };
    let says = |tag: Value| *h.ms.people.touch.lock().unwrap() = Some((Duration::ZERO, tag));
    says(json!({"id": TAG}));
    let v = read().await;
    assert_eq!(v["tag"], json!({"id": TAG, "taken": null}), "{v}");
    assert!(h.sent()[1].ends_with("nfc/stoplearn"));
    says(json!({"id": TAG, "name": "phone", "userUuid": ALICE}));
    let v = read().await;
    let taken = v["tag"]["taken"].as_str().unwrap();
    assert!(
        taken.starts_with("This tag belongs to alice already."),
        "{taken}"
    );

    // stopped before somebody holds a tag to it
    *h.ms.people.touch.lock().unwrap() = None;
    h.send("POST", "tag", Some(json!({"reader": TOUCH}))).await;
    h.send("DELETE", "tag", None).await;
    for _ in 0..200 {
        if h.get("tag").await["runs"] == false {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let v = h.get("tag").await;
    assert_eq!(
        (&v["runs"], &v["error"]),
        (&json!(false), &Value::Null),
        "{v}"
    );
    assert_eq!(
        h.sent().iter().filter(|c| c.ends_with("stoplearn")).count(),
        3
    );
    let (status, _) = h.send("POST", "tag", Some(json!({"reader": BOB}))).await;
    assert_eq!(status, 422);
}

#[tokio::test]
async fn no_user_changes_while_the_miniserver_is_away() {
    let h = start().await;
    h.hub.set_online(false);
    let (status, v) = h
        .change_user(BOB, json!({"do": "delete", "confirmed": true}))
        .await;
    assert_eq!(status, 422);
    assert!(v["error"].as_str().unwrap().contains("not connected"));
    assert_eq!(h.send("GET", "users", None).await.0, 422);
    assert!(h.sent().is_empty());
}
