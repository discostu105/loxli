//! The day of a blind, in the English demo house.

use super::tests::{House, english};
use super::*;

async fn start() -> House {
    english::house("127.0.0.1:0", tempfile::tempdir().unwrap(), None).await
}

impl House {
    async fn day(&self, blind: &str) -> Value {
        self.get(&format!("day/{}", self.uuids[blind])).await
    }

    /// The moves of a blind: time, what happens, what says so.
    async fn moves(&self, blind: &str) -> Vec<(Value, String, String)> {
        (self.day(blind).await["moves"].as_array().unwrap().iter())
            .map(|m| {
                let text = |k: &str| m[k].as_str().unwrap().to_string();
                (m["at"].clone(), text("does"), text("by"))
            })
            .collect()
    }

    async fn move_to(&self, blind: &str, edit: Value, at: u16) -> (u16, Value) {
        let path = format!("day/{}", self.uuids[blind]);
        self.send("PUT", &path, Some(json!({"edit": edit, "at": at})))
            .await
    }

    async fn blinds(&self) -> String {
        let d = self.get("draft").await;
        (d["files"]["blinds.loxl"]["after"].as_str())
            .unwrap()
            .to_string()
    }
}

#[tokio::test]
async fn a_blind_shows_when_it_opens_and_closes() {
    let h = start().await;
    let south = h.day("blind_south_jal").await;
    assert_eq!(south["editable"], true);
    assert_eq!(
        h.moves("blind_south_jal").await,
        [
            (json!(420), "open".into(), "Blinds up".into()),
            (json!(1290), "close".into(), "Blinds at night".into()),
            (json!(1350), "close".into(), "Blinds at night".into()),
            (json!(1425), "close".into(), "All blinds down".into()),
        ]
    );
    let m = south["moves"].as_array().unwrap();
    // a pulse moves both blinds
    assert_eq!(m[0]["also"], json!(["Blind West"]));
    assert_eq!(
        m[0]["edit"],
        json!({"kind": "pulse", "uuid": h.uuids["up"]})
    );
    assert_eq!((&m[0]["min"], &m[0]["max"]), (&json!(0), &json!(1439)));
    // the schedule says other times for the weekend
    assert_eq!(m[1]["days"], json!(["weekdays"]));
    assert_eq!(m[2]["days"], json!(["weekend"]));
    assert_eq!(
        m[2]["edit"],
        json!({"kind": "schedule", "id": "nights", "line": 1, "time": 0, "end": false})
    );
    // it closes when the timer switches on, which is before it switches off
    assert_eq!((&m[2]["min"], &m[2]["max"]), (&json!(0), &json!(1409)));
    // through the central block
    assert_eq!(m[3]["via"], "All blinds");
    assert_eq!(m[3]["also"], json!(["Blind West"]));
    // the keys have no time
    let others = south["others"].as_array().unwrap();
    assert_eq!(others.len(), 1, "{others:?}");
    assert_eq!(
        (&others[0]["kind"], &others[0]["key"]),
        (&json!("input"), &json!("InputTriggerUp"))
    );

    let west = h.day("blind_west_jal").await;
    let sunset = &west["moves"][2];
    assert_eq!(
        (&sunset["sun"], &sunset["at"], &sunset["edit"]),
        (&json!("sunset"), &Value::Null, &Value::Null)
    );
    assert_eq!(sunset["by"], "Down at sunset");
    // the house is in Greenwich: the sun rises and sets on the same day, some hours apart
    let (rise, set) = (
        west["sun"][0].as_i64().unwrap(),
        west["sun"][1].as_i64().unwrap(),
    );
    assert!(
        (7 * 3600..17 * 3600).contains(&(set - rise)),
        "{rise} {set}"
    );
    // only blinds have a day
    assert_eq!(h.day("reading_lamp").await["moves"], json!([]));
}

