//! A key is pressed on the wall, and loxli finds it.

use super::tests::{House, LIGHT, build};
use super::*;

const KEY1: &str = "218a0c71-0280-513d-ffffed57184a04d2";
const KEY3: &str = "218a0c71-0280-5145-ffffed57184a04d2";

async fn start() -> House {
    build("127.0.0.1:0", Duration::ZERO, true).await
}

fn keys(v: &Value) -> Vec<&str> {
    let keys = v["keys"].as_array().unwrap();
    keys.iter().map(|k| k["uuid"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn the_key_that_switched_something_is_found() {
    let h = start().await;
    let lamp = h.uuids["leselampe"].clone();
    // what happened before somebody waits does not count
    h.hears(&lamp, Some((Some(KEY3), "device")));
    // a press cannot find a key that is wired to nothing, or only to a switch:
    // the Miniserver keeps no history of those
    let switches = h.get("switches").await;
    let panels = switches["panels"].as_array().unwrap();
    let all: Vec<&Value> = (panels.iter())
        .flat_map(|p| p["keys"].as_array().unwrap())
        .collect();
    let to = |k: &Value, slug: &str| {
        let acts = k["acts"].as_array().unwrap();
        acts.iter().any(|a| a["target"] == h.uuids[slug])
    };
    let blinds = |k: &&&Value| to(k, "rollo_sued_jal") || to(k, "rollo_west_jal");
    let through_logic = |k: &&&Value| k["logic"] != json!([]);
    let heard = all.iter().filter(|k| blinds(k) || through_logic(k)).count();
    let key1 = all.iter().find(|k| k["uuid"] == KEY1).unwrap();
    assert!(to(key1, "leselampe") && !blinds(&key1), "{key1}");
    let silent = all.len() - heard;
    assert!(heard > 0 && silent > 0);
    let v = h.get("pressed").await;
    assert_eq!(
        v,
        json!({
            "seq": 1, "keys": [], "others": [],
            "silent": silent, "soon": 0, "finder": false, "project": true,
        })
    );

    h.hears(&lamp, Some((Some(KEY1), "device")));
    let v = h.get("pressed?after=1").await;
    assert_eq!(v["seq"], 2);
    assert_eq!(
        v["keys"],
        json!([{"uuid": KEY1, "name": "Key 1 (Taster Wohnzimmer)"}])
    );
    assert_eq!(h.get("pressed?after=2").await["keys"], json!([]));

    // the newest first, each once
    h.hears(&lamp, Some((Some(KEY3), "device")));
    h.hears(&lamp, Some((Some(KEY1), "device")));
    h.hears(&lamp, Some((Some(KEY1), "device")));
    assert_eq!(keys(&h.get("pressed?after=2").await), [KEY1, KEY3]);
}

#[tokio::test]
async fn what_switched_without_a_key_is_named() {
    let h = start().await;
    // the app is no key on the wall
    h.hears(LIGHT, Some((None, "user")));
    assert_eq!(h.get("pressed?after=0").await["others"], json!([]));
    // logic, or a sensor that is no key
    h.hears(LIGHT, Some((None, "logic")));
    h.hears(LIGHT, Some((Some(&h.uuids["leselampe"]), "control")));
    let v = h.get("pressed?after=0").await;
    assert_eq!(v["keys"], json!([]));
    assert_eq!(
        v["others"],
        json!([{"control": LIGHT, "title": "Licht Wohnzimmer", "by": "Something"}])
    );
}

#[tokio::test]
async fn a_key_shown_in_the_app_reports_itself() {
    let h = start().await;
    // it turned on, and no history says so
    h.hears(KEY3, None);
    h.hears(LIGHT, None);
    assert_eq!(keys(&h.get("pressed?after=0").await), [KEY3]);
}
