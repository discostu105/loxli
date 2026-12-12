use super::tests::flex::{self, FLEX};
use super::tests::{House, LIGHT, build, tiled, with_tiles};
use super::*;

const NEXT_MOOD: &str = "SET(Lico;M+;pulse)&WAIT(500)&MENU(Lico;Mood)";
const TOGGLE: &str = "SET(As;Tg;pulse)";
const OPEN: &str = "SET(As;Co;pulse)";
const CLOSE: &str = "SET(As;Cc;pulse)";

impl House {
    async fn panel(&self, name: &str) -> Value {
        let v = self.get("switches").await;
        let all = v["panels"].as_array().unwrap();
        let p = all.iter().find(|p| p["name"] == name);
        p.unwrap_or_else(|| panic!("no panel {name} in {v:#}"))
            .clone()
    }

    async fn tile(&self, index: u32) -> Value {
        let p = self.panel("Touch Pure Flex").await;
        let tiles = p["face"]["tiles"].as_array().unwrap();
        tiles.iter().find(|t| t["index"] == index).unwrap().clone()
    }

    async fn set_tile(&self, index: u32, functions: Value) -> (u16, Value) {
        let path = format!("switches/{FLEX}/tiles/{index}");
        self.send("PUT", &path, Some(functions)).await
    }

    async fn file(&self, file: &str) -> String {
        let d = self.get("draft").await;
        (d["files"][file]["after"].as_str())
            .unwrap_or_default()
            .to_string()
    }
}

#[tokio::test]
async fn draws_a_touch_with_its_five_points() {
    let h = build("127.0.0.1:0", Duration::ZERO, true).await;
    let p = h.panel("Taster Wohnzimmer").await;
    assert_eq!(p["face"], json!({"kind": "touch"}));
    let at: Vec<_> = (p["keys"].as_array().unwrap().iter())
        .map(|k| k["at"].as_u64())
        .collect();
    assert_eq!(at, [Some(1), Some(2), Some(3), Some(4), Some(5)]);
    // the inputs of the Miniserver have a push button each
    let v = h.get("switches").await;
    let inputs = (v["panels"].as_array().unwrap().iter())
        .find(|p| p["keys"][0]["name"] == "Eingang 1")
        .unwrap();
    assert_eq!(inputs["face"], json!({"kind": "buttons"}));
}

#[tokio::test]
async fn draws_the_tiles_of_a_panel() {
    let h = with_tiles().await;
    let p = h.panel("Touch Pure Flex").await;
    let face = &p["face"];
    assert_eq!(face["kind"], "flex");
    assert_eq!(face["size"], 90.0);
    assert_eq!(face["picture"], true);
    assert_eq!(face["fixed"], Value::Null);
    let tiles = face["tiles"].as_array().unwrap();
    assert_eq!(tiles.len(), 6);
    assert_eq!(
        (
            tiles[4]["index"].as_u64(),
            tiles[4]["x"].as_f64(),
            tiles[4]["y"].as_f64()
        ),
        (Some(6), Some(37.0), Some(28.0))
    );
    // what the panel does itself, and on what
    let light = &tiles[0]["functions"][0];
    assert_eq!(light["title"], "Tap");
    assert_eq!(light["command"], NEXT_MOOD);
    assert_eq!(light["does"], "next mood");
    assert_eq!(light["names"], json!(["Licht Wohnzimmer"]));
    assert_eq!(tiles[0]["functions"][1]["command"], Value::Null);
    // the light and both blinds are within its reach
    let linked: Vec<&str> = (face["linked"].as_array().unwrap().iter())
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(linked, ["Licht Wohnzimmer", "Rollo Süd", "Rollo West"]);
    // a key for each tile, and the arrows without one
    let keys = p["keys"].as_array().unwrap();
    let tile_of = |name: &str| keys.iter().find(|k| k["name"] == name).unwrap()["tile"].clone();
    assert_eq!(tile_of("Touch Area 1"), 2);
    assert_eq!(tile_of("Touch Area 6"), 7);
    assert_eq!(tile_of("Arrow up"), Value::Null);
    let first = keys.iter().find(|k| k["uuid"] == flex::key(2)).unwrap();
    assert_eq!(
        first["logic"],
        json!([{"uuid": flex::key(2), "name": "On the panel itself: Licht Wohnzimmer (next mood)",
            "to": [LIGHT], "tile": true}])
    );
    // the commands a tile can get
    let v = h.get("switches").await;
    let commands: Vec<&str> = (v["commands"].as_array().unwrap().iter())
        .map(|c| c["command"].as_str().unwrap())
        .collect();
    assert_eq!(commands, [TOGGLE, OPEN, CLOSE, NEXT_MOOD]);
    assert_eq!(v["commands"][0]["types"], json!(["AutoJalousie"]));
}