#[tokio::test]
async fn a_time_moves_in_the_draft() {
    let h = start().await;
    let pulse = json!({"kind": "pulse", "uuid": h.uuids["up"]});
    let (status, e) = h.move_to("blind_south_jal", pulse, 6 * 60 + 45).await;
    assert_eq!(status, 200, "{e}");
    assert!(h.blinds().await.contains("At: 06:45"));
    assert_eq!(h.moves("blind_west_jal").await[0].0, json!(405));

    let start = json!({"kind": "schedule", "id": "nights", "line": 0, "time": 0, "end": false});
    let (status, e) = h.move_to("blind_south_jal", start.clone(), 21 * 60).await;
    assert_eq!(status, 200, "{e}");
    let text = h.blinds().await;
    assert!(text.contains("weekdays 21:00-23:00"), "{text}");
    assert!(text.contains("weekend 22:30-23:30"), "{text}");
    // in words, as from the page of automations
    let d = h.get("draft").await;
    assert_eq!(d["changes"]["other"], json!([]), "{d}");
    let said = d["changes"]["groups"].to_string();
    assert!(said.contains("Time of day: 07:00 → 06:45"), "{said}");
    assert!(
        said.contains("weekdays: 21:30-23:00 → 21:00-23:00"),
        "{said}"
    );

    // a time ends after it starts
    let (status, e) = h.move_to("blind_south_jal", start, 23 * 60).await;
    assert_eq!(status, 422, "{e}");
    assert_eq!(e["error"], "This time can be from 00:00 to 22:59.");
    // the other blind does not follow this schedule
    let weekend = json!({"kind": "schedule", "id": "nights", "line": 1, "time": 0, "end": false});
    let (status, e) = h.move_to("blind_west_jal", weekend, 22 * 60).await;
    assert_eq!(status, 422, "{e}");
    assert!(e["error"].as_str().unwrap().contains("no such time"), "{e}");
    let (status, _) = h
        .move_to(
            "blind_south_jal",
            json!({"kind": "pulse", "uuid": h.uuids["dusk"]}),
            600,
        )
        .await;
    assert_eq!(status, 422);
}

#[tokio::test]
async fn the_place_stays_on_the_server() {
    let h = start().await;
    let text = h.day("blind_south_jal").await.to_string().to_lowercase();
    assert!(
        !text.contains("51.4") && !text.contains("latitude"),
        "{text}"
    );
    // a house that does not say where it is has no sunrise
    let nowhere = super::tests::build("127.0.0.1:0", std::time::Duration::ZERO, true).await;
    assert_eq!(nowhere.get("day/none").await["sun"], Value::Null);
}

#[tokio::test]
async fn logic_with_a_say_makes_a_time_uncertain() {
    let h = start().await;
    // a key can hold the pulse back
    let (_, files) = h.send("POST", "files", Some(json!({}))).await;
    let before = (files["files"].as_array().unwrap().iter())
        .find(|f| f["name"] == "blinds.loxl")
        .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string();
    let after = format!("{before}\nup.Disable <- key4.Q\n");
    let edit = json!({"file": "blinds.loxl", "before": before, "after": after});
    let (status, e) = h.send("PUT", "edit", Some(edit)).await;
    assert_eq!(status, 200, "{e}");
    let v = h.day("blind_south_jal").await;
    assert!(
        v["moves"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["by"] != "Blinds up"),
        "{v}"
    );
    let named = (v["others"].as_array().unwrap().iter())
        .find(|o| o["name"] == "Blinds up")
        .unwrap();
    assert_eq!(
        (&named["kind"], &named["key"]),
        (&json!("pulse"), &json!("EndUp"))
    );
}

#[tokio::test]
async fn without_a_project_times_show_and_stay() {
    let h = start().await;
    let program = std::fs::read(h.root.join("base.Loxone")).unwrap();
    let doc = loxone_config::LoxoneDoc::parse(&program).unwrap();
    let v = day::view(&doc, None, &h.uuids["blind_south_jal"], &HashMap::new()).unwrap();
    assert!(!v.editable);
    // the pulses: the program says their times. The schedule's are in the source
    let pulses: Vec<_> = v.moves.iter().map(|m| (m.at, m.edit.is_none())).collect();
    assert_eq!(pulses, [(Some(420), true), (Some(1425), true)]);
    let timer = v.others.iter().find(|o| o.kind == "timer").unwrap();
    assert_eq!(timer.name, "Blinds at night");
}
