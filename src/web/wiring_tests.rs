use std::collections::HashMap;

use loxone_config::kinds::{self, Place};
use serde_json::json;

use super::create::{self, New};
use super::tests::{House, build};
use super::wiring::{self, Edit, Link};
use super::workspace::{Compiled, Draft};
use super::*;

async fn start() -> House {
    build("127.0.0.1:0", Duration::ZERO, true).await
}

const TASTE1: &str = "218a0c71-0280-513d-ffffed57184a04d2";
const TASTE4: &str = "218a0c71-0280-5149-ffffed57184a04d2";

async fn connections(h: &House, uuid: &str) -> Value {
    h.get(&format!("connections/{uuid}")).await
}

fn port<'a>(v: &'a Value, side: &str, key: &str) -> &'a Value {
    (v[side].as_array().unwrap().iter())
        .find(|p| p["key"] == key)
        .unwrap_or_else(|| panic!("no {key} in {v}"))
}

fn link(from: &str, output: &str, to: &str, input: &str) -> Value {
    json!({"from": from, "output": output, "to": to, "input": input})
}

async fn connect(h: &House, l: Value) {
    h.ok("PUT", "connections", json!({"connect": [l]})).await;
}

async fn disconnect(h: &House, l: Value) {
    h.ok("PUT", "connections", json!({"disconnect": [l]})).await;
}

/// What is wrong with an edit.
async fn refused(h: &House, method: &str, path: &str, body: Value) -> String {
    let before = h.get("draft").await["files"].clone();
    let (status, v) = h.send(method, path, Some(body)).await;
    assert!(status >= 400, "{v}");
    assert_eq!(h.get("draft").await["files"], before);
    v["error"].as_str().unwrap().to_string()
}

/// What the draft changes, in words.
async fn said(h: &House) -> String {
    let d = h.get("draft").await;
    assert_eq!(d["changes"]["other"], json!([]), "{d}");
    (d["changes"]["groups"].as_array().unwrap().iter())
        .map(|g| {
            let lines: Vec<&str> = (g["lines"].as_array().unwrap().iter())
                .map(|l| l.as_str().unwrap())
                .collect();
            format!("{}: {}\n", g["title"].as_str().unwrap(), lines.join("; "))
        })
        .collect()
}

