use std::collections::{BTreeMap, HashMap};

use loxone_config::form::Content;
use serde_json::json;

use super::settings::{self, Setting, SettingEdit};
use super::tests::{House, build, tiled};
use super::workspace::Compiled;
use super::*;

async fn start() -> House {
    build("127.0.0.1:0", Duration::ZERO, true).await
}

fn path(h: &House, slug: &str) -> String {
    format!("settings/{}", h.uuids[slug])
}

async fn view(h: &House, uuid: &str) -> Value {
    h.get(&format!("settings/{uuid}")).await
}

fn value(v: &Value, key: &str) -> Value {
    (v["settings"].as_array().unwrap().iter())
        .find(|s| s["key"] == key)
        .unwrap_or_else(|| panic!("no {key} in {v}"))["value"]
        .clone()
}

async fn listed(h: &House, name: &str) -> Value {
    let all = h.get("blocks").await;
    (all["blocks"].as_array().unwrap().iter())
        .find(|b| b["name"] == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .clone()
}

/// What the draft changes, in words.
async fn said(h: &House) -> String {
    let d = h.get("draft").await;
    assert_eq!(d["changes"]["other"], json!([]), "{d}");
    d["changes"]["groups"].to_string()
}

#[tokio::test]
async fn every_block_is_listed() {
    let h = start().await;
    let lamp = listed(&h, "Leselampe").await;
    assert_eq!(
        lamp,
        json!({
            "uuid": h.uuids["leselampe"], "name": "Leselampe", "kind": "Switch",
            "type": "PushButton", "group": "logic", "room": "Wohnzimmer",
            "takes": true, "gives": true,
        })
    );
    let room = listed(&h, "Küche").await;
    assert_eq!(
        (&room["group"], &room["kind"]),
        (&json!("place"), &json!("Room"))
    );
    let all = h.get("blocks").await;
    let types: Vec<&str> = (all["blocks"].as_array().unwrap().iter())
        .map(|b| b["type"].as_str().unwrap())
        .collect();
    for t in ["Page", "User", "UserGroup", "InputRef", "AutopilotRule"] {
        assert!(!types.contains(&t), "{t}");
    }
    h.ok(
        "PUT",
        &path(&h, "leselampe"),
        json!([{"key": ".title", "value": "Stehlampe"}]),
    )
    .await;
    assert_eq!(listed(&h, "Stehlampe").await["changed"], true);
}

#[tokio::test]
async fn a_block_gets_another_name_and_room() {
    let h = start().await;
    let edits = json!([
        {"key": ".title", "value": " Stehlampe "},
        {"key": ".room", "value": "Küche"},
        {"key": ".category", "value": "Beleuchtung"},
    ]);
    h.ok("PUT", &path(&h, "leselampe"), edits).await;
    let t = h.text().await;
    for line in [
        "leselampe = PushButton(\"Stehlampe\", Toggle: taste1.Q)",
        "leselampe.room = \"Küche\"",
        "leselampe.category = \"Beleuchtung\"",
    ] {
        assert!(t.contains(line), "{line}\n{t}");
    }
    let v = view(&h, &h.uuids["leselampe"]).await;
    assert_eq!(value(&v, ".room"), "Küche");
    assert_eq!(
        (&v["title"], &v["room"]),
        (&json!("Stehlampe"), &json!("Küche"))
    );
    let words = said(&h).await;
    for line in ["Name: Leselampe → Stehlampe", "Room: Wohnzimmer → Küche"] {
        assert!(words.contains(line), "{words}");
    }
    let s = h.store(false).await;
    assert_eq!(s["error"], Value::Null, "{s}");
}

#[tokio::test]
async fn a_room_and_a_mode_get_another_name() {
    let h = start().await;
    let all = h.get("blocks").await;
    // the room has a group for its rights, with the same name
    for (typ, name) in [("Place", "Wohnzimmer"), ("Mode", "Heizperiode")] {
        let b = (all["blocks"].as_array().unwrap().iter())
            .find(|b| b["type"] == typ && b["name"] == name)
            .unwrap();
        let path = format!("settings/{}", b["uuid"].as_str().unwrap());
        h.ok("PUT", &path, json!([{"key": ".title", "value": "Neu"}]))
            .await;
        assert!(said(&h).await.contains(&format!("Name: {name} → Neu")));
        h.ok("PUT", &path, json!([{"key": ".title", "value": name}]))
            .await;
    }
}

#[tokio::test]
async fn a_new_parameter_has_no_reserved_name() {
    let h = tiled(
        "
template Lampe(titel: string) -> (M: l.Mood)
\tl = LightController2(\"{titel}\", Step: 5)
end

eins = Lampe(titel: \"Lampe 1\")
zwei = Lampe(titel: \"Lampe 2\")
",
    )
    .await;
    let one = listed(&h, "Lampe 1").await;
    let path = format!("settings/{}", one["uuid"].as_str().unwrap());
    h.ok("PUT", &path, json!([{"key": "Step", "value": 8}]))
        .await;
    let files = h.get("draft").await["files"].to_string();
    for part in ["step_2: number = 5", "step_2: 8", "Step: step_2"] {
        assert!(files.contains(part), "{part}\n{files}");
    }
}

#[tokio::test]
async fn a_name_of_a_template_is_its_argument() {
    let h = start().await;
    h.ok(
        "PUT",
        &path(&h, "rollo_sued_jal"),
        json!([{"key": ".title", "value": "Balkon"}]),
    )
    .await;
    let t = h.text().await;
    assert!(t.contains("Rollo(titel: \"Balkon\", richtung: 180"), "{t}");
    assert_eq!(
        h.setting("rollo_west_jal", ".title").await["value"],
        "Rollo West"
    );
}

#[tokio::test]
async fn some_names_and_rooms_do_not_work() {
    let h = start().await;
    let path = path(&h, "leselampe");
    for (key, value, why) in [
        (".title", "  ", "It needs a name"),
        (".title", "eins\nzwei", "A name is one line"),
        (".title", "Lampe <1>", "Loxone Config would make this"),
        (".room", "Atlantis", "There is no Atlantis"),
    ] {
        h.refuses("PUT", &path, json!([{"key": key, "value": value}]), why)
            .await;
    }
    assert_eq!(h.get("draft").await["files"], json!({}));
}

#[tokio::test]
async fn a_right_is_for_one_block() {
    let h = start().await;
    let lamp = &h.uuids["leselampe"];
    let path = format!("settings/{lamp}/rights");
    let users = json!([{"kind": "group", "name": "Benutzer", "level": "home"}]);
    let before = view(&h, lamp).await["rights"].clone();
    assert_eq!(
        (&before["own"], &before["all"]),
        (&json!([]), &json!(["Vollzugriff"]))
    );
    h.ok("PUT", &path, users.clone()).await;
    assert_eq!(view(&h, lamp).await["rights"]["own"], users);
    assert!(said(&h).await.contains("Benutzer sees it: only at home"));
    assert_ne!(h.get("draft").await["delicate"], json!([]));
    let other = view(&h, &h.uuids["oeffner"]).await;
    assert_eq!(other["rights"]["own"], json!([]));
    h.refuses(
        "PUT",
        &path,
        json!([{"kind": "group", "name": "Vollzugriff", "level": "never"}]),
        "There is no single Vollzugriff",
    )
    .await;
    h.ok("PUT", &path, json!([])).await;
    assert_eq!(view(&h, lamp).await["rights"]["own"], json!([]));
    assert_eq!(h.get("draft").await["changes"]["groups"], json!([]));
}

#[tokio::test]
async fn whether_a_password_is_asked_for_needs_a_confirmation() {
    let h = start().await;
    let lamp = path(&h, "leselampe");
    h.ok("PUT", &lamp, json!([{"key": "Rating", "value": 3}]))
        .await;
    assert_eq!(h.get("draft").await["delicate"], json!([]));
    h.ok("PUT", &lamp, json!([{"key": "VisuPwd", "value": true}]))
        .await;
    let d = h.get("draft").await;
    assert_eq!(
        d["delicate"],
        json!(["Leselampe: Ask for the visualization password: off → on"])
    );
}

#[tokio::test]
async fn a_device_takes_its_inputs_along() {
    let h = start().await;
    let all = h.get("blocks").await;
    let all = all["blocks"].as_array().unwrap();
    let key = (all.iter())
        .find(|b| b["type"] == "TreeSensor" && b["device"].is_string())
        .unwrap();
    let device = (all.iter())
        .find(|b| b["type"] == "TreeDevice" && b["name"] == key["device"])
        .unwrap();
    let at = |b: &Value| format!("settings/{}", b["uuid"].as_str().unwrap());
    let to = |room: &str| json!([{"key": ".room", "value": room}]);
    h.ok("PUT", &at(device), to("Garage")).await;
    assert_eq!(value(&h.get(&at(key)).await, ".room"), "Garage");
    // also when the source says the room of the input
    h.ok("PUT", &at(key), to("Bad")).await;
    h.ok("PUT", &at(device), to("Küche")).await;
    assert_eq!(value(&h.get(&at(key)).await, ".room"), "Bad");
    h.ok("PUT", &at(key), to("Küche")).await;
    h.ok("PUT", &at(device), to("Garten")).await;
    assert_eq!(value(&h.get(&at(key)).await, ".room"), "Garten");
}

#[tokio::test]
async fn a_calendar_entry_says_its_days() {
    let h = start().await;
    // the operating mode it switches on has the same name
    let all = h.get("blocks").await;
    let entry = (all["blocks"].as_array().unwrap().iter())
        .find(|b| b["type"] == "CalendarEntry" && b["name"] == "Heizperiode")
        .unwrap();
    let v = view(&h, entry["uuid"].as_str().unwrap()).await;
    let facts = v["facts"].to_string();
    for line in [
        "Switches on: Heizperiode",
        "When: 1 October to 30 April every year",
    ] {
        assert!(facts.contains(line), "{facts}");
    }
}

#[tokio::test]
async fn icons_have_names() {
    let h = start().await;
    let all = h.get("icons").await;
    assert!(all.as_array().unwrap().contains(&json!("door-open")));
    assert_eq!(h.status("icons/no-such-icon").await, 404);
}

/// Another value that the setting takes.
fn another(s: &Setting) -> Option<Content> {
    let now = s.value.as_ref();
    let number = || match now {
        Some(Content::Number(n)) => *n,
        _ => 0.0,
    };
    Some(match s.kind {
        "switch" => Content::On(now != Some(&Content::On(true))),
        "clock" => Content::Number((number() + 61.0) % 1440.0),
        "stars" => Content::Number((number() + 1.0) % 6.0),
        "number" => {
            let fits = |n: &f64| s.min.is_none_or(|m| *n >= m) && s.max.is_none_or(|m| *n <= m);
            let n = number();
            (Content::Number)(
                [n + 2.0, n - 2.0, n + 0.5, n - 0.5]
                    .into_iter()
                    .find(fits)?,
            )
        }
        "choice" => {
            let other = |c: &&settings::Choice| Some(&c.value) != now;
            s.choices.iter().find(other)?.value.clone()
        }
        "icon" => {
            let all = loxone_config::icons::search("light");
            Content::Text(all.first()?.to_string())
        }
        _ => {
            let text: String = "loxli \"Test\" & (x)"
                .chars()
                .take(s.length.unwrap_or(99))
                .collect();
            Content::Text(text)
        }
    })
}

/// What a change of a setting does, and what the page says about it.
fn change(open: &dyn Fn() -> Workspace, c: &Compiled, uuid: &str, s: &Setting) -> Result<()> {
    let names = HashMap::new();
    let value = another(s).context("no other value")?;
    let mut ws = open();
    let edit = SettingEdit {
        key: s.key.clone(),
        value: value.clone(),
        all: false,
    };
    settings::edit(&mut ws, c, uuid, &[edit])?;
    let after = ws.compile()?;
    let v = settings::view(&after.doc, Some((&ws, &after)), uuid, &names)?;
    let new = (v.settings.iter().find(|x| x.key == s.key)).context("it is gone")?;
    let near = |a: &Option<Content>, b: &Option<Content>| match (a, b) {
        (Some(Content::Number(a)), Some(Content::Number(b))) => (a - b).abs() < 1e-6,
        (a, b) => a == b,
    };
    if !near(&new.value, &Some(value)) || !near(&new.was, &s.value) && s.value.is_some() {
        bail!("reads {:?}, was {:?}", new.value, new.was);
    }
    let said = moods::changes(&after, &names)?;
    if said.groups.len() != 1 || !said.other.is_empty() {
        bail!("is said as {}", json!(said));
    }
    Ok(())
}

/// Tries every setting of every kind of block of a real project: LOX_PROJECT
/// is its lox.toml, LOX_EACH how many blocks of each kind, LOX_TYPE one kind.
/// A process compiles one draft at a time, so LOX_PART=2/6 takes the second of
/// six parts.
#[test]
#[ignore]
fn every_setting_of_every_kind() {
    let file = PathBuf::from(std::env::var("LOX_PROJECT").unwrap());
    let each: usize = (std::env::var("LOX_EACH").ok()).map_or(1, |n| n.parse().unwrap());
    let only = std::env::var("LOX_TYPE").ok();
    let open = || Workspace::open(&file, &Draft::default()).unwrap();
    let ws = open();
    let t = std::time::Instant::now();
    let c = ws.compile().unwrap();
    println!("compiled in {:?}", t.elapsed());
    let logic = crate::logic::Logic::parse(&c.doc.to_bytes()).unwrap();
    let names = HashMap::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut work = Vec::new();
    let (mut fixed, mut connected, mut closed) = (0, 0, 0);
    for b in blocks::all(&c.doc, None, &logic, &names) {
        if only.as_ref().is_some_and(|t| *t != b.typ) {
            continue;
        }
        let v = settings::view(&c.doc, Some((&ws, &c)), &b.uuid, &names).unwrap();
        if !v.editable {
            closed += 1;
            continue;
        }
        let n = seen
            .entry(format!("{} {}", b.typ, v.slug.is_some()))
            .or_default();
        if *n == each {
            continue;
        }
        *n += 1;
        for s in v.settings {
            match (s.fixed, s.connected) {
                (true, _) => fixed += 1,
                (_, true) => connected += 1,
                _ => work.push((b.uuid.clone(), b.typ.clone(), s)),
            }
        }
    }
    if let Ok(part) = std::env::var("LOX_PART") {
        let (n, of) = part.split_once('/').unwrap();
        let (n, of): (usize, usize) = (n.parse().unwrap(), of.parse().unwrap());
        let mut i = 0;
        work.retain(|_| {
            i += 1;
            i % of == n % of
        });
    }
    println!(
        "{} settings of {} kinds; {fixed} fixed, {connected} connected, {closed} blocks closed",
        work.len(),
        seen.len()
    );
    let next = std::sync::atomic::AtomicUsize::new(0);
    let bad = Mutex::new(Vec::new());
    let t = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..12 {
            scope.spawn(|| {
                while let Some((uuid, typ, s)) =
                    work.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    if let Err(e) = change(&open, &c, uuid, s) {
                        let line = format!("{typ}.{} ({}): {e:#}", s.key, s.kind);
                        bad.lock().unwrap().push(line);
                    }
                }
            });
        }
    });
    println!("tried in {:?}", t.elapsed());
    let mut bad = bad.into_inner().unwrap();
    bad.sort();
    for b in &bad {
        println!("{b}");
    }
    assert!(
        bad.is_empty(),
        "{} of {} do not work",
        bad.len(),
        work.len()
    );
}

#[tokio::test]
async fn a_setting_says_what_loxone_config_calls_it() {
    let h = start().await;
    let v = view(&h, super::tests::LIGHT).await;
    let stays = (v["settings"].as_array().unwrap().iter())
        .find(|s| s["key"] == "MotionExtend")
        .unwrap();
    assert_eq!(stays["loxone"], "Moet");
}
