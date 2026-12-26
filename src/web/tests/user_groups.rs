//! The groups of users in a draft, and who is in them on the Miniserver.

use super::people::{BOB, FULL, NOBODY, RESIDENTS, start};
use super::*;
use crate::web::groups;

impl House {
    async fn group(&self, uuid: &str) -> Value {
        self.get(&format!("groups/{uuid}")).await
    }

    async fn put_group(&self, uuid: &str, body: Value) -> (u16, Value) {
        self.send("PUT", &format!("groups/{uuid}"), Some(body))
            .await
    }

    /// Save. It asks first, as other rights are nothing to do by accident.
    async fn save_groups(&self) {
        let (status, e) = self.send("POST", "save", None).await;
        assert_eq!(
            (status, &e["error"]),
            (422, &json!("This needs a confirmation."))
        );
        let yes = Some(json!({"confirmed": true}));
        let (status, e) = self.send("POST", "save", yes).await;
        assert_eq!(status, 200, "{e}");
        let s = self.saved().await;
        assert_eq!(s["error"], Value::Null, "{s}");
    }

    async fn new_group(&self, body: Value) -> String {
        let (status, v) = self.send("POST", "groups", Some(body)).await;
        assert_eq!(status, 200, "{v}");
        v["uuid"].as_str().unwrap().into()
    }

    /// The lines of the draft about groups, each with its title.
    async fn group_lines(&self) -> Vec<(String, Value)> {
        let d = self.get("draft").await;
        if d["changes"].is_null() {
            return Vec::new();
        }
        assert_eq!(d["changes"]["other"], json!([]), "{d}");
        (d["changes"]["groups"].as_array().unwrap().iter())
            .map(|g| (g["title"].as_str().unwrap().into(), g["lines"].clone()))
            .collect()
    }
}

/// The group as its form sends it back.
fn form(v: &Value) -> Value {
    json!({
        "name": v["name"], "description": v["description"], "rights": v["rights"],
        "denies": v["denies"], "silent": v["silent"],
    })
}