#[tokio::test]
async fn serves_the_picture_of_the_face() {
    let h = with_tiles().await;
    let r = reqwest::get(format!("{}switches/{FLEX}/face", h.url()))
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "image/png");
    assert_eq!(
        &r.bytes().await.unwrap()[..],
        include_bytes!("tests/flex.png")
    );
    let r = reqwest::get(format!("{}switches/{LIGHT}/face", h.url()))
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn a_tile_gets_something_to_do() {
    let h = with_tiles().await;
    let south = h.uuids["rollo_sued_jal"].clone();
    let (status, v) = h
        .set_tile(
            3,
            json!([
                {"slot": "click", "command": TOGGLE, "to": [south]},
                {"slot": "up", "command": OPEN, "to": [south]},
                {"slot": "down", "command": CLOSE, "to": [south]},
            ]),
        )
        .await;
    assert_eq!(status, 200, "{v}");
    // the source gets the panel, its tiles and the claim
    let source = h.file("rollos.loxl").await;
    assert!(
        source.ends_with(&format!(
            "extern touch_pure_flex = TreeDevice(uuid: \"{FLEX}\")\n\n\
             tiles touch_pure_flex_tiles\n\
             \ttile 3(\n\
             \t\tclick: \"SET(As;Tg;pulse)\",\n\
             \t\tup: \"SET(As;Co;pulse)\",\n\
             \t\tdown: \"SET(As;Cc;pulse)\",\n\
             \t\ttext: \"=ECHO(As)\",\n\
             \t\tto: rollo_sued.jal,\n\
             \t)\n\
             end\n\n\
             touch_pure_flex.tiles = touch_pure_flex_tiles\n"
        )),
        "{source}"
    );
    let t = h.tile(3).await;
    assert_eq!(t["functions"][0]["does"], "toggle");
    assert_eq!(t["functions"][2]["command"], CLOSE);
    assert_eq!(t["functions"][2]["names"], json!(["Rollo Süd"]));
    // the changes say it in words
    let d = h.get("draft").await;
    assert_eq!(
        d["changes"]["groups"],
        json!([{
            "title": "Touch Pure Flex, Touch Area 2",
            "to": format!("/switches#{}", flex::key(3)),
            "at": FLEX,
            // it shows on the blind's page too
            "about": [south],
            "lines": [
                "Tap now: Rollo Süd, toggle",
                "Arrow up now: Rollo Süd, open",
                "Arrow down now: Rollo Süd, close",
            ],
        }]),
        "{:#}",
        d["changes"]
    );
    assert_eq!(d["changes"]["other"], json!([]), "{:#}", d["changes"]);

    // another tile goes into the same set; the first stays
    let (status, v) = h
        .set_tile(4, json!([{"slot": "click", "command": TOGGLE, "to": []}]))
        .await;
    assert_eq!(status, 200, "{v}");
    let source = h.file("rollos.loxl").await;
    assert!(
        source.contains("\t)\n\ttile 4(click: \"SET(As;Tg;pulse)\", text: \"=ECHO(As)\")\nend\n"),
        "{source}"
    );
    assert_eq!(source.matches("tiles touch_pure_flex_tiles").count(), 1);
    // without a block, it reaches all of its kind
    let t = h.tile(4).await;
    assert_eq!(
        t["functions"][0]["names"],
        json!(["Rollo Süd", "Rollo West"])
    );
    assert_eq!(h.tile(3).await["functions"][1]["command"], OPEN);

    // one function goes, the others stay as they are
    let (status, v) = h
        .set_tile(3, json!([{"slot": "up", "command": null}]))
        .await;
    assert_eq!(status, 200, "{v}");
    let t = h.tile(3).await;
    assert_eq!(t["functions"][0]["command"], TOGGLE);
    assert_eq!(t["functions"][1]["command"], Value::Null);
    assert_eq!(t["functions"][2]["to"], json!([south]));
}

#[tokio::test]
async fn a_tile_keeps_what_is_not_asked_for() {
    let h = with_tiles().await;
    // the same again changes nothing
    let (status, v) = h
        .set_tile(
            2,
            json!([{"slot": "click", "command": NEXT_MOOD, "to": []}]),
        )
        .await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(h.get("draft").await["changes"], Value::Null);
    // a second function, next to the one of the program file
    let (status, v) = h
        .set_tile(
            2,
            json!([{"slot": "down", "command": NEXT_MOOD, "to": [LIGHT]}]),
        )
        .await;
    assert_eq!(status, 200, "{v}");
    let t = h.tile(2).await;
    assert_eq!(t["functions"][0]["command"], NEXT_MOOD);
    assert_eq!(t["functions"][0]["to"], json!([]));
    assert_eq!(t["functions"][2]["to"], json!([LIGHT]));
    let source = h.file("licht.loxl").await;
    assert!(
        source.contains("down_to: licht"),
        "the tiles are where the light is: {source}"
    );
    // and all of it away
    let all = json!([{"slot": "click", "command": null}, {"slot": "down", "command": null}]);
    let (status, v) = h.set_tile(2, all).await;
    assert_eq!(status, 200, "{v}");
    assert!(h.file("licht.loxl").await.contains("\ttile 2()\n"));
    let p = h.panel("Touch Pure Flex").await;
    let key = &p["keys"].as_array().unwrap()[2];
    assert_eq!(
        (&key["name"], &key["logic"]),
        (&json!("Touch Area 1"), &json!([]))
    );
}

