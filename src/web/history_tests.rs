use super::tests::{House, LIGHT, build};
use super::*;

const KEY1: &str = "218a0c71-0280-513d-ffffed57184a04d2";

async fn start() -> House {
    build("127.0.0.1:0", Duration::ZERO, true).await
}

impl House {
    /// Save the draft, and expect it to work.
    async fn save_it(&self) {
        assert_eq!(self.send("POST", "save", None).await.0, 200);
        let s = self.saved().await;
        assert_eq!(s["error"], Value::Null, "{s}");
    }

    /// The saves, once loxli has worked out what each one changed.
    async fn history(&self, query: &str) -> Vec<Value> {
        for _ in 0..600 {
            let saves = self.get(&format!("saves{query}")).await;
            let saves = saves.as_array().unwrap();
            if saves.iter().all(|s| s["pending"] == false) {
                return saves.clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("loxli does not finish reading the history");
    }

    /// A save from before loxli recorded what saves change.
    fn old_save(&self, from: &str, to: &str, subject: &str) -> String {
        let file = self.root.join("pages/licht.loxl");
        let source = std::fs::read_to_string(&file).unwrap();
        assert!(source.contains(from), "{source}");
        std::fs::write(&file, source.replace(from, to)).unwrap();
        let message = format!("{subject}\n\nLox-Web: save\n");
        save::git(&self.root, &["commit", "--quiet", "-am", &message]).unwrap();
        (save::git(&self.root, &["rev-parse", "HEAD"]).unwrap())
            .trim()
            .to_string()
    }
}

#[tokio::test]
async fn a_save_tells_what_it_changed() {
    let h = start().await;
    let lamp = h.uuids["leselampe"].clone();
    let act = json!([{"target": LIGHT, "action": "NextMood"}]);
    let (status, e) = h.send("PUT", &format!("switches/{KEY1}"), Some(act)).await;
    assert_eq!(status, 200, "{e}");
    let words = h.get("draft").await["changes"].clone();
    h.save_it().await;

    let saves = h.history("").await;
    assert_eq!(saves[0]["changes"], words, "as the draft said it");
    assert_eq!(saves[0]["files"], json!(["licht.loxl", "rollos.loxl"]));

    // both ends of the change tell it, a control it did not touch does not
    for control in [KEY1, LIGHT, &lamp] {
        let of = h.history(&format!("?control={control}")).await;
        assert_eq!(of.len(), 1, "{control}");
        assert_eq!(
            of[0]["changes"]["groups"][0]["title"],
            "Taster Wohnzimmer, Key 1"
        );
    }
    let blind = h.uuids["rollo_sued_jal"].clone();
    assert_eq!(
        h.history(&format!("?control={blind}")).await,
        [] as [Value; 0]
    );

    // the source before and after
    let commit = saves[0]["commit"].as_str().unwrap();
    let one = h.get(&format!("saves/{commit}")).await;
    assert_eq!(one["save"]["subject"], "Switch Taster Wohnzimmer");
    let f = &one["files"]["rollos.loxl"];
    assert!(f["before"].as_str().unwrap().contains("Toggle: taste1.Q"));
    assert!(!f["after"].as_str().unwrap().contains("Toggle: taste1.Q"));
    let (status, _) = h
        .send("GET", &format!("saves/{}", "0".repeat(40)), None)
        .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn an_undo_tells_what_it_changed_back() {
    let h = start().await;
    let moods = h.get(&format!("moods/{LIGHT}")).await["moods"].clone();
    let mut m: Vec<Value> = (moods.as_array().unwrap().iter())
        .map(|m| json!({"name": m["name"], "was": m["name"], "levels": m["levels"]}))
        .collect();
    m[1]["name"] = json!("Buch");
    let (status, e) = h
        .send("PUT", &format!("moods/{LIGHT}"), Some(json!(m)))
        .await;
    assert_eq!(status, 200, "{e}");
    h.save_it().await;
    let commit = h.get("saves").await[0]["commit"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, e) = h.send("POST", &format!("saves/{commit}/undo"), None).await;
    assert_eq!(status, 200, "{e}");
    assert_eq!(h.saved().await["error"], Value::Null);

    let of = h.history(&format!("?control={LIGHT}")).await;
    let renamed = |s: &Value| {
        let m = &s["changes"]["lights"][0]["moods"][0];
        (
            m["was"].as_str().unwrap().to_string(),
            m["name"].as_str().unwrap().to_string(),
        )
    };
    assert_eq!(of[0]["subject"], "Undo: Moods of Licht Wohnzimmer");
    assert_eq!(renamed(&of[0]), ("Buch".into(), "Lesen".into()));
    assert_eq!(renamed(&of[1]), ("Lesen".into(), "Buch".into()));
}

#[tokio::test]
async fn an_old_save_is_read_from_its_source() {
    let h = start().await;
    let commit = h.old_save("\"Lesen\":", "\"Roman\" was \"Lesen\":", "Rename a mood");
    // nothing recorded it: the first look starts reading
    let first = h.get("saves").await;
    assert_eq!(first[0]["commit"], commit.as_str());
    let saves = h.history("").await;
    let mood = &saves[0]["changes"]["lights"][0]["moods"][0];
    assert_eq!(
        (&mood["was"], &mood["name"]),
        (&json!("Lesen"), &json!("Roman"))
    );
    assert_eq!(h.history(&format!("?control={LIGHT}")).await.len(), 1);

    // kept: the next start does not read it again
    let kept = std::fs::read_to_string(h.root.parent().unwrap().join("saves.jsonl")).unwrap();
    assert!(kept.contains(&commit), "{kept}");
}

#[tokio::test]
async fn the_page_of_a_control_waits_for_an_old_save() {
    let h = start().await;
    h.old_save("\"Lesen\":", "\"Roman\" was \"Lesen\":", "Rename a mood");
    // the first look is the control's: the save stays until it is read
    let of = h.history(&format!("?control={LIGHT}")).await;
    assert_eq!(of.len(), 1);
    assert_eq!(of[0]["subject"], "Rename a mood");
    let blind = h.uuids["rollo_sued_jal"].clone();
    assert_eq!(h.history(&format!("?control={blind}")).await.len(), 0);
}

#[tokio::test]
async fn an_old_save_reads_the_same_after_the_program_moved_on() {
    let h = start().await;
    h.old_save("\"Lesen\":", "\"Roman\" was \"Lesen\":", "Rename a mood");
    // the next save brings the new name to the Miniserver, and another one
    let moods = h.get(&format!("moods/{LIGHT}")).await["moods"].clone();
    let mut m: Vec<Value> = (moods.as_array().unwrap().iter())
        .map(|m| json!({"name": m["name"], "was": m["name"], "levels": m["levels"]}))
        .collect();
    m[3]["name"] = json!("Film");
    let (status, e) = h
        .send("PUT", &format!("moods/{LIGHT}"), Some(json!(m)))
        .await;
    assert_eq!(status, 200, "{e}");
    h.save_it().await;

    let saves = h.history("").await;
    assert_eq!(saves[1]["subject"], "Rename a mood");
    assert_eq!(
        saves[1]["changes"]["lights"][0]["moods"],
        json!([{"name": "Roman", "what": "changed", "was": "Lesen", "levels": []}])
    );
}

#[tokio::test]
async fn a_save_loxli_cannot_read_is_listed_without_words() {
    let h = start().await;
    h.old_save("licht.moods = abend", "licht.moods = nothing", "By hand");
    let saves = h.history("").await;
    assert_eq!(saves[0]["subject"], "By hand");
    assert_eq!(saves[0]["changes"], Value::Null);
    assert_eq!(saves[0]["files"], json!(["licht.loxl"]));
}

#[tokio::test]
async fn only_the_latest_change_of_a_file_can_be_undone() {
    let h = start().await;
    h.old_save("\"Lesen\":", "\"Roman\" was \"Lesen\":", "One");
    h.old_save("\"Kino\":", "\"Film\" was \"Kino\":", "Two");
    let saves = h.get("saves?limit=1").await;
    assert_eq!(saves.as_array().unwrap().len(), 1);
    let saves = h.get("saves").await;
    assert_eq!(saves[0]["can_undo"], true);
    assert_eq!(saves[1]["can_undo"], false);
}