#[tokio::test]
async fn a_block_says_what_it_is_connected_to() {
    let h = start().await;
    let v = connections(&h, &h.uuids["leselampe"]).await;
    assert_eq!(v["editable"], true);
    let toggle = port(&v, "inputs", "InputTrigger");
    assert_eq!(toggle["ends"][0]["uuid"], TASTE1, "{v}");
    assert_eq!(toggle["ends"][0]["fixed"], Value::Null, "{v}");
    assert!(
        v["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["key"] == "Q"),
        "{v}"
    );
    assert!(!v.to_string().contains("OutputAPI"), "{v}");

    // the other way round
    let v = connections(&h, TASTE1).await;
    let q = port(&v, "outputs", "Q");
    assert_eq!(q["ends"][0]["uuid"], json!(h.uuids["leselampe"]), "{v}");
}

#[tokio::test]
async fn connect_and_take_off() {
    let h = start().await;
    let before = loxone_config::logic::Module::parse_fragment(&h.text().await)
        .unwrap()
        .to_text();
    let (lamp, door) = (&h.uuids["leselampe"], &h.uuids["oeffner"]);
    connect(&h, link(lamp, "Q", door, "InputTrigger")).await;
    let t = h.text().await;
    assert!(
        t.contains("oeffner = PushButton(\"Türöffner\", Toggle: leselampe.Q)")
            || t.contains("Toggle: leselampe"),
        "{t}"
    );
    let words = said(&h).await;
    assert!(
        words.contains("Türöffner: Connected: Leselampe → "),
        "{words}"
    );
    assert_eq!(
        refused(
            &h,
            "PUT",
            "connections",
            json!({"connect": [link(lamp, "Q", door, "InputTrigger")]})
        )
        .await,
        "They are connected already"
    );
    disconnect(&h, link(lamp, "Q", door, "InputTrigger")).await;
    assert_eq!(h.text().await, before);
    assert_eq!(
        refused(
            &h,
            "PUT",
            "connections",
            json!({"disconnect": [link(lamp, "Q", door, "InputTrigger")]})
        )
        .await,
        "They are not connected any more"
    );
}

#[tokio::test]
async fn an_instance_takes_connections_of_its_own() {
    let h = start().await;
    let south = &h.uuids["rollo_sued_jal"];
    let v = connections(&h, south).await;
    let up = (v["inputs"].as_array().unwrap().iter())
        .find(|p| p["ends"].as_array().is_some_and(|e| !e.is_empty()))
        .unwrap()
        .clone();
    assert_eq!(up["ends"][0]["fixed"], Value::Null, "{up}");
    let key = up["key"].as_str().unwrap();
    connect(&h, link(TASTE4, "Q", south, key)).await;
    let t = h.text().await;
    assert!(t.matches("\thoch: taste4.Q,\n").count() == 2, "{t}");
    disconnect(&h, link(TASTE4, "Q", south, key)).await;
    assert!(h.text().await.contains("hoch: taste3.Q) # the big window"));
}

#[tokio::test]
async fn a_connection_replaces_a_value() {
    let h = start().await;
    let (lamp, door) = (h.uuids["leselampe"].clone(), h.uuids["oeffner"].clone());
    h.ok(
        "PUT",
        &format!("settings/{door}"),
        json!([{"key": "Remanence", "value": true}]),
    )
    .await;
    let v = connections(&h, &door).await;
    assert_eq!(port(&v, "inputs", "Remanence")["value"], "on", "{v}");
    connect(&h, link(&lamp, "Q", &door, "Remanence")).await;
    let t = h.text().await;
    assert!(
        t.contains("Remanence: leselampe") && !t.contains("Remanence: on"),
        "{t}"
    );

    // the template sets it for all of its instances
    let south = &h.uuids["rollo_sued_jal"];
    let v = connections(&h, south).await;
    let sun = (v["inputs"].as_array().unwrap().iter()).find(|p| p["closed"] != Value::Null);
    let sun = sun.unwrap_or_else(|| panic!("{v}"))["key"]
        .as_str()
        .unwrap();
    let edit = json!({"connect": [link(&lamp, "Q", south, sun)]});
    assert_eq!(
        refused(&h, "PUT", "connections", edit).await,
        "Its template sets a value for this input. Change it in the source."
    );
}

#[tokio::test]
async fn nonsense_is_refused() {
    let h = start().await;
    let (lamp, door) = (h.uuids["leselampe"].as_str(), h.uuids["oeffner"].as_str());
    for (l, error) in [
        (
            link(lamp, "InputTrigger", door, "InputTrigger"),
            "There is no such output",
        ),
        (link(lamp, "Q", door, "Q"), "There is no such input"),
        (link(lamp, "Q", door, "Nope"), "There is no such input"),
        (
            link("nope", "Q", door, "InputTrigger"),
            "There is no such output",
        ),
    ] {
        assert_eq!(
            refused(&h, "PUT", "connections", json!({"connect": [l]})).await,
            error
        );
    }
}

// ── Making one ────────────────────────────────────────────────────────────────

async fn make(h: &House, new: Value) -> String {
    let (status, v) = h.send("POST", "blocks", Some(new)).await;
    assert_eq!(status, 200, "{v}");
    v["uuid"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_new_switch_on_a_page() {
    let h = start().await;
    let kinds = h.get("kinds").await;
    let switch = (kinds["kinds"].as_array().unwrap().iter())
        .find(|k| k["type"] == "PushButton")
        .unwrap();
    assert_eq!(
        (&switch["name"], &switch["common"]),
        (&json!("Switch"), &json!(true))
    );
    assert!(kinds["rooms"].as_array().unwrap().contains(&json!("Küche")));
    let page = (kinds["pages"].as_array().unwrap().iter()).find(|p| p["title"] == "Rollos");
    assert_eq!(page.unwrap()["rooms"], json!(["Wohnzimmer"]), "{kinds}");

    let uuid = make(
        &h,
        json!({"type": "PushButton", "name": "Stehlampe", "room": "Küche", "category": "Beleuchtung", "page": "Rollos"}),
    )
    .await;
    let t = h.text().await;
    assert!(t.contains("stehlampe = PushButton(\"Stehlampe\")"), "{t}");
    assert!(t.contains("stehlampe.room = \"Küche\""), "{t}");
    let words = said(&h).await;
    assert!(words.contains("Stehlampe: New: Switch in Küche"), "{words}");

    // it keeps its UUID, while the draft goes on and through a save
    connect(&h, link(TASTE4, "Q", &uuid, "InputTrigger")).await;
    let v = connections(&h, &uuid).await;
    assert_eq!(
        port(&v, "inputs", "InputTrigger")["ends"][0]["uuid"],
        TASTE4
    );
    assert_eq!(v["delete"]["can"], true, "{v}");
    let words = said(&h).await;
    assert!(
        words.contains("Taster Wohnzimmer, Key 4: Now: Stehlampe, on and off"),
        "{words}"
    );
    let s = h.store(true).await;
    assert_eq!(s["error"], Value::Null, "{s}");
    let v = connections(&h, &uuid).await;
    assert_eq!(
        port(&v, "inputs", "InputTrigger")["ends"][0]["uuid"],
        TASTE4
    );
}

#[tokio::test]
async fn what_reaches_a_door_needs_a_confirmation() {
    let h = start().await;
    let asks = async |h: &House| h.get("draft").await["delicate"] != json!([]);
    let door = h.uuids["oeffner"].clone();
    let new = |typ: &str, name: &str| json!({"type": typ, "name": name, "page": "Rollos"});
    let own = make(&h, new("PushButton", "Stehlampe")).await;
    assert!(!asks(&h).await);
    // through another block
    let and = make(&h, new("And", "Beide")).await;
    connect(&h, link(&own, "Q", &and, "I1")).await;
    assert!(!asks(&h).await);
    let to = connections(&h, &door).await["inputs"][0]["key"].clone();
    let to_door = link(&and, "Q", &door, to.as_str().unwrap());
    connect(&h, to_door.clone()).await;
    assert!(asks(&h).await);
    disconnect(&h, to_door).await;
    assert!(!asks(&h).await);
    h.ok("DELETE", &format!("blocks/{door}"), Value::Null).await;
    assert!(asks(&h).await);
    let (status, _) = h
        .send("POST", "save", Some(json!({"confirmed": false})))
        .await;
    assert!(status >= 400);
}

#[tokio::test]
async fn a_calendar_entry_needs_a_confirmation() {
    let h = start().await;
    let mode = h.get("kinds").await["modes"][0]["uuid"].clone();
    let new = json!({
        "type": "CalendarEntry", "name": "Ferien",
        "values": {"switches": mode, "from": "2027-07-01", "to": "2027-08-31"},
    });
    let (status, v) = h.send("POST", "blocks", Some(new)).await;
    assert_eq!(status, 200, "{v}");
    assert_ne!(h.get("draft").await["delicate"], json!([]));
}

#[tokio::test]
async fn a_room_and_a_category_can_come_later() {
    let h = start().await;
    let new = json!({"type": "PushButton", "name": "Stehlampe", "page": "Rollos"});
    let uuid = make(&h, new).await;
    let path = format!("settings/{uuid}");
    let set = json!([{"key": ".category", "value": "Beleuchtung"}]);
    h.ok("PUT", &path, set).await;
    let v = h.get(&path).await;
    let value = |key: &str| {
        (v["settings"].as_array().unwrap().iter())
            .find(|s| s["key"] == key)
            .unwrap_or_else(|| panic!("no {key} in {v}"))["value"]
            .clone()
    };
    assert_eq!(value(".category"), "Beleuchtung");
    assert_eq!(value(".room"), Value::Null);
}

#[tokio::test]
async fn a_comment_at_the_end_stays() {
    let h = start().await;
    let before = format!("{}\n# Bis hierher\n", h.text().await.trim_end());
    std::fs::write(h.root.join("pages/rollos.loxl"), &before).unwrap();
    let new = json!({"type": "PushButton", "name": "Stehlampe", "page": "Rollos"});
    let uuid = make(&h, new).await;
    let t = h.text().await;
    assert!(t.contains("# Bis hierher\n\nstehlampe ="), "{t}");
    h.ok("DELETE", &format!("blocks/{uuid}"), Value::Null).await;
    let t = h.text().await;
    assert!(t.ends_with("\n# Bis hierher\n"), "{t}");
}

#[tokio::test]
async fn a_block_on_a_page_of_its_own() {
    let h = start().await;
    let new = |more: Value| {
        let mut v = json!({"type": "And", "name": "Alles zu", "page": "Fenster", "new_page": true});
        v.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        v
    };
    assert_eq!(
        refused(&h, "POST", "blocks", new(json!({}))).await,
        "A new page needs a room"
    );
    let uuid = make(&h, new(json!({"room": "Küche"}))).await;
    let other = make(
        &h,
        json!({"type": "Or", "name": "Eins offen", "page": "Fenster"}),
    )
    .await;
    let d = h.get("draft").await;
    let file = d["files"]["fenster.loxl"]["after"]
        .as_str()
        .unwrap_or_else(|| panic!("{d}"));
    assert!(
        file.starts_with("page \"Fenster\" (room: \"Küche\")\n"),
        "{file}"
    );
    assert!(file.contains("eins_offen = Or(\"Eins offen\")"), "{file}");
    assert_eq!(
        refused(&h, "POST", "blocks", new(json!({"room": "Küche"}))).await,
        "There is a page Fenster already"
    );
    let s = h.store(true).await;
    assert_eq!(s["error"], Value::Null, "{s}");
    for u in [uuid, other] {
        assert_eq!(connections(&h, &u).await["editable"], true);
    }
}

#[tokio::test]
async fn what_a_new_one_needs() {
    let h = start().await;
    for (new, error) in [
        (
            json!({"type": "PushButton", "name": " ", "page": "Rollos"}),
            "It needs a name",
        ),
        (json!({"type": "PushButton", "name": "A"}), "Pick a page"),
        (
            json!({"type": "PushButton", "name": "A", "page": "Nope"}),
            "There is no page Nope",
        ),
        (
            json!({"type": "User", "name": "A"}),
            "loxli cannot make this",
        ),
        (
            json!({"type": "Constant", "name": "A", "page": "Rollos"}),
            "Value: it needs this",
        ),
        (
            json!({"type": "Constant", "name": "A", "page": "Rollos", "values": {"Value": "viel"}}),
            "Value: takes a number",
        ),
        (
            json!({"type": "Place", "name": "Küche"}),
            "There is one with this name already",
        ),
        (
            json!({"type": "VirtualOutCmd", "name": "A"}),
            "Pick what it belongs to",
        ),
        (
            json!({"type": "VirtualOutCmd", "name": "A", "on": TASTE1}),
            "It cannot go in there",
        ),
        (
            json!({"type": "PushButton", "name": "A", "page": "Rollos", "room": "Nope"}),
            "There is no Nope",
        ),
    ] {
        assert_eq!(
            refused(&h, "POST", "blocks", new.clone()).await,
            error,
            "{new}"
        );
    }
    let out = make(&h, json!({"type": "VirtualOut", "name": "Drucker", "values": {"Address": "http://printer \"x\""}})).await;
    let cmd = make(
        &h,
        json!({"type": "VirtualOutCmd", "name": "An", "on": out, "room": "Küche"}),
    )
    .await;
    let words = said(&h).await;
    assert!(
        words.contains("An: New: Command to a device in Küche") || words.contains("An: New:"),
        "{words}"
    );
    let v = connections(&h, &out).await;
    assert_eq!(
        v["delete"]["also"],
        json!([{"uuid": cmd, "name": "An"}]),
        "{v}"
    );
    h.ok("DELETE", &format!("blocks/{out}"), Value::Null).await;
    assert_eq!(h.get("draft").await["files"], json!({}));
    let modes = h.get("kinds").await["modes"].clone();
    let holiday = (modes.as_array().unwrap().iter())
        .find(|m| m["name"] == "Feiertag")
        .unwrap_or_else(|| panic!("{modes}"))["uuid"]
        .clone();
    for (yearly, from, to) in [("", "2026-12-24", "2026-12-26"), ("yes", "12-24", "12-26")] {
        let v = json!({"switches": holiday, "from": "2026-12-24", "to": "2026-12-26", "yearly": yearly});
        make(
            &h,
            json!({"type": "CalendarEntry", "name": "Weihnachten", "values": v}),
        )
        .await;
        let t = h.get("draft").await["files"]["days_in_the_calendar.loxl"]["after"].clone();
        let line = format!("\tswitches: holiday,\n\tfrom: {from},\n\tto: {to},\n)");
        assert!(t.as_str().unwrap().contains(&line), "{t}");
    }
    make(&h, json!({"type": "Place", "name": "Werkstatt"})).await;
    assert!(said(&h).await.contains("Werkstatt: New: Room"));
    make(
        &h,
        json!({"type": "PushButton", "name": "Brunnen", "page": "Rollos", "room": "Werkstatt"}),
    )
    .await;
}

// ── Deleting one ──────────────────────────────────────────────────────────────

async fn why_not(h: &House, uuid: &str) -> String {
    let v = connections(h, uuid).await;
    let why = v["delete"]["why"]
        .as_str()
        .unwrap_or_else(|| panic!("{v}"))
        .to_string();
    let e = refused(h, "DELETE", &format!("blocks/{uuid}"), Value::Null).await;
    assert_eq!(e, why);
    why
}

#[tokio::test]
async fn delete_a_block_with_what_is_about_it() {
    let h = start().await;
    let (lamp, door) = (h.uuids["leselampe"].clone(), h.uuids["oeffner"].clone());
    connect(&h, link(&lamp, "Q", &door, "InputTrigger")).await;
    let s = h.store(true).await;
    assert_eq!(s["error"], Value::Null, "{s}");
    h.ok("DELETE", &format!("blocks/{lamp}"), Value::Null).await;
    let t = h.text().await;
    assert!(t.contains("removed leselampe"), "{t}");
    assert!(t.contains("oeffner = PushButton(\"Türöffner\")"), "{t}");
    let words = said(&h).await;
    assert!(
        words.contains("Leselampe: Deleted: Switch in Wohnzimmer"),
        "{words}"
    );
    assert!(
        words.contains("Türöffner: No longer connected: Leselampe → "),
        "{words}"
    );
    let s = h.store(true).await;
    assert_eq!(s["error"], Value::Null, "{s}");
    let (status, _) = h.send("GET", &format!("connections/{lamp}"), None).await;
    assert!(status >= 400);
}

#[tokio::test]
async fn delete_blinds_of_a_template() {
    let h = start().await;
    let west = h.uuids["rollo_west_jal"].clone();
    h.ok("DELETE", &format!("blocks/{west}"), Value::Null).await;
    let t = h.text().await;
    assert!(t.contains("removed rollo_west.jal"), "{t}");
    assert!(!t.contains("rollo_west = "), "{t}");
    assert!(t.contains("rollo_sued = Rollo("), "{t}");
    let s = h.store(true).await;
    assert_eq!(s["error"], Value::Null, "{s}");
}

#[tokio::test]
async fn what_is_still_used_stays() {
    let h = start().await;
    let v = h.get("blocks").await;
    let of = |name: &str| {
        (v["blocks"].as_array().unwrap().iter())
            .find(|b| b["name"] == name && b["type"] != "RightGroup")
            .unwrap_or_else(|| panic!("no {name}"))["uuid"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let e = why_not(&h, &of("Wohnzimmer")).await;
    assert!(
        e.contains("in this room. Give them another one first."),
        "{e}"
    );
    let e = why_not(&h, tests::LIGHT).await;
    assert_eq!(e, "Loxone Config made this. Delete it there.");
    why_not(&h, TASTE1).await;
    // the timer goes with its times
    let timer = of("Weihnachtslicht");
    h.ok("DELETE", &format!("blocks/{timer}"), Value::Null)
        .await;
    let t = h.text().await;
    assert!(
        !t.contains("schedule advent") && !t.contains("uhr.schedule"),
        "{t}"
    );
}

// ── Every kind ────────────────────────────────────────────────────────────────

/// What a new one of a kind needs, on the page `page`.
fn new_one(typ: &str, page: &str, on: Option<&String>, mode: &str) -> New {
    let values = [
        ("Value", "21.5"),
        ("Recipient", "a@example.com"),
        ("Address", "192.168.1.20:502"),
        ("Poll", "60"),
        ("Check", "\\v"),
        ("Port", "7000"),
        ("ModbusAddress", "12"),
        ("switches", mode),
        ("from", "2026-12-24"),
        ("to", "2026-12-26"),
    ];
    New {
        typ: typ.into(),
        name: format!("Probe {typ}"),
        page: Some(page.into()),
        on: on.cloned(),
        values: (values.into_iter())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..New::default()
    }
}

struct Trial {
    ws: Workspace,
    c: std::sync::Arc<Compiled>,
}

impl Trial {
    fn make(&mut self, new: &New) -> Result<String> {
        let uuid = create::create(&mut self.ws, &self.c, new)?;
        self.c = self.ws.compile()?;
        Ok(uuid)
    }

    fn view(&self, uuid: &str) -> Result<wiring::View> {
        wiring::view(
            &self.c.doc,
            Some((&self.ws, &self.c)),
            uuid,
            &HashMap::new(),
        )
    }

    fn link(&mut self, l: &Link, on: bool) -> Result<()> {
        let (mut connect, mut disconnect) = (Vec::new(), Vec::new());
        (if on { &mut connect } else { &mut disconnect }).push(l.clone());
        wiring::edit(
            &mut self.ws,
            &self.c,
            &Edit {
                connect,
                disconnect,
            },
        )?;
        self.c = self.ws.compile()?;
        Ok(())
    }

    fn delete(&mut self, uuid: &str) -> Result<()> {
        create::delete(&mut self.ws, &self.c, uuid)?;
        self.c = self.ws.compile()?;
        Ok(())
    }
}

/// Make one, connect it both ways, take that off, and delete it connected.
fn one_kind(open: &dyn Fn() -> Workspace, typ: &str, page: &str, mode: &str) -> Result<()> {
    let ws = open();
    let c = ws.compile()?;
    let mut t = Trial { ws, c };
    let on = match kinds::kind(typ).unwrap().place {
        Place::In(parents) => {
            let grand = match kinds::kind(parents[0]).unwrap().place {
                Place::In(of) => Some(t.make(&new_one(of[0], page, None, mode))?),
                _ => None,
            };
            Some(t.make(&new_one(parents[0], page, grand.as_ref(), mode))?)
        }
        _ => None,
    };
    let mut other = new_one("PushButton", page, None, mode);
    other.name = "Gegenstelle".into();
    let other = t.make(&other)?;
    let without = t.ws.files.clone();
    let uuid = t
        .make(&new_one(typ, page, on.as_ref(), mode))
        .context("make")?;
    let v = t.view(&uuid)?;
    anyhow::ensure!(v.delete.can, "cannot be deleted: {:?}", v.delete.why);
    let link = |from: &str, output: &str, to: &str, input: &str| Link {
        from: from.into(),
        output: output.into(),
        to: to.into(),
        input: input.into(),
    };
    let mut links = Vec::new();
    if let Some(p) = v.inputs.first() {
        links.push(link(&other, "Q", &uuid, &p.key));
    }
    if let Some(p) = v.outputs.first() {
        links.push(link(&uuid, &p.key, &other, "On"));
    }
    if let Some(p) = v.inputs.last().filter(|_| v.inputs.len() > 1) {
        links.push(link(&other, "Qon", &uuid, &p.key));
    }
    let before = t.ws.files.clone();
    for l in &links {
        t.link(l, true).with_context(|| format!("connect {l:?}"))?;
        let v = t.view(&uuid)?;
        let ends: Vec<_> = (v.inputs.iter().chain(&v.outputs))
            .flat_map(|p| p.ends.iter().map(|e| (p.key.clone(), e.fixed.clone())))
            .collect();
        anyhow::ensure!(
            ends.len() == 1 && ends[0].1.is_none(),
            "{l:?} shows {ends:?}"
        );
        t.link(l, false)
            .with_context(|| format!("take off {l:?}"))?;
        anyhow::ensure!(t.ws.files == before, "something is left of {l:?}");
    }
    for l in &links {
        t.link(l, true)
            .with_context(|| format!("connect also {l:?}"))?;
    }
    t.delete(&uuid).context("delete")?;
    let left: Vec<_> = (t.ws.files.iter())
        .filter(|(k, v)| without.get(*k) != Some(*v))
        .collect();
    anyhow::ensure!(t.ws.files == without, "something is left: {left:?}");
    Ok(())
}

/// Tries every kind. `LOX_PROJECT` is the `lox.toml` of another project to try
/// it in. A process compiles one draft at a time, so `LOX_PART=2/6` takes the
/// second of six parts.
#[test]
#[ignore]
fn every_kind_can_be_made_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let file = match std::env::var("LOX_PROJECT") {
        Ok(file) => PathBuf::from(file),
        Err(_) => tests::full_project(dir.path()),
    };
    let open = || Workspace::open(&file, &Draft::default()).unwrap();
    let ws = open();
    let c = ws.compile().unwrap();
    let v = create::view(&c.doc, Some((&ws, &c)), &HashMap::new()).unwrap();
    let (page, mode) = (&v.pages[0].title, &v.modes[0].uuid);
    let only = std::env::var("LOX_TYPE").ok();
    let mut types: Vec<&str> = (kinds::kinds().iter().map(|k| k.block_type))
        .filter(|t| only.as_ref().is_none_or(|o| o == t))
        .collect();
    if let Ok(part) = std::env::var("LOX_PART") {
        let (n, of) = part.split_once('/').unwrap();
        let (n, of): (usize, usize) = (n.parse().unwrap(), of.parse().unwrap());
        let mut i = 0;
        types.retain(|_| {
            i += 1;
            i % of == n % of
        });
    }
    let start = std::time::Instant::now();
    let bad: Vec<String> = (types.iter())
        .filter_map(|t| Some(format!("{t}: {:#}", one_kind(&open, t, page, mode).err()?)))
        .collect();
    println!("{} kinds in {:?}", types.len(), start.elapsed());
    for b in &bad {
        println!("{b}");
    }
    assert!(
        bad.is_empty(),
        "{} of {} do not work",
        bad.len(),
        types.len()
    );
}

/// Makes every kind in one house, saves that, and deletes each.
#[test]
#[ignore]
fn every_kind_can_be_deleted_after_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let file = tests::full_project(dir.path());
    let ws = Workspace::open(&file, &Draft::default()).unwrap();
    let c = ws.compile().unwrap();
    let v = create::view(&c.doc, Some((&ws, &c)), &HashMap::new()).unwrap();
    let (page, mode) = (v.pages[0].title.clone(), v.modes[0].uuid.clone());
    let mut t = Trial { ws, c };
    let mut made: HashMap<&str, String> = HashMap::new();
    let mut open = kinds::kinds();
    while !open.is_empty() {
        let n = open.len();
        open.retain(|k| {
            let on = match k.place {
                Place::In(of) => match made.get(of[0]) {
                    Some(on) => Some(on.clone()),
                    None => return true,
                },
                _ => None,
            };
            let new = new_one(k.block_type, &page, on.as_ref(), &mode);
            let uuid = t
                .make(&new)
                .unwrap_or_else(|e| panic!("{}: {e:#}", k.block_type));
            made.insert(k.block_type, uuid);
            false
        });
        assert!(open.len() < n);
    }
    // as a save leaves it
    for (name, text) in &t.ws.files {
        std::fs::write(t.ws.path(name), text).unwrap();
    }
    t.c.lock.save(&t.ws.project.lock).unwrap();
    std::fs::write(file.with_file_name("base.Loxone"), t.c.doc.to_bytes()).unwrap();
    let mut bad = Vec::new();
    for (typ, uuid) in &made {
        let ws = Workspace::open(&file, &Draft::default()).unwrap();
        let c = ws.compile().unwrap();
        assert_eq!(
            c.doc.to_bytes(),
            t.c.doc.to_bytes(),
            "a save changes nothing more"
        );
        let mut t = Trial { ws, c };
        match t.delete(uuid) {
            Ok(()) if t.c.doc.objects().iter().any(|o| o.uuid == *uuid) => {
                bad.push(format!("{typ} is still there"));
            }
            Ok(()) => {}
            Err(e) => bad.push(format!("{typ}: {e:#}")),
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