#[tokio::test]
async fn refuses_what_a_tile_cannot_do() {
    let h = with_tiles().await;
    let cases = [
        // a command for blinds, on the light
        (
            3,
            json!([{"slot": "click", "command": TOGGLE, "to": [LIGHT]}]),
            "cannot do that to",
        ),
        // out of the panel's reach
        (
            3,
            json!([{"slot": "click", "command": TOGGLE, "to": [h.uuids["leselampe"]]}]),
            "cannot do that to",
        ),
        (
            3,
            json!([{"slot": "click", "command": "SET(As;Boom;pulse)", "to": []}]),
            "does not know",
        ),
        (
            3,
            json!([{"slot": "twice", "command": TOGGLE, "to": []}]),
            "no function twice",
        ),
        (
            9,
            json!([{"slot": "click", "command": TOGGLE, "to": []}]),
            "no such tile",
        ),
    ];
    for (tile, functions, why) in cases {
        let (status, v) = h.set_tile(tile, functions).await;
        assert_eq!(status, 422, "{v}");
        assert!(v["error"].as_str().unwrap().contains(why), "{v}");
    }
    let path = format!("switches/{LIGHT}/tiles/2");
    let (status, v) = h.send("PUT", &path, Some(json!([]))).await;
    assert_eq!(status, 422, "{v}");
    assert_eq!(h.get("draft").await["changes"], Value::Null);
}

#[tokio::test]
async fn panels_with_the_same_tiles_change_together() {
    let both = format!(
        "\nextern panel_a = TreeDevice(uuid: \"{FLEX}\")\n\
         extern panel_b = TreeDevice(uuid: \"{}\")\n\n\
         tiles both\n\ttile 2(click: \"{NEXT_MOOD}\") # the light\nend\n\n\
         panel_a.tiles = both\npanel_b.tiles = both\n",
        flex::OTHER
    );
    let h = tiled(&both).await;
    let p = h.panel("Touch Pure Flex").await;
    assert_eq!(p["face"]["shared"], json!(["Touch Pure Flex 2"]));
    let other = h.panel("Touch Pure Flex 2").await;
    assert_eq!(other["face"]["shared"], json!(["Touch Pure Flex"]));
    assert_eq!(other["face"]["linked"], json!([]));

    // a command without a block goes to both
    let (status, v) = h
        .set_tile(3, json!([{"slot": "click", "command": TOGGLE, "to": []}]))
        .await;
    assert_eq!(status, 200, "{v}");
    let source = h.file("licht.loxl").await;
    assert!(
        source.contains("\ttile 3(click: \"SET(As;Tg;pulse)\", text: \"=ECHO(As)\")\nend\n"),
        "{source}"
    );
    let other = h.panel("Touch Pure Flex 2").await;
    assert_eq!(other["face"]["tiles"][1]["functions"][0]["command"], TOGGLE);
    let d = h.get("draft").await;
    let titles: Vec<_> = (d["changes"]["groups"].as_array().unwrap().iter())
        .map(|g| g["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles,
        [
            "Touch Pure Flex, Touch Area 2",
            "Touch Pure Flex 2, Touch Area 2"
        ]
    );
    assert_eq!(d["changes"]["other"], json!([]), "{:#}", d["changes"]);

    // a block the other panel does not reach: the source cannot say it for one of them
    let south = h.uuids["rollo_sued_jal"].clone();
    let (status, v) = h
        .set_tile(
            3,
            json!([{"slot": "click", "command": TOGGLE, "to": [south]}]),
        )
        .await;
    assert_eq!(status, 422, "{v}");
    assert!(
        (v["error"].as_str().unwrap()).starts_with("Touch Pure Flex 2 has the same tiles"),
        "{v}"
    );

    // what somebody wrote next to a tile stays
    let (status, v) = h
        .set_tile(2, json!([{"slot": "down", "command": NEXT_MOOD, "to": []}]))
        .await;
    assert_eq!(status, 200, "{v}");
    let source = h.file("licht.loxl").await;
    assert!(source.contains("\ttile 2( # the light\n"), "{source}");
}