fn names(v: &Value) -> Vec<&str> {
    let all = v["groups"].as_array().unwrap().iter();
    all.map(|g| g["name"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn shows_what_the_members_of_a_group_may_do() {
    let h = start().await;
    let v = h.get("groups").await;
    assert_eq!(names(&v), ["Benutzer", "Niemand", "Vollzugriff"]);
    assert_eq!(v["rights"].as_array().unwrap().len(), 11);
    assert_eq!(v["fixed"], Value::Null);

    let v = h.group(RESIDENTS).await;
    assert_eq!(v["rights"], json!(["apps", "edit interface"]));
    assert_eq!((&v["denies"], &v["draft"]), (&json!([]), &Value::Null));
    assert_eq!(
        (&v["fixed"], &v["fixed_rights"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(v["delete"]["can"], false, "Loxone Config made it");

    // what every Miniserver has cannot change
    for (uuid, everything) in [(NOBODY, false), (FULL, true)] {
        let v = h.group(uuid).await;
        assert_eq!(
            (&v["built_in"], &v["everything"]),
            (&json!(true), &json!(everything))
        );
        let (status, e) = h
            .put_group(uuid, json!({"name": "Ich", "rights": ["apps"]}))
            .await;
        assert_eq!((status, &e["error"]), (422, &v["fixed"]));
    }
    assert_eq!(h.status(&format!("groups/{BOB}")).await, 422);
}

#[tokio::test]
async fn a_new_group_is_in_the_draft_until_it_is_saved() {
    let h = start().await;
    for (new, why) in [
        (json!({"name": " ", "rights": []}), "It needs a name"),
        (
            json!({"name": "Benutzer", "rights": []}),
            "There is one with this name already",
        ),
        (
            json!({"name": "Kinder", "rights": ["fly"]}),
            "There is no right fly",
        ),
        (
            json!({"name": "Kinder", "rights": ["config"], "denies": ["backup"]}),
            "Members cannot be allowed and forbidden the same: make backups of the Miniserver.",
        ),
    ] {
        let (status, v) = h.send("POST", "groups", Some(new)).await;
        assert_eq!((status, &v["error"]), (422, &json!(why)));
    }

    let kids = h
        .new_group(json!({
            "name": "Kinder", "description": "Die beiden Kleinen", "silent": true,
            "rights": ["scenes", "apps"], "denies": ["own password"],
        }))
        .await;
    let v = h.group(&kids).await;
    assert_eq!(v["draft"], "new");
    assert_eq!(v["rights"], json!(["apps", "scenes"]));
    assert_eq!(v["denies"], json!(["own password"]));
    assert_eq!(
        (&v["description"], &v["silent"]),
        (&json!("Die beiden Kleinen"), &json!(true))
    );
    assert_eq!(v["delete"]["can"], true);
    // the Miniserver does not have it yet
    let members = h.get(&format!("groups/{kids}/members")).await;
    assert_eq!(members, json!({"there": false, "users": []}));
    assert_eq!(
        h.group_lines().await,
        [(
            "Group Kinder".to_string(),
            json!([
                "New. Nobody is in it yet.",
                "Members may: use the app and the website, make automatic rules and scenes",
                "Even when another group lets them, members may not: change their own password",
                "Display name: Die beiden Kleinen",
                "Members get no push messages about the state of the system",
            ])
        )]
    );

    h.save_groups().await;
    let v = h.group(&kids).await;
    assert_eq!((&v["draft"], &v["name"]), (&Value::Null, &json!("Kinder")));

    // and it goes again
    let (status, e) = h.send("DELETE", &format!("blocks/{kids}"), None).await;
    assert_eq!(status, 200, "{e}");
    assert_eq!(
        h.group_lines().await,
        [("Group Kinder".to_string(), json!(["Deleted"]))]
    );
    h.save_groups().await;
    assert_eq!(
        names(&h.get("groups").await),
        ["Benutzer", "Niemand", "Vollzugriff"]
    );
}

#[tokio::test]
async fn a_group_of_loxone_config_gets_other_rights_and_a_name() {
    let h = start().await;
    let mut new = form(&h.group(RESIDENTS).await);
    // nothing changed, nothing in the draft
    assert_eq!(h.put_group(RESIDENTS, new.clone()).await.0, 200);
    assert_eq!(h.group_lines().await, []);

    new["rights"] = json!(["config", "apps"]);
    new["name"] = json!("Familie");
    let (status, e) = h.put_group(RESIDENTS, new.clone()).await;
    assert_eq!(status, 200, "{e}");
    let v = h.group(RESIDENTS).await;
    assert_eq!(v["draft"], "changed");
    assert_eq!(v["rights"], json!(["apps", "config", "update", "backup"]));
    assert_eq!(
        h.group_lines().await,
        [(
            "Group Familie".to_string(),
            json!([
                "Name: Benutzer → Familie",
                "Members may now: change the program, update the Miniserver, make backups of the Miniserver",
                "Members may no longer: change names and icons in the app",
            ])
        )]
    );
    // the set that names it says its new name
    let file = std::fs::read_to_string(h.root.join("pages/licht.loxl")).unwrap();
    assert!(file.contains("group \"Benutzer\""), "not saved yet");
    let d = h.get("draft").await.to_string();
    assert!(d.contains("Familie"), "{d}");

    // the rights as they are now are no change, with or without what
    // "config" brings along
    let before = h.get("draft").await;
    new["rights"] = json!(["apps", "config"]);
    assert_eq!(h.put_group(RESIDENTS, new.clone()).await.0, 200);
    assert_eq!(h.get("draft").await, before);

    h.save_groups().await;
    let file = std::fs::read_to_string(h.root.join("pages/licht.loxl")).unwrap();
    assert!(
        file.contains("group \"Familie\"") && !file.contains("\"Benutzer\"\n"),
        "{file}"
    );
    // back, and there is nothing left of it
    new["rights"] = json!(["apps", "edit interface"]);
    new["name"] = json!("Benutzer");
    assert_eq!(h.put_group(RESIDENTS, new).await.0, 200);
    let v = h.group(RESIDENTS).await;
    assert_eq!(v["rights"], json!(["apps", "edit interface"]));
    h.save_groups().await;
}

#[tokio::test]
async fn only_an_empty_group_can_be_deleted() {
    let h = start().await;
    let kids = h
        .new_group(json!({"name": "Kinder", "rights": ["apps"]}))
        .await;
    // the rights on a block go with it
    let (_, all) = h.send("GET", &format!("settings/{LIGHT}"), None).await;
    let mut own = all["rights"]["own"].clone();
    own.as_array_mut()
        .unwrap()
        .push(json!({"kind": "group", "name": "Kinder", "level": "everywhere"}));
    let (status, e) = h
        .send("PUT", &format!("settings/{LIGHT}/rights"), Some(own))
        .await;
    assert_eq!(status, 200, "{e}");
    h.save_groups().await;

    let v = h.group(&kids).await;
    assert_eq!(v["delete"]["can"], true, "{v}");
    let (status, e) = h.send("DELETE", &format!("blocks/{kids}"), None).await;
    assert_eq!(status, 200, "{e}");
    let d = h.get("draft").await.to_string();
    assert!(d.contains("Deleted"), "{d}");
    h.save_groups().await;
    let (_, all) = h.send("GET", &format!("settings/{LIGHT}"), None).await;
    assert!(!all["rights"].to_string().contains("Kinder"), "{all}");
}

#[tokio::test]
async fn shows_who_is_in_a_group() {
    let h = start().await;
    let v = h.get(&format!("groups/{RESIDENTS}/members")).await;
    let all: Vec<_> = (v["users"].as_array().unwrap().iter())
        .map(|u| {
            (
                u["name"].as_str().unwrap(),
                u["member"] == true,
                u["needed"].clone(),
            )
        })
        .collect();
    assert_eq!(
        all,
        [
            ("u", false, Value::Null),
            ("alice", true, Value::Null),
            ("bob", false, Value::Null)
        ]
    );
    let v = h.get(&format!("groups/{FULL}/members")).await;
    assert_eq!(v["users"][0]["needed"], "loxli");
    // nobody joins Nobody
    let v = h.get(&format!("groups/{NOBODY}/members")).await;
    assert_eq!(v, json!({"there": false, "users": []}));
}

/// The rest of the server only knows the draft, so it could take the last
/// right away from the user it works with.
#[tokio::test]
async fn loxli_does_not_lock_itself_out() {
    let h = start().await;
    let file = h.root.join("lox.toml");
    let mut ws = Workspace::open(&file, &Draft::default()).unwrap();
    let edit = |rights: &[&str]| groups::Edit {
        name: "Benutzer".into(),
        description: String::new(),
        rights: rights.iter().map(|r| r.to_string()).collect(),
        denies: Vec::new(),
        silent: false,
    };
    let c = ws.compile().unwrap();
    let all = ["apps", "config", "ftp", "users", "scenes"];
    groups::edit(&mut ws, &c, RESIDENTS, &edit(&all), "alice").unwrap();
    let c = ws.compile().unwrap();
    // what loxli does not need may go
    let mut less = Workspace::open(&file, &ws.draft()).unwrap();
    groups::edit(&mut less, &c, RESIDENTS, &edit(&all[..4]), "Alice").unwrap();
    let e = groups::edit(&mut ws, &c, RESIDENTS, &edit(&all[..2]), "Alice").unwrap_err();
    assert_eq!(
        e.to_string(),
        "loxli connects to the Miniserver as alice and would lock itself out: this user has to be able to manage users, read and write the files of the Miniserver."
    );
    // somebody else
    groups::edit(&mut ws, &c, RESIDENTS, &edit(&all[..2]), "u").unwrap();
}
