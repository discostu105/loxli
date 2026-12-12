//! What a change does over a day, simulated.

use super::tests::{EXTRA, House, LIGHT, build, english};
use super::*;

async fn start() -> House {
    build("127.0.0.1:0", Duration::ZERO, true).await
}

impl House {
    /// Change the source of the blinds and switches, and simulate.
    async fn day_with(&self, from: &str, to: &str) -> Value {
        assert!(EXTRA.contains(from), "{from}");
        let body =
            json!({"file": "rollos.loxl", "before": EXTRA, "after": EXTRA.replace(from, to)});
        let (status, e) = self.send("PUT", "edit", Some(body)).await;
        assert_eq!(status, 200, "{e}");
        self.get("draft/day").await
    }
}

fn said(thing: &Value) -> (&str, &str) {
    let of = |side: &str| thing[side]["said"].as_str().unwrap();
    (of("was"), of("now"))
}

#[tokio::test]
async fn a_moved_time_shows_on_the_days_it_holds_for() {
    let h = start().await;
    let d = h.day_with("17:00-22:30", "16:00-23:00").await;
    let cases = d["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1, "{d}");
    assert_eq!(cases[0]["title"], "Monday to Friday, with nobody home");
    let light = &cases[0]["things"][0];
    assert_eq!(light["title"], "Weihnachtslicht");
    assert_eq!(
        said(light),
        ("on 06:00–07:30, 17:00–22:30", "on 06:00–07:30, 16:00–23:00")
    );
    assert_eq!(
        light["now"]["spans"],
        json!([
            {"from": 21600, "to": 27000, "level": 1.0},
            {"from": 57600, "to": 82800, "level": 1.0},
        ])
    );
    assert_eq!(d["unknown"], json!([]));
}

#[tokio::test]
async fn a_key_is_pressed_to_see_what_it_switches() {
    let h = start().await;
    let d = h.day_with("Toggle: taste1.Q", "Toggle: taste3.Q").await;
    let cases = d["cases"].as_array().unwrap();
    let titles: Vec<&str> = cases.iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(
        titles,
        [
            "Key 1 (Taster Wohnzimmer) pressed at 20:00",
            "Key 3 (Taster Wohnzimmer) pressed at 20:00"
        ]
    );
    // the picture begins an hour before the press
    assert_eq!(
        (&cases[0]["from"], &cases[0]["mark"]),
        (&json!(68400), &json!(3600))
    );
    assert_eq!(said(&cases[0]["things"][0]), ("on from 20:00", "stays off"));
    assert_eq!(said(&cases[1]["things"][0]), ("stays off", "on from 20:00"));
    assert_eq!(cases[1]["things"][0]["title"], "Leselampe");
}

#[tokio::test]
async fn a_rule_is_named_instead_of_simulated() {
    let h = start().await;
    let d = h.day_with("when time 19:30", "when time 20:30").await;
    assert_eq!(d["cases"], json!([]), "{d}");
    assert_eq!(
        d["unknown"],
        json!(["Leselampe am Abend is a rule, and rules are not simulated."])
    );
}

#[tokio::test]
async fn where_the_simulator_stops_it_says_why() {
    let h = start().await;
    let body = json!([{"key": "MotionExtend", "value": 120}]);
    let (status, e) = h
        .send("PUT", &format!("settings/{LIGHT}"), Some(body))
        .await;
    assert_eq!(status, 200, "{e}");
    let d = h.get("draft/day").await;
    // the light of this house has no time to stay on by hand, which Loxone does not document with motion
    let unknown = d["unknown"][0].as_str().unwrap();
    assert!(
        unknown.starts_with(
            "Bewegung on for a minute at 20:00: Licht Wohnzimmer is not simulated: Met = 0"
        ),
        "{d}"
    );
    // its keys are still tried
    let tried = d["tried"].as_array().unwrap();
    assert!(
        tried
            .iter()
            .any(|t| t.as_str().unwrap().contains("pressed at 20:00")),
        "{d}"
    );
}

#[tokio::test]
async fn without_changes_there_is_nothing_to_simulate() {
    let h = start().await;
    let d = h.get("draft/day").await;
    assert_eq!(
        (&d["cases"], &d["tried"], &d["unknown"]),
        (&json!([]), &json!([]), &json!([]))
    );
}

#[tokio::test]
async fn a_blind_says_when_it_opens_and_closes() {
    let h = english::house("127.0.0.1:0", tempfile::tempdir().unwrap(), None).await;
    let source = h.get("source").await;
    let files = source["files"].as_array().unwrap();
    let file = files.iter().find(|f| f["name"] == "blinds.loxl").unwrap();
    let text = file["text"].as_str().unwrap();
    let after = text.replace("At: 07:00", "At: 09:00");
    let body = json!({"file": "blinds.loxl", "before": text, "after": after});
    let (status, e) = h.send("PUT", "edit", Some(body)).await;
    assert_eq!(status, 200, "{e}");
    let d = h.get("draft/day").await;
    let case = &d["cases"][0];
    assert_eq!(case["title"], "Monday to Friday, with nobody home", "{d}");
    let blind = &case["things"][0];
    assert_eq!(blind["title"], "Blind South");
    assert_eq!(
        said(blind),
        (
            "opens at 07:00, closes at 21:30",
            "opens at 09:00, closes at 21:30"
        )
    );
    // closed is a full bar, until it starts to open
    assert_eq!(
        blind["now"]["spans"][0],
        json!({"from": 0, "to": 32400, "level": 1.0})
    );
}
