//! Keys that nothing reports are led to the key finder, so a press finds them.

use super::tests::{House, build};
use super::*;

const KEY3: &str = "218a0c71-0280-5145-ffffed57184a04d2";
/// The first input of the Miniserver: wired to nothing.
const FREE: &str = "15ea0aa7-00e2-3dc0-ffffed57184a04d2";

async fn start() -> House {
    build("127.0.0.1:0", Duration::ZERO, true).await
}

fn file(h: &House) -> String {
    std::fs::read_to_string(h.root.join("pages/key_finder.loxl")).unwrap_or_default()
}

/// The helper's UUID, once a save wrote the lockfile.
fn helper(h: &House) -> String {
    let lock = std::fs::read_dir(&h.root).unwrap().flatten();
    let lock = lock.map(|e| e.path()).find(|p| {
        let name = p.file_name().unwrap().to_string_lossy();
        name.contains("lock")
    });
    let lock: Value = serde_json::from_slice(&std::fs::read(lock.unwrap()).unwrap()).unwrap();
    lock["objects"]["key_finder"]["uuid"]
        .as_str()
        .unwrap()
        .into()
}

async fn save(h: &House) {
    let (status, v) = h.send("POST", "save", None).await;
    assert_eq!(status, 200, "{v}");
    let s = h.saved().await;
    assert_eq!(s["error"], Value::Null, "{s}");
}

async fn make(h: &House) {
    let (status, v) = h.send("POST", "pressed/finder", None).await;
    assert_eq!(status, 200, "{v}");
}

#[tokio::test]
async fn keys_that_nothing_reports_lead_to_the_key_finder() {
    let h = start().await;
    let before = h.get("pressed").await;
    let silent = before["silent"].as_u64().unwrap();
    assert!(silent > 0);
    assert_eq!(before["soon"], 0);
    assert_eq!(before["finder"], false);

    make(&h).await;
    // the review says it in one group, not in a line per key
    let d = h.get("draft").await;
    let after = d["files"]["key_finder.loxl"]["after"].as_str().unwrap();
    assert!(after.contains("key_finder = LightController2("), "{after}");
    assert_eq!(after.matches(".Q").count() as u64, silent, "{after}");
    let groups = d["changes"]["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{d}");
    assert_eq!(groups[0]["title"], "Key finder");
    let lines = groups[0]["lines"].to_string();
    assert!(
        lines.contains(&format!("{silent} keys lead to it")),
        "{lines}"
    );
    assert_eq!(d["changes"]["other"], json!([]));
    // they can be found once this is saved
    let v = h.get("pressed").await;
    assert_eq!((&v["silent"], &v["soon"]), (&json!(silent), &json!(silent)));

    save(&h).await;
    assert!(file(&h).contains("key_finder = LightController2("));
    let saves = h.get("saves").await;
    assert_eq!(saves[0]["files"], json!(["key_finder.loxl"]));
    assert_eq!(saves[0]["subject"], "Make keys findable", "{saves}");

    // a press on a key that does nothing shows in the helper's history
    let seq = h.get("pressed").await["seq"].as_u64().unwrap();
    h.hears(&helper(&h), Some((Some(FREE), "device")));
    let v = h.get(&format!("pressed?after={seq}")).await;
    assert_eq!(v["keys"][0]["uuid"], FREE, "{v}");
    assert_eq!(v["others"], json!([]));
}

#[tokio::test]
async fn the_key_finder_is_no_function_of_a_key() {
    let h = start().await;
    make(&h).await;
    save(&h).await;
    // no page offers it, and the keys that lead to it still do nothing
    let v = h.get("switches").await;
    let targets = v["targets"].to_string();
    assert!(!targets.contains("Key finder"), "{targets}");
    let panels = v["panels"].as_array().unwrap();
    let key = (panels.iter())
        .flat_map(|p| p["keys"].as_array().unwrap())
        .find(|k| k["uuid"] == FREE)
        .unwrap();
    assert_eq!((&key["acts"], &key["logic"]), (&json!([]), &json!([])));

    // a key edit leaves the helper's wires alone
    let (status, e) = h
        .send("PUT", &format!("switches/{KEY3}"), Some(json!([])))
        .await;
    assert_eq!(status, 200, "{e}");
    let d = h.get("draft").await;
    assert!(d["files"]["key_finder.loxl"].is_null(), "{d}");
    // the key does nothing now: the next update leads it there, too
    make(&h).await;
    let d = h.get("draft").await;
    let after = d["files"]["key_finder.loxl"]["after"].as_str().unwrap();
    assert!(after.contains("taste3.Q"), "{after}");
    let lines = d["changes"]["groups"].to_string();
    assert!(lines.contains("Before: 11 keys."), "{lines}");
}

#[tokio::test]
async fn the_key_finder_can_go_again() {
    let h = start().await;
    // one that was never saved just goes
    make(&h).await;
    let (status, e) = h.send("DELETE", "pressed/finder", None).await;
    assert_eq!(status, 200, "{e}");
    let d = h.get("draft").await;
    let text = d["files"]["key_finder.loxl"]["after"].as_str().unwrap();
    assert!(
        !text.contains("key_finder") && text.contains("extern "),
        "{text}"
    );

    make(&h).await;
    save(&h).await;
    let (status, e) = h.send("DELETE", "pressed/finder", None).await;
    assert_eq!(status, 200, "{e}");
    let d = h.get("draft").await;
    let text = d["files"]["key_finder.loxl"]["after"].as_str().unwrap();
    assert!(text.contains("removed key_finder"), "{text}");
    assert!(!text.contains("LightController2"), "{text}");
    save(&h).await;
    let v = h.get("pressed").await;
    assert_eq!(v["soon"], 0, "{v}");

    // without one, there is nothing to take away
    let (status, e) = h.send("DELETE", "pressed/finder", None).await;
    assert_eq!(status, 422, "{e}");
    assert_eq!(e["error"], "There is no key finder");
}
