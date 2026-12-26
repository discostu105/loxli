//! An Intercom and a 1-Wire sensor: a new one takes the place of the old one
//! by its number, in the draft.

use super::*;

pub const DOOR: &str = "4f1e0000-0000-0040-ffff504f94112233";
const POOL: &str = "4f1e0000-0000-0041-ffff504f94112233";
const ROOF: &str = "4f1e0000-0000-0042-ffff504f94112233";

pub fn add(mut xml: String) -> String {
    let sensor = |uuid: &str, title: &str, number: &str, n: u8| {
        format!(
            "<C Type=\"Lox1wireDevice\" V=\"178\" U=\"{uuid}\" Title=\"{title}\" WF=\"16384\" ROMID=\"{number}\" FamC=\"40\">\
             <C Type=\"Lox1wireAsensor\" V=\"178\" U=\"4f1e0000-0000-005{n}-ffff504f94112233\" Title=\"{title}\" Analog=\"true\">\
             <Co K=\"AQ\" U=\"4f1e0000-0000-006{n}-ffff504f94112233\"/></C></C>"
        )
    };
    let devices = format!(
        "<C Type=\"NetworkDevice\" V=\"178\" U=\"{DOOR}\" Title=\"Haustür\" WF=\"16384\" SubType=\"2\" MAC=\"504F94000001\" Addr=\"haustuer:7091\"/>\
         <C Type=\"Comm1wire\" V=\"178\" U=\"4f1e0000-0000-0043-ffff504f94112233\" Title=\"1-Wire Extension\" WF=\"16384\" Serial=\"0C000001\">{}{}</C>",
        sensor(POOL, "Pool", "28AABBCCDDEE0167", 1),
        sensor(ROOF, "Dach", "2800000000000140", 2),
    );
    let at = xml.find("<C Type=\"LoxLIVE\"").unwrap();
    let at = at + xml[at..].find('>').unwrap() + 1;
    xml.insert_str(at, &devices);
    xml
}

pub async fn house(listen: &str) -> House {
    let dir = tempfile::tempdir().unwrap();
    let file = project_of(dir.path(), "licht.loxl", SOURCE, add);
    house_at(listen, Duration::ZERO, dir, file, None, None).await
}

fn now(v: &Value, key: &str) -> Value {
    (v["settings"].as_array().unwrap().iter())
        .find(|s| s["key"] == key)
        .unwrap_or_else(|| panic!("no {key} in {v}"))["value"]
        .clone()
}

async fn put(h: &House, uuid: &str, key: &str, value: &str) -> (u16, Value) {
    let edits = json!([{"key": key, "value": value}]);
    h.send("PUT", &format!("settings/{uuid}"), Some(edits))
        .await
}

#[tokio::test]
async fn a_new_intercom_takes_the_place_of_the_old_one() {
    let h = house("127.0.0.1:0").await;
    let v = h.get(&format!("devices/{DOOR}")).await;
    assert_eq!(
        (&v["numbers"], &v["flash"]),
        (&json!(["MAC", "Addr"]), &json!(false)),
        "{v}"
    );
    let v = h.get(&format!("devices/{POOL}")).await;
    assert_eq!(v["numbers"], json!(["ROMID"]));

    let edits = json!([
        {"key": "MAC", "value": " 50:4f:94:00:00:09 "},
        {"key": "Addr", "value": "neu:7091"},
    ]);
    h.ok("PUT", &format!("settings/{DOOR}"), edits).await;
    let v = h.get(&format!("settings/{DOOR}")).await;
    assert_eq!(now(&v, "MAC"), "504F94000009");
    assert_eq!(now(&v, "Addr"), "neu:7091");
    assert_eq!(v["title"], "Haustür");
    let d = h.get("draft").await;
    let said = d["changes"].to_string();
    for word in ["Serial number", "504F94000009", "Network address"] {
        assert!(said.contains(word), "{word}: {said}");
    }
    // it is at a door
    assert!(!d["delicate"].as_array().unwrap().is_empty(), "{d}");
    let s = h.store(true).await;
    assert_eq!(s["error"], Value::Null, "{s}");
    assert!(h.program().contains("MAC=\"504F94000009\""));
}

#[tokio::test]
async fn a_wrong_1_wire_number_is_refused() {
    let h = house("127.0.0.1:0").await;
    for (number, why) in [
        ("28.02.00.00.00.00.00.71", "wrong digit"),
        ("28.02", "16 digits"),
        // the one of the other sensor
        ("28.00.00.00.00.00.01.40", "Dach"),
    ] {
        let (code, v) = put(&h, POOL, "ROMID", number).await;
        assert_ne!(code, 200, "{number}");
        assert!(v["error"].as_str().unwrap().contains(why), "{v}");
    }
    let (code, v) = put(&h, POOL, "ROMID", "28.02.00.00.00.00.00.70").await;
    assert_eq!(code, 200, "{v}");
    let v = h.get(&format!("settings/{POOL}")).await;
    assert_eq!(now(&v, "ROMID"), "2802000000000070");
}
