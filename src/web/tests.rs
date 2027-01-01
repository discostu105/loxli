//! Changing and saving, against a Miniserver in memory.

mod ai;
pub(super) mod english;
pub(super) mod flex;
mod numbers;
mod operation;
mod people;
mod user_groups;

use super::*;
use loxone_config::archive;
use std::path::Path as FsPath;

use crate::livelearn::tests as livelearn;

mod editor;

pub(super) const LIGHT: &str = "21892800-0000-0065-ffff000000000001";
const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/crates/loxone-config/examples");

const SOURCE: &str = "page \"Licht Wohnzimmer\"

extern licht = LightController2(title: \"Licht Wohnzimmer\")

# what we use in the evening
moods abend
\t\"Viel Licht\": all on, AQ2 rgb(100, 100, 100)
\t\"Lesen\": AQ1 on, AQ2 rgb(100, 90, 70) # bright
\t\"Abendlicht\": AQ2 rgb(100, 60, 20)
\t\"Kino\": AQ2 rgb(0, 0, 15)
end

licht.moods = abend
";

/// Blinds, switches and automations.
pub(super) const EXTRA: &str = r#"page "Rollos" (room: "Wohnzimmer")

extern taste1 = TreeSensor(uuid: "218a0c71-0280-513d-ffffed57184a04d2")
extern taste3 = TreeSensor(uuid: "218a0c71-0280-5145-ffffed57184a04d2")
extern taste4 = TreeSensor(uuid: "218a0c71-0280-5149-ffffed57184a04d2")

template Rollo(titel: string, richtung: number, hoch: input, runter: input) -> (Q: jal.Position)
	jal = AutoJalousie(
		"{titel}",
		TriggerUp: hoch,
		TriggerDown: runter,
		Dir: richtung,
		OpenTime: 45s,
		CloseTime: 45s,
		AutoShadeEnd: 1,
		AutoShadeMode: 1,
		Sun: on,
	)
end

rollo_sued = Rollo(titel: "Rollo Süd", richtung: 180, hoch: taste3.Q) # the big window
rollo_west = Rollo(titel: "Rollo West", richtung: 270, hoch: [taste3.Q, taste4.Q])

leselampe = PushButton("Leselampe", Toggle: taste1.Q)
oeffner = PushButton("Türöffner")
nicht = Not(In: taste4.Q)

# only for the weekend
rule abends "Leselampe am Abend"
	active
	when weekday weekend
	when time 19:30
	then licht on
end

uhr = DayTimer("Weihnachtslicht")

schedule advent
	weekdays 06:00-07:30, 17:00-22:30
	weekend 08:00-23:00
end

uhr.schedule = advent
"#;

/// A rule of the app, as the program file has it.
fn rule_xml(n: u8, name: &str) -> String {
    let uuid = format!("20977539-0091-1f{n:02x}-ffff504f94112233");
    let apc = json!({
        "type": 1, "id": uuid, "active": true, "activeIfValid": true, "name": name,
        "description": "", "operator": 3, "invalid": false,
        "eventGroups": [{"operator": 1, "events": [{"type": 5, "descID": 272001, "id": 272,
            "value": 540, "operator": 1, "forceEdge": false}]}],
        "actions": [{"type": 0, "descID": 342101, "id": LIGHT, "command": "on"}],
    });
    format!(
        "<C Type=\"AutopilotRule\" V=\"178\" U=\"{uuid}\" Title=\"{name}\" Px=\"5952\" Py=\"768\" Px2=\"8640\" Py2=\"1656\" Nio=\"1\" APC=\"{}\" STA=\"1\" ref=\"15ea0aa4-0206-3a35-ffffed57184a04d2\"><Co K=\"InputTrigger\" U=\"20977539-0091-1f{n:02x}-00ff504f94112233\"/><IoData></IoData></C>",
        apc.to_string().replace('"', "&quot;")
    )
}

/// Add [`EXTRA`] to a project, as if it had been saved.
fn extend(root: &FsPath) -> HashMap<String, String> {
    let titles = ["Rollo Süd", "Rollo West", "Leselampe", "Türöffner"];
    extend_with(root, "rollos.loxl", EXTRA, "Nur in der App", titles)
}

/// Add a file of blinds and switches and a rule of the app. `titles` are the
/// blocks the app shows.
fn extend_with(
    root: &FsPath,
    file: &str,
    extra: &str,
    rule: &str,
    titles: [&str; 4],
) -> HashMap<String, String> {
    let base = root.join("base.Loxone");
    let xml = std::fs::read_to_string(&base).unwrap();
    let at = xml.find("<C Type=\"Page\"").unwrap();
    let at = at + xml[at..].find('>').unwrap() + 1;
    let xml = format!("{}{}{}", &xml[..at], rule_xml(1, rule), &xml[at..]);
    std::fs::write(&base, xml).unwrap();
    std::fs::write(root.join("pages").join(file), extra).unwrap();
    let ws = Workspace::open(&root.join("lox.toml"), &Draft::default()).unwrap();
    let c = ws.compile().unwrap();
    let mut xml = String::from_utf8(c.doc.to_bytes()).unwrap();
    for title in titles {
        // shown in the app, in the living room
        const SHOWN: &str = "<IoData Visu=\"true\" Cr=\"15ea0aa4-0243-3a46-ffffed57184a04d2\" Pr=\"15ea0aa5-0125-3bbf-ffffed57184a04d2\"/>";
        let at = xml.find(&format!("Title=\"{title}\"")).unwrap();
        let end = at + xml[at..].find("</C>").unwrap();
        let mut block = xml[at..end].replace("<IoData Visu=\"true\"/>", SHOWN);
        if !block.contains("<IoData") {
            block.push_str(SHOWN);
        }
        xml.replace_range(at..end, &block);
    }
    std::fs::write(&base, xml).unwrap();
    c.lock.save(&ws.project.lock).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "Blinds"]);
    (c.lock.objects.iter())
        .map(|(s, o)| (s.clone(), o.uuid.to_string()))
        .collect()
}

/// Runs the config it was last sent.
#[derive(Default)]
struct Fake {
    zip: Mutex<Vec<u8>>,
    uploaded: Mutex<Option<Vec<u8>>>,
    fails: Mutex<bool>,
    users: Mutex<Vec<crate::usermgmt::User>>,
    custom: Mutex<Vec<(String, Vec<u8>)>>,
    /// What the app changes after the custom changes were read once
    later: Mutex<Vec<(String, Vec<u8>)>>,
    rules_changed: Mutex<Option<i64>>,
    /// Commands to controls
    commands: Arc<Mutex<Vec<String>>>,
    people: people::People,
    care: operation::Care,
    /// `/data/status`, if not [`MS_STATUS`]
    status: Mutex<Option<String>>,
    downloads: std::sync::atomic::AtomicUsize,
    slow: Duration,
}

#[derive(Clone)]
struct FakeRef(Arc<Fake>);

impl Miniserver for FakeRef {
    fn serial(&self) -> Option<String> {
        Some("504F94112233".into())
    }
    fn live_users(&self) -> Result<Vec<crate::usermgmt::User>> {
        Ok(self.0.users.lock().unwrap().clone())
    }
    fn download_newest(&self) -> Result<(String, Vec<u8>)> {
        std::thread::sleep(self.0.slow);
        (self.0.downloads).fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(("sps_1.zip".into(), self.0.zip.lock().unwrap().clone()))
    }
    fn custom_changes(&self) -> Result<Vec<(String, Vec<u8>)>> {
        let mut custom = self.0.custom.lock().unwrap();
        let now = custom.clone();
        custom.append(&mut self.0.later.lock().unwrap());
        Ok(now)
    }
    fn upload(&self, zip: &[u8]) -> Result<()> {
        if *self.0.fails.lock().unwrap() {
            bail!("the Miniserver is full");
        }
        *self.0.uploaded.lock().unwrap() = Some(zip.to_vec());
        Ok(())
    }
    fn restart_program(&self) -> Result<()> {
        std::thread::sleep(self.0.slow);
        if let Some(zip) = self.0.uploaded.lock().unwrap().take() {
            *self.0.zip.lock().unwrap() = zip;
            self.0.custom.lock().unwrap().clear();
        }
        Ok(())
    }
    fn wait_until_loaded(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn reboot(&self) -> Result<()> {
        self.0.care.sent.lock().unwrap().push("reboot".into());
        std::thread::sleep(self.0.slow);
        Ok(())
    }
    fn wait_until_up(&self) -> Result<()> {
        std::thread::sleep(self.0.slow);
        Ok(())
    }
    fn app_catalogue(&self) -> Result<Vec<u8>> {
        bail!("none")
    }
    fn rules_changed(&self) -> Result<Option<i64>> {
        Ok(*self.0.rules_changed.lock().unwrap())
    }
}

fn git(dir: &FsPath, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A project in a git repository.
fn project(dir: &FsPath, source: &str) -> PathBuf {
    project_of(dir, "licht.loxl", source, |xml| xml)
}

/// A project with this source file. `change` is applied to the program file it starts from.
fn project_of(dir: &FsPath, file: &str, source: &str, change: fn(String) -> String) -> PathBuf {
    let root = dir.join("house");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let base = FsPath::new(EXAMPLES).join("library/lighting/lighting.Loxone");
    // without its user, whom the Miniserver in memory does not know
    let mut xml = std::fs::read_to_string(base).unwrap();
    let start = xml.find("<C Type=\"User\" ").unwrap();
    let end = start + xml[start..].find("</C>").unwrap() + "</C>".len();
    xml.replace_range(start..end, "");
    std::fs::write(root.join("base.Loxone"), change(xml)).unwrap();
    std::fs::write(root.join("pages").join(file), source).unwrap();
    std::fs::write(
        root.join("lox.toml"),
        "base = \"base.Loxone\"\nmodule = \"pages\"\nserial = \"504F94112233\"\n",
    )
    .unwrap();
    std::fs::write(root.join(".gitignore"), "*.Loxone\nbackups/\n").unwrap();
    git(&root, &["init", "-q"]);
    for (k, v) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(&root, &["config", k, v]);
    }
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "start"]);
    root.join("lox.toml")
}

fn config_zip(xml: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    w.start_file("sps0.LoxCC", opts).unwrap();
    w.write_all(&archive::compress_loxcc(xml).unwrap()).unwrap();
    w.finish().unwrap().into_inner()
}

/// The device search of the Miniserver.
struct Learn {
    /// The commands, but not the ones that only read
    sent: Mutex<Vec<String>>,
    /// The paired Tree devices, as `listtree` has them
    devices: Mutex<String>,
    /// What a search finds
    found: Mutex<Value>,
    /// The code for `create` and `replace`
    code: Mutex<u16>,
}

impl Learn {
    fn new() -> Learn {
        let found = json!([{
            "serialNr": "B0000009", "type": "TouchTree", "name": "Touch", "extension": "13000001",
            "msSerial": "504F94000001", "capabilities": 65,
        }]);
        Learn {
            sent: Mutex::default(),
            devices: Mutex::new(livelearn::TREE_DEVS.into()),
            found: Mutex::new(found),
            code: Mutex::new(200),
        }
    }

    fn answer(&self, command: &str) -> String {
        if let Some(list) = command.strip_prefix("listtree/techs/") {
            return match list {
                "-1" => livelearn::MINISERVERS.into(),
                "504F94000001/tree" => livelearn::TREE_BASES.into(),
                "504F94000001/tree/devs" => self.devices.lock().unwrap().clone(),
                "504F94000001/air" | "504F94000001/air/devs" => livelearn::AIR_DEVS.into(),
                _ => "[]".into(),
            };
        }
        let (verb, rest) = command.split_once('/').unwrap_or((command, ""));
        if verb != "results" {
            self.sent.lock().unwrap().push(command.into());
        }
        let mut code = 200;
        let mut value = String::new();
        match verb {
            "search" | "results" => value = self.found.lock().unwrap().to_string(),
            "getoptions" => value = json!([{"uuid": "b1", "name": "Cellar"}]).to_string(),
            "create" | "replace" => code = *self.code.lock().unwrap(),
            _ => {}
        }
        if code == 200 {
            let mut devices = self.devices.lock().unwrap();
            let sensor = r#"{"name":"Room Sensor""#;
            if verb == "create" {
                let new = format!(
                    r#"{{"name":"Stiege","type":"TouchTree","serialNr":"B0000009","uuid":"{PAIRED}"}},{sensor}"#
                );
                *devices = devices.replace(sensor, &new);
            } else if verb == "replace" {
                let old = if rest.ends_with("0011-ffff000000000001") {
                    "B0000002"
                } else {
                    "B0000001"
                };
                *devices = devices.replace(old, "B0000009");
            }
        }
        json!({"LL": {"Code": code.to_string(), "value": value}}).to_string()
    }

    fn sent(&self) -> Vec<String> {
        self.sent.lock().unwrap().clone()
    }
}

pub(super) struct House {
    url: String,
    ms: Arc<Fake>,
    hub: Arc<hub::Hub>,
    learn: Arc<Learn>,
    pub root: PathBuf,
    /// Of the blocks in [`EXTRA`]
    pub uuids: HashMap<String, String>,
    _dir: tempfile::TempDir,
}

impl House {
    /// The Miniserver's history says that `control` switched. `by`: the
    /// UUID of what did it and its kind. `None`: a control without history
    /// turned on.
    pub(super) fn hears(&self, control: &str, by: Option<(Option<&str>, &str)>) {
        let entry = by.map(|(uuid, kind)| crate::control_history::Entry {
            ts: chrono::Utc::now().timestamp(),
            what: "On".into(),
            trigger: "Something".into(),
            trigger_type: kind.into(),
            trigger_uuid: uuid.map(str::to_string),
            impacts: Vec::new(),
        });
        self.hub.hear(control, entry);
    }
}

async fn house(listen: &str, slow: Duration) -> House {
    build(listen, slow, false).await
}

/// `full` has blinds, switches and automations too.
pub(super) async fn build(listen: &str, slow: Duration, full: bool) -> House {
    let dir = tempfile::tempdir().unwrap();
    if full {
        return full_at(listen, slow, dir, None).await;
    }
    let file = project(dir.path(), SOURCE);
    house_at(listen, slow, dir, file, None, None).await
}

/// The project of a house with [`EXTRA`].
pub(super) fn full_project(dir: &FsPath) -> PathBuf {
    let file = project(dir, SOURCE);
    extend(file.parent().unwrap());
    file
}

async fn full_at(
    listen: &str,
    slow: Duration,
    dir: tempfile::TempDir,
    ai: Option<super::ai::Assistant>,
) -> House {
    let file = project(dir.path(), SOURCE);
    let uuids = extend(file.parent().unwrap());
    shown_at(listen, slow, dir, file, uuids, ai).await
}

/// A house with a panel that has tiles, which reach the light and the blinds.
pub(super) async fn with_tiles() -> House {
    tiled("").await
}

/// The same, with a second panel that reaches nothing, and more source.
pub(super) async fn tiled(more: &str) -> House {
    let dir = tempfile::tempdir().unwrap();
    let panels: fn(String) -> String = match more {
        "" => flex::add,
        _ => |xml| flex::add_other(flex::add(xml)),
    };
    let file = project_of(dir.path(), "licht.loxl", &format!("{SOURCE}{more}"), panels);
    let api = format!(
        "extern panel_api = ApiActor(uuid: \"{}\")\n\ntemplate",
        flex::API
    );
    let source = EXTRA.replace("\ntemplate", &api).replace(
        "\t\tSun: on,\n",
        "\t\tSun: on,\n\t\tOutputAPI: panel_api.I,\n",
    );
    let titles = ["Rollo Süd", "Rollo West", "Leselampe", "Türöffner"];
    let root = file.parent().unwrap();
    let uuids = extend_with(root, "rollos.loxl", &source, "Nur in der App", titles);
    shown_at("127.0.0.1:0", Duration::ZERO, dir, file, uuids, None).await
}

/// A house whose app shows the blocks of [`EXTRA`].
async fn shown_at(
    listen: &str,
    slow: Duration,
    dir: tempfile::TempDir,
    file: PathBuf,
    uuids: HashMap<String, String>,
    ai: Option<super::ai::Assistant>,
) -> House {
    shown_at_with(listen, slow, dir, file, uuids, ai, structure()).await
}

async fn shown_at_with(
    listen: &str,
    slow: Duration,
    dir: tempfile::TempDir,
    file: PathBuf,
    uuids: HashMap<String, String>,
    ai: Option<super::ai::Assistant>,
    mut structure: Value,
) -> House {
    for (slug, name, kind) in [
        ("rollo_sued_jal", "Rollo Süd", "Jalousie"),
        ("rollo_west_jal", "Rollo West", "Jalousie"),
        ("leselampe", "Leselampe", "Switch"),
        ("oeffner", "Türöffner", "Switch"),
        ("uhr", "Weihnachtslicht", "Daytimer"),
    ] {
        structure["controls"][&uuids[slug]] =
            json!({"name": name, "type": kind, "room": "r1", "states": {}});
        // the Miniserver keeps a history for blinds and lights, not for switches
        if kind == "Jalousie" {
            structure["controls"][&uuids[slug]]["details"] = json!({"hasHistory": 20});
        }
    }
    let mut h = house_at(listen, slow, dir, file, Some(structure), ai).await;
    h.uuids = uuids;
    h
}

fn structure() -> Value {
    json!({
        "lastModified": "2026-01-01 00:00:00",
        "msInfo": {"msName": "Demo"},
        "rooms": {"r1": {"name": "Wohnzimmer"}},
        "controls": {LIGHT: {
            "name": "Licht Wohnzimmer", "type": "LightControllerV2", "room": "r1",
            "states": {"activeMoods": "s1", "moodList": "s2"},
        }}
    })
}

const MS_LOG: &str = "2026-12-12 10:00:00.120;Program started\n2026-12-12 10:05:00.000;Air device Bad is offline\n\n2026-12-12 10:06:00.500;Mail to someone@example.com failed\n";
const MS_STATUS: &str = r#"<Status><Miniserver Type="2" Name="Loxone Miniserver" MAC="504F94000001" Version="16.1.11.6" Offline="false">
<TreeBranch Name="Tree">
<TreeDevice Name="Klima Bad" Place="Bad" Serial="B0000002" Version="16.1" Online="false"/>
</TreeBranch></Miniserver></Status>"#;

/// A house with this project. `structure` is its `LoxAPP3.json`.
async fn house_at(
    listen: &str,
    slow: Duration,
    dir: tempfile::TempDir,
    file: PathBuf,
    structure: Option<Value>,
    ai: Option<super::ai::Assistant>,
) -> House {
    house_traced(listen, slow, dir, file, structure, ai, Default::default()).await
}

async fn house_traced(
    listen: &str,
    slow: Duration,
    dir: tempfile::TempDir,
    file: PathBuf,
    structure: Option<Value>,
    ai: Option<super::ai::Assistant>,
    trace: super::trace::Tracing,
) -> House {
    let base = Project::load(&file).unwrap().base;
    let root = file.parent().unwrap().to_path_buf();
    let ms = Arc::new(Fake {
        zip: Mutex::new(config_zip(&std::fs::read(base).unwrap())),
        slow,
        ..Fake::default()
    });
    let structure = structure.unwrap_or_else(self::structure);
    let d = dir.path().to_path_buf();
    let io = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", io.local_addr().unwrap());
    let commands = ms.commands.clone();
    let learn = Arc::new(Learn::new());
    let learns = learn.clone();
    let (managed, messages, status) = (ms.clone(), ms.clone(), ms.clone());
    let update_host = host.clone();
    let ll = |v: &'static str| async move { format!(r#"<LL value="{v}" Code="200"/>"#) };
    let controls = Router::new()
        .route(
            "/jdev/sps/io/{*command}",
            get(move |Path(c): Path<String>| async move {
                if let Some(answer) = messages.care.io(&c) {
                    return answer;
                }
                commands.lock().unwrap().push(c);
                Json(json!({"LL": {"Code": "200", "value": "1"}})).into_response()
            }),
        )
        .route(
            "/jdev/sps/livelearn/{*command}",
            get(move |Path(c): Path<String>| async move { learns.answer(&c) }),
        )
        .route("/dev/fsget/log/def.log", get(|| async { MS_LOG }))
        .route(
            "/data/status",
            get(|| async move {
                let own = status.status.lock().unwrap().clone();
                own.unwrap_or_else(|| MS_STATUS.into())
            }),
        )
        .route("/dev/sps/state", get(move || ll("5")))
        .route("/dev/sys/heap", get(move || ll("250000/1000000kB")))
        .route("/jdev/sys/lastcpu", get(move || ll("CPU:12 SPS:3")))
        .route(
            "/dev/sps/getStatistic/{*rest}",
            get(|| async {
                // three records of one value: 20.5, 18, 22.25
                let mut b = Vec::new();
                for (t, v) in [
                    (1_765_500_000u32, 20.5f64),
                    (1_765_503_600, 18.0),
                    (1_765_507_200, 22.25),
                ] {
                    b.extend(t.to_le_bytes());
                    b.extend(v.to_le_bytes());
                }
                b
            }),
        )
        .fallback(move |uri: Uri| async move {
            let users = || Json(managed.manage_users(uri.path())).into_response();
            managed.care.other(uri.path()).unwrap_or_else(users)
        });
    tokio::spawn(async move { axum::serve(io, controls).await });
    let hub = tokio::task::spawn_blocking(move || hub::tests::hub_at(&host, &d, &structure))
        .await
        .unwrap();
    hub.apply(
        [
            ("s1", "[1]"),
            (
                "s2",
                r#"[{"id":777,"name":"Viel Licht"},{"id":1,"name":"Lesen"},{"id":778,"name":"Aus"}]"#,
            ),
        ]
        .map(|(uuid, text)| loxone_client::stream::StateEvent::TextState {
            uuid: uuid.into(),
            icon_uuid: String::new(),
            text: text.into(),
        })
        .to_vec(),
    );
    for c in hub.house().json["controls"].as_array().unwrap() {
        if let Some(uuid) = c["states"]["activeMoods"].as_str() {
            say(&hub, uuid, "[1]");
        }
    }
    hub.set_online(true);
    let fake = FakeRef(ms.clone());
    let hub = Arc::new(hub);
    let app = Arc::new(App {
        hub: hub.clone(),
        login: None,
        project: Some(file),
        miniserver: Box::new(move || Box::new(fake.clone())),
        draft: Mutex::default(),
        busy: Arc::default(),
        draft_file: dir.path().join("draft.json"),
        saving: Mutex::default(),
        outside: Mutex::default(),
        kept: Mutex::default(),
        ai,
        trace,
        trying: Default::default(),
        pairing: Default::default(),
        users: people::users(ms.clone()),
        upkeep: operation::upkeep(ms.clone(), &update_host),
        history: history::History::open(dir.path().join("saves.jsonl")),
    });
    let l = tokio::net::TcpListener::bind(listen).await.unwrap();
    let url = format!("http://{}/api/", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, router(app)).await });
    House {
        url,
        ms,
        hub,
        learn,
        root,
        uuids: HashMap::new(),
        _dir: dir,
    }
}

/// The Miniserver tells a state.
fn say(hub: &hub::Hub, uuid: &str, text: &str) {
    hub.apply(vec![loxone_client::stream::StateEvent::TextState {
        uuid: uuid.into(),
        icon_uuid: String::new(),
        text: text.into(),
    }]);
}

impl House {
    /// Where its API is.
    pub(super) fn url(&self) -> &str {
        &self.url
    }

    pub(super) async fn send(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let mut r =
            reqwest::Client::new().request(method.parse().unwrap(), format!("{}{path}", self.url));
        if let Some(b) = body {
            r = r.json(&b);
        }
        let r = r.send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap())
    }

    pub(super) async fn get(&self, path: &str) -> Value {
        let (status, v) = self.send("GET", path, None).await;
        assert_eq!(status, 200, "{path}: {v}");
        v
    }

    pub(super) async fn status(&self, path: &str) -> u16 {
        let r = reqwest::get(format!("{}{path}", self.url)).await.unwrap();
        r.status().as_u16()
    }

    /// The moods as the editor sends them back.
    async fn moods(&self) -> Vec<Value> {
        self.get(&format!("moods/{LIGHT}")).await["moods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| json!({"name": m["name"], "was": m["name"], "levels": m["levels"]}))
            .collect()
    }

    async fn put(&self, moods: &[Value]) -> (u16, Value) {
        self.send("PUT", &format!("moods/{LIGHT}"), Some(json!(moods)))
            .await
    }

    /// Wait for a save to end.
    pub(super) async fn saved(&self) -> Value {
        for _ in 0..600 {
            let s = self.get("save").await;
            if s["running"] == false {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the save does not end");
    }

    fn source(&self) -> String {
        std::fs::read_to_string(self.root.join("pages/licht.loxl")).unwrap()
    }

    /// The moods the Miniserver runs: name and scene id.
    fn live(&self) -> Vec<(String, String)> {
        let xml = archive::extract_and_decompress(&self.ms.zip.lock().unwrap()).unwrap();
        let doc = loxone_config::LoxoneDoc::parse(&xml).unwrap();
        let o = doc.objects().into_iter().find(|o| o.uuid == LIGHT).unwrap();
        loxone_config::moods::Moods::read(doc.element_at(&o.path).unwrap())
            .unwrap()
            .moods
            .into_iter()
            .map(|m| (m.name, m.sid.unwrap()))
            .collect()
    }
}

async fn start() -> House {
    house("127.0.0.1:0", Duration::ZERO).await
}

#[tokio::test]
async fn shows_the_moods_of_a_light() {
    let h = start().await;
    let v = h.get(&format!("moods/{LIGHT}")).await;
    assert_eq!(
        v["circuits"],
        json!([
            {"n": 1, "name": "Deckenlicht", "kind": "switch"},
            {"n": 2, "name": "LED-Streifen", "kind": "full"},
        ])
    );
    assert_eq!(v["moods"][1]["name"], "Lesen");
    assert_eq!(
        v["moods"][1]["levels"],
        json!({"1": {"kind": "on"}, "2": {"kind": "color", "r": 100, "g": 90, "b": 70}})
    );
    assert_eq!(v["moods"][0]["fixed"], true);
    assert_eq!(v["moods"][1]["fixed"], false);
    assert_eq!(h.get("draft").await["changes"], Value::Null);
}

#[tokio::test]
async fn an_edit_stays_in_the_draft_until_saved_and_can_be_undone() {
    let h = start().await;
    let mut m = h.moods().await;
    m[1]["name"] = json!("Buch");
    m[2]["levels"]["2"] = json!({"kind": "white", "percent": 40, "kelvin": 2700});
    m.remove(3);
    m.push(json!({"name": "Gast", "was": null, "levels": {"1": {"kind": "on"}}}));
    let (status, e) = h.put(&m).await;
    assert_eq!(status, 200, "{e}");

    // nothing happened yet
    assert_eq!(h.source(), SOURCE);
    let draft = h.get("draft").await;
    let after = draft["files"]["licht.loxl"]["after"].as_str().unwrap();
    assert!(
        after.contains("\t\"Buch\" was \"Lesen\": AQ1 on, AQ2 rgb(100, 90, 70) # bright\n"),
        "{after}"
    );
    assert!(
        after.contains("# what we use in the evening\nmoods abend\n"),
        "{after}"
    );
    assert!(
        after.contains("\t\"Abendlicht\": AQ2 temp(40%, 2700K)\n"),
        "{after}"
    );
    let changes = &draft["changes"]["lights"][0]["moods"];
    assert_eq!(
        changes[0],
        json!({"name": "Buch", "what": "changed", "was": "Lesen", "levels": []})
    );
    assert_eq!(changes[1]["levels"][0]["circuit"], "LED-Streifen");
    assert_eq!(changes.as_array().unwrap().len(), 4, "{changes}");
    assert_eq!(draft["changes"]["other"], json!([]));

    assert_eq!(h.send("POST", "save", None).await.0, 200);
    let s = h.saved().await;
    assert_eq!(
        (&s["error"], &s["warning"]),
        (&Value::Null, &Value::Null),
        "{s}"
    );
    let live = h.live();
    assert!(
        live.contains(&("Buch".into(), "1".into())),
        "renamed, same id: {live:?}"
    );
    assert!(live.iter().any(|m| m.0 == "Gast") && !live.iter().any(|m| m.0 == "Kino"));
    assert!(h.source().contains("Buch"));
    assert_eq!(git(&h.root, &["status", "--porcelain"]), "");
    assert_eq!(h.get("draft").await["files"], json!({}));

    // A second rename starts from the name that runs now.
    let mut m = h.moods().await;
    m[1]["name"] = json!("Roman");
    h.put(&m).await;
    m = h.moods().await;
    m[1]["name"] = json!("Krimi");
    h.put(&m).await;
    let d = h.get("draft").await;
    let after = d["files"]["licht.loxl"]["after"].as_str().unwrap();
    assert!(after.contains("\"Krimi\" was \"Buch\":"), "{after}");

    // An undo waits for the draft.
    let saves = h.get("saves").await;
    assert_eq!(saves[0]["subject"], "Moods of Licht Wohnzimmer");
    assert_eq!(saves[0]["can_undo"], true);
    let undo = format!("saves/{}/undo", saves[0]["commit"].as_str().unwrap());
    assert_eq!(h.send("POST", &undo, None).await.0, 422);
    assert_eq!(h.send("DELETE", "draft", None).await.0, 200);

    assert_eq!(h.send("POST", &undo, None).await.0, 200);
    let s = h.saved().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    let live = h.live();
    assert!(live.contains(&("Lesen".into(), "1".into())), "{live:?}");
    assert!(live.iter().any(|m| m.0 == "Kino") && !live.iter().any(|m| m.0 == "Gast"));
    let saves = h.get("saves").await;
    assert_eq!(saves[0]["subject"], "Undo: Moods of Licht Wohnzimmer");
    assert_eq!(saves[1]["undone"], true);
    assert_eq!(saves[1]["can_undo"], false);
}

#[tokio::test]
async fn a_failed_save_leaves_the_source_and_keeps_the_draft() {
    let h = start().await;
    let mut m = h.moods().await;
    m[1]["name"] = json!("Buch");
    h.put(&m).await;
    *h.ms.fails.lock().unwrap() = true;
    h.send("POST", "save", None).await;
    let s = h.saved().await;
    assert!(s["error"].as_str().unwrap().contains("full"), "{s}");
    assert_eq!(h.source(), SOURCE);
    assert_eq!(git(&h.root, &["status", "--porcelain"]), "");
    assert_ne!(h.get("draft").await["files"], json!({}));

    // and works the next time
    *h.ms.fails.lock().unwrap() = false;
    h.send("POST", "save", None).await;
    assert_eq!(h.saved().await["error"], Value::Null);
}

#[tokio::test]
async fn a_save_stays_out_of_other_peoples_work() {
    let h = start().await;
    let mut m = h.moods().await;
    m[1]["name"] = json!("Buch");
    h.put(&m).await;
    std::fs::write(h.root.join(".gitignore"), "*.Loxone\nbackups/\nx\n").unwrap();
    h.send("POST", "save", None).await;
    let s = h.saved().await;
    assert!(s["error"].as_str().unwrap().contains(".gitignore"), "{s}");

    // the edited file changed under the draft
    std::fs::write(h.root.join("pages/licht.loxl"), format!("{SOURCE}# x\n")).unwrap();
    let d = h.get("draft").await;
    assert!(
        d["error"].as_str().unwrap().contains("changed on disk"),
        "{d}"
    );
}

#[tokio::test]
async fn impossible_edits_are_refused() {
    let h = start().await;
    let m = h.moods().await;
    let with = |i: usize, key: &str, v: Value| {
        let mut m = m.clone();
        m[i][key] = v;
        m
    };
    for (edit, why) in [
        (with(1, "name", json!(" ")), "needs a name"),
        (with(1, "name", json!("Kino")), "already is a mood"),
        (with(1, "name", json!("Aus")), "off mood"),
        (
            with(
                1,
                "levels",
                json!({"1": {"kind": "color", "r": 1, "g": 2, "b": 3}}),
            ),
            "does not fit",
        ),
        (
            with(
                1,
                "levels",
                json!({"2": {"kind": "color", "r": 101, "g": 2, "b": 3}}),
            ),
            "more than 100",
        ),
        (
            with(1, "levels", json!({"40": {"kind": "on"}})),
            "no circuit",
        ),
        (m[1..].to_vec(), "built-in mood"),
    ] {
        let (status, e) = h.put(&edit).await;
        assert_eq!(status, 422, "{e}");
        assert!(e["error"].as_str().unwrap().contains(why), "{why}: {e}");
    }
    assert_eq!(h.get("draft").await["files"], json!({}));
    assert_eq!(h.send("POST", "save", None).await.0, 422, "nothing to save");
    assert_eq!(h.send("POST", "saves/--output=x/undo", None).await.0, 422);
}

#[tokio::test]
async fn other_websites_cannot_save() {
    let h = start().await;
    let host = h
        .url
        .trim_start_matches("http://")
        .trim_end_matches("/api/");
    for (k, v, ok) in [
        ("origin", "https://evil.example".to_string(), false),
        ("origin", "null".to_string(), false),
        ("sec-fetch-site", "cross-site".to_string(), false),
        ("origin", format!("http://{host}"), true),
    ] {
        let r = reqwest::Client::new()
            .delete(format!("{}draft", h.url))
            .header(k, &v)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status() == 200, ok, "{k}: {v}");
    }
}

// ── Changes from another computer ─────────────────────────────────────────────

/// The house's git server, and another computer's copy of the project.
struct Other {
    server: PathBuf,
    copy: PathBuf,
}

impl House {
    fn other(&self) -> Other {
        let dir = self.root.parent().unwrap();
        let (server, copy) = (dir.join("server.git"), dir.join("copy"));
        git(dir, &["init", "-q", "--bare", "server.git"]);
        let branch = git(&self.root, &["rev-parse", "--abbrev-ref", "HEAD"]);
        let remote = server.to_string_lossy();
        git(&self.root, &["remote", "add", "origin", &remote]);
        git(&self.root, &["push", "-qu", "origin", branch.trim()]);
        // set before the checkout, or Windows changes the line endings
        let lf = "core.autocrlf=false";
        git(
            dir,
            &[
                "clone",
                "-q",
                "-c",
                lf,
                "-b",
                branch.trim(),
                &remote,
                "copy",
            ],
        );
        for (k, v) in [
            ("user.name", "Other"),
            ("user.email", "other@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(&copy, &["config", k, v]);
        }
        Other { server, copy }
    }

    /// Rename the mood "Lesen" in the draft.
    async fn draft(&self, name: &str) {
        let mut m = self.moods().await;
        m[1]["name"] = json!(name);
        let (status, e) = self.put(&m).await;
        assert_eq!(status, 200, "{e}");
    }

    async fn check(&self) -> Value {
        let (status, v) = self.send("POST", "outside/check", Some(json!({}))).await;
        assert_eq!(status, 200, "{v}");
        v
    }

    /// Save, and why it did not work.
    async fn save(&self) -> Value {
        let (status, v) = self.send("POST", "save", None).await;
        assert_eq!(status, 200, "{v}");
        self.saved().await
    }
}

impl Other {
    fn push(&self, files: &[(&str, &str)], subject: &str) {
        for (name, text) in files {
            std::fs::write(self.copy.join(name), text).unwrap();
        }
        git(&self.copy, &["add", "-A"]);
        git(&self.copy, &["commit", "-qm", subject]);
        git(&self.copy, &["push", "-q"]);
    }
}

fn head(dir: &FsPath) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

#[tokio::test]
async fn changes_from_git_come_in_under_the_draft() {
    let h = start().await;
    let other = h.other();
    assert_eq!(h.check().await["blocked"], json!([]));
    h.draft("Buch").await;
    other.push(
        &[("pages/licht.loxl", &format!("{SOURCE}# from the desk\n"))],
        "A note",
    );

    let v = h.check().await;
    assert_eq!(v["brought"], json!(["A note"]), "{v}");
    assert_eq!((&v["blocked"], &v["files"]), (&json!([]), &json!([])));
    assert!(h.source().contains("# from the desk"));
    let d = h.get("draft").await;
    let f = &d["files"]["licht.loxl"];
    assert_eq!(f["before"], h.source());
    let after = f["after"].as_str().unwrap();
    assert!(
        after.contains("Buch") && after.contains("# from the desk"),
        "{after}"
    );
    assert_eq!(d["error"], Value::Null);

    // a save looks by itself
    other.push(&[("readme", "hello")], "A readme");
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    assert_eq!(s["warning"], Value::Null, "{s}");
    assert!(h.root.join("readme").exists());
    assert_eq!(head(&other.server), head(&h.root), "pushed");
}

#[tokio::test]
async fn opening_the_page_does_not_look_all_the_time() {
    let h = start().await;
    let other = h.other();
    let auto = || h.send("POST", "outside/check", Some(json!({"auto": true})));
    auto().await;
    other.push(&[("readme", "hello")], "A readme");
    assert_eq!(auto().await.1["brought"], json!([]));
    assert_eq!(h.check().await["brought"], json!(["A readme"]));
}

#[tokio::test]
async fn the_same_lines_wait_for_a_choice() {
    for side in ["keep", "take"] {
        let h = start().await;
        let other = h.other();
        h.draft("Buch").await;
        let theirs = SOURCE
            .replace("\"Lesen\":", "\"Roman\" was \"Lesen\":")
            .replace("# what we", "# all that we");
        other.push(&[("pages/licht.loxl", &theirs)], "Roman");
        let before = (head(&h.root), h.get("draft").await["files"].clone());

        let s = h.save().await;
        assert!(s["error"].as_str().unwrap().contains("outside"), "{s}");
        let v = h.get("outside").await;
        assert_eq!(v["files"][0]["name"], "licht.loxl", "{v}");
        assert_eq!(v["files"][0]["theirs"], theirs);
        assert_eq!(
            (head(&h.root), h.get("draft").await["files"].clone()),
            before,
            "nothing happened yet"
        );

        let choice = json!({"checked": v["checked"], "choices": {"licht.loxl": side}});
        let (status, v) = h.send("POST", "outside", Some(choice)).await;
        assert_eq!((status, &v["files"]), (200, &json!([])), "{v}");
        assert_eq!(h.source(), theirs);
        let d = h.get("draft").await;
        if side == "take" {
            assert_eq!(d["files"], json!({}), "the same as theirs");
        } else {
            let after = d["files"]["licht.loxl"]["after"].as_str().unwrap();
            assert!(
                after.contains("\"Buch\"") && !after.contains("Roman"),
                "{after}"
            );
            assert!(after.contains("# all that we"), "the rest is theirs");
            assert_eq!(h.save().await["error"], Value::Null);
            assert!(h.live().iter().any(|m| m.0 == "Buch"));
        }
    }
}

#[tokio::test]
async fn a_deleted_file_can_only_be_taken_over() {
    let draft = Draft {
        files: [(
            "a.loxl".to_string(),
            workspace::Edit {
                before: "1\n".into(),
                after: "2\n".into(),
            },
        )]
        .into(),
    };
    let gone = |_: &str| Ok(None);
    for (choice, left) in [
        (None, 1),
        (Some(upstream::Side::Keep), 1),
        (Some(upstream::Side::Take), 0),
    ] {
        let choices = choice
            .map(|c| ("a.loxl".to_string(), c))
            .into_iter()
            .collect();
        let (fitted, clashes) = upstream::fit(&draft, &choices, &gone).unwrap();
        assert_eq!(clashes.len(), left);
        assert_eq!(fitted, Draft::default());
    }
}

#[tokio::test]
async fn diverged_histories_stop_a_save() {
    let h = start().await;
    let other = h.other();
    h.draft("Buch").await;
    other.push(&[("readme", "hello")], "A readme");
    std::fs::write(h.root.join("notes"), "mine").unwrap();
    git(&h.root, &["add", "notes"]);
    git(&h.root, &["commit", "-qm", "Mine"]);
    let (here, there) = (head(&h.root), head(&other.server));

    let v = h.check().await;
    let why = v["blocked"][0].as_str().unwrap();
    assert!(
        why.contains("different ways: 1 change here, 1 change there"),
        "{why}"
    );
    let s = h.save().await;
    assert!(s["error"].as_str().unwrap().contains("outside"), "{s}");
    assert_eq!(
        (head(&h.root), head(&other.server)),
        (here, there),
        "nothing is forced"
    );
    assert_ne!(h.get("draft").await["files"], json!({}));

    // somebody brings them together
    git(&h.root, &["pull", "-q", "--rebase"]);
    assert_eq!(h.check().await["blocked"], json!([]));
    assert_eq!(h.save().await["error"], Value::Null);
}

#[tokio::test]
async fn uncommitted_files_stop_git() {
    let h = start().await;
    let other = h.other();
    other.push(&[("readme", "hello")], "A readme");
    std::fs::write(h.root.join(".gitignore"), "*.Loxone\nbackups/\nx\n").unwrap();
    let v = h.check().await;
    let why = v["blocked"][0].as_str().unwrap();
    assert!(why.contains(".gitignore"), "{why}");
    assert!(!h.root.join("readme").exists());
}

#[tokio::test]
async fn a_new_base_comes_from_the_miniserver() {
    let h = start().await;
    let other = h.other();
    let xml = std::fs::read(h.root.join("base.Loxone")).unwrap();
    let push = |sha: &str, subject: &str| {
        other.push(
            &[
                (
                    "lox.toml",
                    "base = \"backups/new.Loxone\"\nmodule = \"pages\"\nserial = \"504F94112233\"\n",
                ),
                (
                    "logic.lock.json",
                    &json!({"lockfile_version": 8, "target": {"source_config_sha256": sha}})
                        .to_string(),
                ),
            ],
            subject,
        );
    };
    // the Miniserver runs another program
    push(&"0".repeat(64), "Saved at the desk");
    let v = h.check().await;
    let why = v["blocked"][0].as_str().unwrap();
    assert!(why.contains("backups/new.Loxone"), "{why}");
    // the project here still works
    h.draft("Buch").await;
    assert_eq!(h.get("draft").await["error"], Value::Null);

    push(&hex::encode(Sha256::digest(&xml)), "Saved again");
    let v = h.check().await;
    assert_eq!(v["blocked"], json!([]), "{v}");
    assert_eq!(
        std::fs::read(h.root.join("backups/new.Loxone")).unwrap(),
        xml
    );
    assert_eq!(h.get("draft").await["error"], Value::Null);
    // it stays out of git
    assert_eq!(git(&h.root, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn saves_without_the_git_server() {
    let h = start().await;
    let other = h.other();
    std::fs::rename(&other.server, other.server.with_extension("gone")).unwrap();
    h.draft("Buch").await;
    let v = h.check().await;
    assert!(v["warning"].as_str().unwrap().contains("git server"), "{v}");
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null);
    assert!(s["warning"].as_str().unwrap().contains("git server"), "{s}");
}

// ── Changes on the Miniserver ─────────────────────────────────────────────────

/// A source that also owns a block.
const LIMIT: &str = "page \"Licht Wohnzimmer\"

let feucht = 70

kalt = Less(\"Zu kalt\", In1: 5, In2: 20) # by day
nass = Less(\"Zu nass\", In1: 50, In2: feucht)
";

impl House {
    fn program(&self) -> String {
        let zip = self.ms.zip.lock().unwrap().clone();
        String::from_utf8(archive::extract_and_decompress(&zip).unwrap()).unwrap()
    }

    /// Somebody saves the program in Loxone Config.
    fn config(&self, from: &str, to: &str) {
        let old = self.program();
        let new = old.replacen(from, to, 1);
        assert_ne!(old, new, "{from}");
        *self.ms.zip.lock().unwrap() = config_zip(new.as_bytes());
    }

    async fn settle(&self, choices: Value, confirmed: bool) -> (u16, Value) {
        let checked = self.get("outside").await["checked"].clone();
        let body = json!({"checked": checked, "choices": choices, "confirmed": confirmed});
        self.send("POST", "outside", Some(body)).await
    }

    /// Add the blocks of [`LIMIT`] and save them.
    async fn with_limits(&self) {
        std::fs::write(self.root.join("pages/limits.loxl"), LIMIT).unwrap();
        git(&self.root, &["add", "."]);
        git(&self.root, &["commit", "-qm", "Limits"]);
        self.draft("Buch").await;
        let s = self.save().await;
        assert_eq!(s["error"], Value::Null, "{s}");
        assert!(self.program().contains("Zu kalt"));
    }

    /// The `Def=` of a block's input, as the program writes it.
    fn set(&self, block: &str, from: &str, to: &str) {
        let xml = self.program();
        let at = xml.find(&format!("Title=\"{block}\"")).unwrap();
        let end = at + xml[at..].find("</C>").unwrap();
        let new = xml[at..end].replacen(from, to, 1);
        assert_ne!(new, xml[at..end], "{}", &xml[at..end]);
        let new = format!("{}{new}{}", &xml[..at], &xml[end..]);
        *self.ms.zip.lock().unwrap() = config_zip(new.as_bytes());
    }
}

/// The light's mood "Lesen" as the example program has it, and dimmer.
fn lesen(xml: &str) -> (String, String) {
    let at = xml.find("Name=\"Lesen\"").unwrap();
    let tag = &xml[at..at + xml[at..].find('>').unwrap()];
    (tag.to_string(), tag.replace("Q1=\"1\"", "Q1=\"0\""))
}

#[tokio::test]
async fn a_change_the_source_does_not_own_is_taken_over() {
    let h = start().await;
    // a lamp, which the source does not mention
    h.config("Title=\"LED-Streifen\"", "Title=\"Streifen\"");
    h.draft("Buch").await;
    let s = h.save().await;
    assert!(s["error"].as_str().unwrap().contains("outside"), "{s}");
    let v = h.get("outside").await;
    assert_eq!(
        v["changes"],
        json!(["Renamed: LED-Streifen → Streifen"]),
        "{v}"
    );
    assert_eq!(v["conflicts"], json!([]));
    assert_eq!(h.source(), SOURCE, "nothing happened yet");
    let before = head(&h.root);

    let (status, v) = h.settle(json!({}), false).await;
    assert_eq!((status, &v["changes"]), (200, &json!([])), "{v}");
    assert_ne!(head(&h.root), before);
    assert_eq!(git(&h.root, &["status", "--porcelain"]), "");
    assert_eq!(h.get("saves").await, json!([]), "not a save to undo");
    assert_ne!(h.get("draft").await["files"], json!({}));

    let n = h.ms.downloads.load(std::sync::atomic::Ordering::Relaxed);
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    let m = h.ms.downloads.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(m - n, 2, "once before the upload, once after");
    let xml = h.program();
    assert!(xml.contains("Title=\"Streifen\"") && xml.contains("Buch"));
}

#[tokio::test]
async fn a_new_version_of_loxone_config_is_accepted_once() {
    for other_change in [false, true] {
        let h = start().await;
        h.with_limits().await;
        let old = h.program();
        let at = old.find("ConfigVersion=\"").unwrap() + 15;
        let from = &old[at..at + 8];
        h.config(
            &format!("ConfigVersion=\"{from}\""),
            "ConfigVersion=\"17990102\"",
        );
        if other_change {
            h.config("Title=\"LED-Streifen\"", "Title=\"Streifen\"");
        }
        h.draft("Roman").await;
        let s = h.save().await;
        assert!(s["error"].as_str().unwrap().contains("outside"), "{s}");
        let v = h.get("outside").await;
        assert_eq!(v["version"]["to"], "17.99.1.2", "{v}");
        assert_eq!(v["blocked"], json!([]), "{v}");
        assert_eq!(
            v["changes"].as_array().unwrap().len(),
            other_change as usize
        );

        let (status, e) = h.settle(json!({}), false).await;
        assert_eq!(status, 422, "a person has to say yes: {e}");
        let (status, v) = h.settle(json!({}), true).await;
        assert_eq!((status, &v["version"]), (200, &Value::Null), "{v}");
        assert_eq!(git(&h.root, &["status", "--porcelain"]), "");
        // the draft still compiles, and saves
        assert_eq!(h.get("draft").await["error"], Value::Null);
        let s = h.save().await;
        assert_eq!(s["error"], Value::Null, "{s}");
        assert!(h.program().contains("Roman"));
        assert!(h.program().contains("ConfigVersion=\"17990102\""));
        assert_eq!(h.check().await["version"], Value::Null);
    }
}

#[tokio::test]
async fn an_answer_to_an_old_look_is_refused() {
    let h = start().await;
    h.config("Title=\"LED-Streifen\"", "Title=\"Streifen\"");
    h.check().await;
    let body = json!({"checked": 1, "choices": {}});
    assert_eq!(h.send("POST", "outside", Some(body)).await.0, 422);
    // nothing to settle
    let h = start().await;
    h.check().await;
    assert_eq!(h.settle(json!({}), true).await.0, 422);
}

#[tokio::test]
async fn moods_from_loxone_config_become_source() {
    let h = start().await;
    let (from, to) = lesen(&h.program());
    let to = to.replace("Lesen", "Buch");
    h.config(&from, &to);
    let v = h.check().await;
    assert_eq!(v["conflicts"][0]["uuid"], LIGHT, "{v}");
    assert_eq!(v["conflicts"][0]["can_take"], true, "{v}");
    assert_eq!(v["conflicts"][0]["moods"][0]["was"], "Lesen", "{v}");
    assert_eq!(h.settle(json!({}), true).await.0, 422, "no choice");

    let (status, v) = h.settle(json!({LIGHT: "take"}), false).await;
    assert_eq!((status, &v["conflicts"]), (200, &json!([])), "{v}");
    assert!(h.source().contains("\"Buch\""), "{}", h.source());
    assert!(h.source().contains("# bright"), "{}", h.source());
    let v = h.check().await;
    assert_eq!((&v["conflicts"], &v["changes"]), (&json!([]), &json!([])));
    assert_eq!(v["kept"], json!([]));
    // and they stay
    let mut m = h.moods().await;
    m.remove(3);
    h.put(&m).await;
    assert_eq!(h.save().await["error"], Value::Null);
    assert!(h.live().iter().any(|m| m.0 == "Buch"));
}

#[tokio::test]
async fn keeping_mine_overwrites_with_the_next_save() {
    let h = start().await;
    let (from, to) = lesen(&h.program());
    h.config(&from, &to);
    h.check().await;
    let keep = json!({LIGHT: "keep"});
    let (status, e) = h.settle(keep.clone(), false).await;
    assert_eq!(status, 422);
    assert!(e["error"].as_str().unwrap().contains("confirmation"));
    let (status, v) = h.settle(keep, true).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["kept"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(h.source(), SOURCE);
    assert!(h.program().contains(&to), "not yet");

    assert_eq!(h.send("POST", "save", None).await.0, 422, "unconfirmed");
    let yes = Some(json!({"confirmed": true}));
    assert_eq!(h.send("POST", "save", yes).await.0, 200);
    let s = h.saved().await;
    assert_eq!((&s["error"], &s["warning"]), (&Value::Null, &Value::Null));
    assert!(h.program().contains(&from));
    assert_eq!(h.get("outside").await["kept"], json!([]));
    assert_eq!(h.send("POST", "save", None).await.0, 422, "nothing to save");
}

#[tokio::test]
async fn values_of_blocks_are_taken_over_where_the_source_can_say_them() {
    let h = start().await;
    h.with_limits().await;
    h.set("Zu kalt", "Def=\"20\"", "Def=\"18\"");
    h.set("Zu nass", "Def=\"70\"", "Def=\"65\"");
    let v = h.check().await;
    let of = |title: &str| {
        v["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["title"].as_str().unwrap().contains(title))
            .unwrap_or_else(|| panic!("{v}"))
    };
    let (cold, wet) = (of("Zu kalt"), of("Zu nass"));
    assert_eq!(cold["can_take"], true, "{v}");
    assert_eq!(wet["can_take"], false, "a constant others may use: {v}");
    let choices = |c: &str, w: &str| json!({cold["uuid"].as_str().unwrap(): c, wet["uuid"].as_str().unwrap(): w});
    assert_eq!(h.settle(choices("take", "take"), true).await.0, 422);
    let (status, e) = h.settle(choices("take", "keep"), true).await;
    assert_eq!(status, 200, "{e}");
    let text = std::fs::read_to_string(h.root.join("pages/limits.loxl")).unwrap();
    assert!(text.contains("In2: 18) # by day"), "{text}");
    assert!(text.contains("let feucht = 70"), "{text}");

    h.send("POST", "save", Some(json!({"confirmed": true})))
        .await;
    let s = h.saved().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    let xml = h.program();
    assert!(xml.contains("Def=\"18\"") && xml.contains("Def=\"70\""));
    assert!(!xml.contains("Def=\"65\""));
}

#[tokio::test]
async fn a_program_the_source_does_not_fit_stops_everything() {
    let h = start().await;
    // the light is gone
    let xml = h.program();
    let at = xml.find("<C Type=\"LightController2\"").unwrap();
    let end = at + xml[at..].find("</C>").unwrap() + 4;
    *h.ms.zip.lock().unwrap() = config_zip(format!("{}{}", &xml[..at], &xml[end..]).as_bytes());
    let v = h.check().await;
    assert!(
        v["blocked"][0].as_str().unwrap().contains("does not fit"),
        "{v}"
    );
    assert_eq!(h.settle(json!({}), true).await.0, 422);
    h.draft("Buch").await;
    assert!(
        h.save().await["error"]
            .as_str()
            .unwrap()
            .contains("outside")
    );
    assert!(h.ms.uploaded.lock().unwrap().is_none());
}

#[tokio::test]
async fn delicate_changes_need_a_confirmation() {
    let h = start().await;
    h.config("Title=\"LED-Streifen\"", "Title=\"Haustür\"");
    assert_eq!(h.check().await["careful"], true);
    assert_eq!(h.settle(json!({}), false).await.0, 422);
    assert_eq!(h.settle(json!({}), true).await.0, 200);
}

#[tokio::test]
async fn a_moved_rule_time_is_recorded() {
    let h = start().await;
    std::fs::write(h.root.join("autopilot.changed"), "900\n").unwrap();
    git(&h.root, &["add", "."]);
    git(&h.root, &["commit", "-qm", "time"]);
    *h.ms.rules_changed.lock().unwrap() = Some(1000);
    h.draft("Buch").await;
    let v = h.check().await;
    assert!(
        v["changes"][0].as_str().unwrap().contains("no difference"),
        "{v}"
    );
    let (status, e) = h.settle(json!({}), true).await;
    assert_eq!(status, 200, "{e}");
    assert_eq!(h.save().await["error"], Value::Null);
}

#[tokio::test]
async fn changes_in_the_app_stop_a_save() {
    let h = start().await;
    h.draft("Buch").await;
    let file = |xml: &str| archive::compress_loxcc(xml.as_bytes()).unwrap();
    let rule = "0f000000-0000-0009-ffff000000000000";
    *h.ms.custom.lock().unwrap() = vec![
        (
            format!("{LIGHT}.LoxCC"),
            file(&format!("<C Type=\"LightController2\" U=\"{LIGHT}\"/>")),
        ),
        (
            format!("{rule}.LoxCC"),
            file(&format!(
                "<C Type=\"AutopilotRule\" U=\"{rule}\" Title=\"Abends\"/>"
            )),
        ),
    ];
    let v = h.check().await;
    assert_eq!(
        v["app"],
        json!([
            {"title": "Light Licht Wohnzimmer", "lines": ["~ Changed"], "can_take": false, "people": false},
            {"title": "Automatic rule Abends", "lines": ["+ New"], "can_take": false, "people": false},
        ])
    );
    assert_eq!(h.settle(json!({}), true).await.0, 422);
    assert!(
        h.save().await["error"]
            .as_str()
            .unwrap()
            .contains("outside")
    );

    // after the check, before the upload
    let late = std::mem::take(&mut *h.ms.custom.lock().unwrap());
    let before = h.program();
    h.check().await;
    *h.ms.later.lock().unwrap() = late;
    // the look of the save already finds it, or the push does
    let s = h.save().await;
    assert!(s["error"].is_string(), "{s}");
    assert_eq!(h.program(), before);
    assert_eq!(h.source(), SOURCE);
}

fn custom(xml: &str) -> (String, Vec<u8>) {
    let at = xml.find(" U=\"").unwrap() + 4;
    let uuid = &xml[at..at + xml[at..].find('"').unwrap()];
    let data = archive::compress_loxcc(xml.as_bytes()).unwrap();
    (format!("{uuid}.LoxCC"), data)
}

/// The light of the program as the app saves it, with the mood "Lesen" dimmer.
fn dimmer(xml: &str) -> (String, Vec<u8>) {
    let at = xml.find(&format!("U=\"{LIGHT}\"")).unwrap();
    let start = xml[..at].rfind("<C ").unwrap();
    let end = start + xml[start..].find("</C>").unwrap() + 4;
    let (from, to) = lesen(xml);
    let light = xml[start..end].replacen(&from, &to, 1);
    assert_ne!(light, xml[start..end]);
    assert!(!light.contains(" WF="));
    custom(&light.replacen("<C ", "<C WF=\"96\" ", 1))
}

#[tokio::test]
async fn a_mood_changed_in_the_app_becomes_source() {
    for side in ["take", "keep"] {
        let h = start().await;
        let before = h.program();
        let app = dimmer(&before);
        h.ms.custom.lock().unwrap().push(app.clone());
        let v = h.check().await;
        assert_eq!(v["app"], json!([]), "{v}");
        assert_eq!(v["conflicts"][0]["uuid"], LIGHT, "{v}");
        assert_eq!(v["conflicts"][0]["moods"][0]["name"], "Lesen", "{v}");
        assert_eq!(v["conflicts"][0]["can_take"], true, "{v}");

        let (status, v) = h.settle(json!({LIGHT: side}), true).await;
        assert_eq!((status, &v["conflicts"]), (200, &json!([])), "{v}");
        assert_eq!(h.source() == SOURCE, side == "keep");
        assert_eq!(h.program(), before, "the Miniserver is as it was");
        // the app's file is still there, and nothing new
        let v = h.check().await;
        assert_eq!(
            (&v["changes"], &v["conflicts"]),
            (&json!([]), &json!([])),
            "{v}"
        );

        // something else in the app meanwhile
        h.draft("Buch").await;
        let other = custom("<C Type=\"DayTimer\" U=\"0f000000-0000-0009-ffff000000000000\"/>");
        h.ms.later.lock().unwrap().push(other);
        let (status, e) = h
            .send("POST", "save", Some(json!({"confirmed": true})))
            .await;
        assert_eq!(status, 200, "{e}");
        assert!(h.saved().await["error"].is_string());
        assert_eq!(h.program(), before);
        *h.ms.custom.lock().unwrap() = vec![app];
        h.ms.later.lock().unwrap().clear();

        let (status, e) = h
            .send("POST", "save", Some(json!({"confirmed": true})))
            .await;
        assert_eq!(status, 200, "{e}");
        assert_eq!(h.saved().await["error"], Value::Null);
        let xml = h.program();
        let at = xml.find("Name=\"Buch\"").unwrap();
        let tag = &xml[at..at + xml[at..].find('>').unwrap()];
        assert_eq!(tag.contains(" Q1=\"0\""), side == "take", "{tag}");
        let v = h.check().await;
        assert_eq!(
            (&v["changes"], &v["conflicts"]),
            (&json!([]), &json!([])),
            "{v}"
        );
    }
}

#[tokio::test]
async fn a_setting_changed_in_the_app_is_kept() {
    // As on an Intercom (live, 2026-12-12): the app's file is the program's
    // block with one more attribute, which a compile carries.
    let h = build("127.0.0.1:0", Duration::ZERO, true).await;
    let before = h.program();
    let at = before.find("Title=\"Rollo Süd\"").unwrap();
    let start = before[..at].rfind("<C ").unwrap();
    let end = start + before[start..].find("</C>").unwrap() + 4;
    let block = &before[start..end];
    assert!(!block[3..].contains("<C ") && !block.contains("NDOC"));
    h.ms.custom.lock().unwrap().push(custom(&block.replacen(
        "Title=\"Rollo Süd\"",
        "Title=\"Rollo Süd\" NDOC=\"aus der App\"",
        1,
    )));
    let v = h.check().await;
    assert_eq!(
        (&v["app"], &v["conflicts"]),
        (&json!([]), &json!([])),
        "{v}"
    );
    h.draft("Buch").await;
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    let xml = h.program();
    assert!(xml.contains("Buch"));
    assert!(
        xml.contains("Title=\"Rollo Süd\" NDOC=\"aus der App\""),
        "kept"
    );
}

/// The Tree branch of the example program, and the dimmer on it.
const BRANCH: &str = "15ea0aa7-022e-3e01-ffffed57184a04d2";
const DIMMER: &str = "218a0c88-01fc-57c8-ffffed57184a04d2";
/// What a device that was paired gets
const PAIRED: &str = "0f000000-0000-0031-ffff000000000000";

/// The custom change after a pairing, as the Miniserver writes it: the branch
/// with the new device alone.
fn paired_in(name: &str, serial: &str) -> (String, Vec<u8>) {
    custom(&format!(
        r#"<C Type="LoxCaption" V="179" U="{BRANCH}" Title="Tree Ast" Cl="0,0,0" WF="16793600" CaptionType="3" SubType="3" IntId="Unbekannt ">
<C Type="TreeDevice" V="179" U="{PAIRED}" Title="{name}" WF="16793600" Serial="{serial}" Installation="Keller" HwVersion="1" SubType="32780" TreeType="32780">
<IoData Pr="15ea0aa5-0125-3bbf-ffffed57184a04d2"/>
<C Type="Online" V="179" U="0f000000-0000-0032-ffff000000000000" Title="Onlinestatus {name}" Nio="1" WF="16797696" Idx="-1">
<Co K="Q" U="0f000000-0000-0034-00ff000000000000"/>
<Display Unit="&lt;v.1&gt;" StateOnly="true"/>
</C>
<C Type="TreeAactor" IName="AQ1" V="179" U="0f000000-0000-0033-ffff000000000000" Title="{name}" WF="151011328" Nio="1">
<Co K="I" U="0f000000-0000-0035-00ff000000000000"/>
</C>
</C>
</C>"#
    ))
}

/// The custom change after a replacement: the device with the new serial,
/// without its inputs and outputs.
fn replaced_by(serial: &str) -> (String, Vec<u8>) {
    custom(&format!(
        r#"<C Type="TreeDevice" V="179" U="{DIMMER}" Title="RGBW 24V Dimmer Tree" WF="16793600" Serial="{serial}" Installation="" HwVersion="1" SwitchBoard="" SubType="32780" TreeType="32780" PG="" SwitchBoardRow="1" SwitchBoardPos="1" Rgb="true">
<IoData Pr="15ea0aa5-0125-3bbf-ffffed57184a04d2"/>
</C>"#
    ))
}

impl House {
    /// Take over what `loxli` or the app paired or replaced.
    async fn take_device(&self, change: (String, Vec<u8>), seen: &str) {
        *self.ms.custom.lock().unwrap() = vec![change];
        let v = self.check().await;
        assert_eq!(v["app"], json!([]), "{v}");
        assert_eq!(v["changes"][0], seen, "{v}");
        let (status, v) = self.settle(json!({}), true).await;
        assert_eq!(status, 200, "{v}");
        assert_eq!(v["changes"], json!([]), "{v}");
    }

    /// The program the project starts from.
    fn base(&self) -> String {
        let base = Project::load(&self.root.join("lox.toml")).unwrap().base;
        std::fs::read_to_string(base).unwrap()
    }
}

#[tokio::test]
async fn a_paired_device_is_taken_over_and_stays() {
    let h = start().await;
    let change = paired_in("Stiege", "B0000009");
    h.take_device(change, "New: Stiege (TreeDevice) · Tree")
        .await;
    assert!(h.base().contains("Serial=\"B0000009\""));
    // its output can be connected
    let output = "0f000000-0000-0033-ffff000000000000";
    let link = json!({"from": LIGHT, "output": "AQ3", "to": output, "input": "I"});
    let body = json!({"connect": [link]});
    let (status, v) = h.send("PUT", "connections", Some(body)).await;
    assert_eq!(status, 200, "{v}");
    h.draft("Buch").await;
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    assert!(h.program().contains("Serial=\"B0000009\""));
}

#[tokio::test]
async fn a_replaced_device_is_taken_over_into_base_and_source() {
    let h = start().await;
    let seen =
        |from: &str, to: &str| format!("Changed: RGBW 24V Dimmer Tree · Serial  {from} → {to}");
    h.take_device(replaced_by("B0000001"), &seen("00000000", "B0000001"))
        .await;
    assert!(h.base().contains("Serial=\"B0000001\""));

    // the source names the device by its serial
    let source =
        "page \"Geräte\"\n\ndimmer = TreeDevice(\"RGBW 24V Dimmer Tree\", serial: \"B0000001\")\n";
    let page = h.root.join("pages/geraete.loxl");
    std::fs::write(&page, source).unwrap();
    git(&h.root, &["add", "."]);
    git(&h.root, &["commit", "-qm", "Devices"]);
    h.draft("Buch").await;
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    assert!(h.program().contains("Serial=\"B0000001\""));

    h.take_device(replaced_by("B0000008"), &seen("B0000001", "B0000008"))
        .await;
    assert!(h.base().contains("Serial=\"B0000008\""));
    let now = std::fs::read_to_string(&page).unwrap();
    assert_eq!(now, source.replace("B0000001", "B0000008"));
    h.draft("Lampe").await;
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    assert!(h.program().contains("Serial=\"B0000008\""));
}

impl House {
    /// Wait until the search or the pairing is where `is` wants it.
    async fn pairing(&self, is: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..500 {
            let v = self.get("pairing").await;
            if is(&v) {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{}", self.get("pairing").await);
    }

    /// Search until something is found. Its page, below `pairing/`.
    async fn finds(&self, search: Value) -> (String, Value) {
        let (status, v) = self.send("POST", "pairing", Some(search)).await;
        assert_eq!((status, &v["step"]), (200, &json!("searching")), "{v}");
        let v = self.pairing(|v| v["found"][0].is_object()).await;
        let serial = v["found"][0]["serial"].as_str().unwrap();
        (format!("pairing/{}/{serial}", v["id"]), v)
    }

    async fn ends(&self) -> Value {
        self.pairing(|v| v["step"] == "idle" || v["step"] == "done")
            .await
    }
}

const ROOM: &str = "15ea0aa5-0125-3bbf-ffffed57184a04d2";
/// A Touch Flex of the device list
const TOUCH: &str = "10000000-0000-0011-ffff000000000001";

#[tokio::test]
async fn a_new_device_is_found_and_paired() {
    let h = start().await;
    let v = h.get("pairing/places").await;
    assert_eq!(v["tree"][0]["name"], "Loxone Miniserver - Tree", "{v}");
    assert_eq!(v["air"].as_array().unwrap().len(), 2, "{v}");

    let (page, v) = h.finds(json!({"tech": "tree"})).await;
    let found = &v["found"][0];
    assert_eq!(found["kind"], "Touch Tree", "{v}");
    assert_eq!(found["via"], "Loxone Miniserver - Tree", "{v}");
    assert_eq!(found["takes"], json!(["room", "place"]), "{v}");
    let form = h.get(&page).await;
    let rooms = form["rooms"].as_array().unwrap();
    assert!(rooms.iter().any(|r| r["uuid"] == ROOM), "{form}");

    // what the Miniserver keeps of it, for the look afterwards
    *h.ms.custom.lock().unwrap() = vec![paired_in("Stiege", "B0000009")];
    let bad = json!({"name": "Stiege/Keller"});
    let (status, e) = h.send("POST", &page, Some(bad)).await;
    assert_eq!(status, 422, "{e}");
    let body = json!({"name": "Stiege", "room": ROOM, "place": "Keller"});
    let (status, v) = h.send("POST", &page, Some(body)).await;
    assert_eq!((status, &v["step"]), (200, &json!("pairing")), "{v}");
    let v = h.ends().await;
    assert_eq!(v["error"], Value::Null, "{v}");
    assert_eq!(v["done"]["uuid"], PAIRED, "{v}");
    let sent = h.learn.sent();
    let create: Vec<_> = sent.iter().filter(|c| c.starts_with("create/")).collect();
    assert_eq!(
        create,
        [&format!(
            r#"create/50:4F:94:00:00:01|13000001/B0000009/{{"name":"Stiege","place":"Keller","roomUuid":"{ROOM}"}}"#
        )]
    );
    assert_eq!(sent.last().unwrap(), "stop", "{sent:?}");

    // it waits for somebody to take it over
    for _ in 0..200 {
        if h.get("outside").await["changes"][0].is_string() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let v = h.get("outside").await;
    assert_eq!(v["changes"][0], "New: Stiege (TreeDevice) · Tree", "{v}");
}

#[tokio::test]
async fn a_device_of_another_kind_needs_a_yes_to_replace_one() {
    let h = start().await;
    let (page, v) = h.finds(json!({"replaces": TOUCH})).await;
    assert_eq!(v["replaces"], TOUCH, "{v}");
    let why = v["found"][0]["against"].as_str().unwrap();
    assert!(why.contains("Touch Tree instead of Touch Flex Tree"), "{v}");
    let (status, e) = h.send("POST", &page, Some(json!({}))).await;
    assert_eq!((status, &e["error"]), (422, &json!(why)), "{e}");
    assert!(!h.learn.sent().iter().any(|c| c.starts_with("replace")));

    let yes = json!({"confirmed": true});
    let (status, e) = h.send("POST", &page, Some(yes)).await;
    assert_eq!(status, 200, "{e}");
    let v = h.ends().await;
    assert_eq!(v["done"]["uuid"], TOUCH, "{v}");
    assert_eq!(v["done"]["replaced"], "B0000002", "{v}");
    let sent = format!("replace/B0000009/{TOUCH}");
    assert!(h.learn.sent().contains(&sent), "{:?}", h.learn.sent());
}

#[tokio::test]
async fn a_device_of_the_same_kind_replaces_one_at_once() {
    let h = start().await;
    h.learn.found.lock().unwrap()[0]["type"] = json!("TouchFlexTree");
    let (page, v) = h.finds(json!({"replaces": TOUCH})).await;
    assert_eq!(v["found"][0]["against"], Value::Null, "{v}");
    let (status, e) = h.send("POST", &page, Some(json!({}))).await;
    assert_eq!(status, 200, "{e}");
    assert_eq!(h.ends().await["done"]["uuid"], TOUCH);
}

#[tokio::test]
async fn a_refused_device_can_be_tried_again() {
    let h = start().await;
    *h.learn.code.lock().unwrap() = 405;
    let (page, _) = h.finds(json!({"tech": "tree"})).await;
    h.send("POST", &page, Some(json!({"name": "Stiege"}))).await;
    let v = h.ends().await;
    let e = v["error"].as_str().unwrap();
    assert!(e.contains("already in use"), "{v}");
    assert_eq!(v["found"][0]["serial"], "B0000009", "{v}");

    *h.learn.code.lock().unwrap() = 200;
    h.send("POST", &page, Some(json!({"name": "Stiege"}))).await;
    assert_eq!(h.ends().await["step"], "done");
}

#[tokio::test]
async fn a_search_ends_when_it_is_stopped_or_another_starts() {
    let h = start().await;
    let (first, _) = h.finds(json!({"tech": "tree"})).await;
    let (second, _) = h.finds(json!({"tech": "tree"})).await;
    assert_ne!(first, second);
    let (status, e) = h.send("GET", &first, None).await;
    assert_eq!(status, 422, "{e}");
    h.send("DELETE", "pairing", None).await;
    let v = h.ends().await;
    assert_eq!(v["error"], Value::Null, "{v}");
    // what it found stays
    assert_eq!(v["found"][0]["serial"], "B0000009", "{v}");
    let sent = h.learn.sent();
    let ends = |c: &&String| *c == "stop";
    assert_eq!(sent.iter().filter(ends).count(), 2, "{sent:?}");
    assert_eq!(sent[1], "stop", "the first ends before the second starts");
}

#[tokio::test]
async fn nothing_is_paired_during_a_save_and_a_save_ends_the_search() {
    let h = house("127.0.0.1:0", Duration::from_millis(400)).await;
    let (page, _) = h.finds(json!({"tech": "tree"})).await;
    h.draft("Buch").await;
    let (status, e) = h.send("POST", "save", None).await;
    assert_eq!(status, 200, "{e}");
    let (status, e) = h.send("POST", &page, Some(json!({}))).await;
    assert_eq!(status, 422, "{e}");
    assert_eq!(h.ends().await["step"], "idle");
    assert_eq!(h.saved().await["error"], Value::Null);
    assert!(!h.learn.sent().iter().any(|c| c.starts_with("create")));
}

#[tokio::test]
async fn a_rule_made_in_the_app_is_kept() {
    let h = build("127.0.0.1:0", Duration::ZERO, true).await;
    let uuid = "20977539-0091-1f77-ffff504f94112233";
    let rule = rule_xml(0x77, "Neu in der App").replace(
        "Px=\"5952\" Py=\"768\" Px2=\"8640\" Py2=\"1656\"",
        "WF=\"16793600\"",
    );
    h.ms.custom.lock().unwrap().push(custom(
        &rule.replace("</IoData>", "</IoData><TPC UL=\"\" GL=\"\"/>"),
    ));
    let v = h.check().await;
    assert_eq!(v["app"], json!([]), "{v}");
    assert_eq!(
        v["changes"],
        json!(["Automatic rule Neu in der App: new"]),
        "{v}"
    );
    let (status, v) = h.settle(json!({}), true).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(h.check().await["changes"], json!([]));
    h.draft("Buch").await;
    let s = h.save().await;
    assert_eq!(s["error"], Value::Null, "{s}");
    let xml = h.program();
    assert!(xml.contains(uuid) && xml.contains("Buch"));
    assert!(!xml.contains("<TPC"));
    assert_eq!(h.check().await["changes"], json!([]));
}

#[tokio::test]
async fn the_pages_of_the_program() {
    let h = build("127.0.0.1:0", Duration::ZERO, true).await;
    let (status, pages) = h.send("GET", "pages", None).await;
    assert_eq!(status, 200, "{pages}");
    let has_light = |p: &&Value| {
        let blocks = p["blocks"].as_array().unwrap();
        blocks.iter().any(|b| b["uuid"] == LIGHT)
    };
    let page = pages.as_array().unwrap().iter().find(has_light).unwrap();
    assert_eq!(page["changes"], 0);
    let path = format!("pages/{}", page["uuid"].as_str().unwrap());
    let status_of = |p: &Value| -> Value {
        let blocks = p["blocks"].as_array().unwrap();
        blocks.iter().find(|b| b["uuid"] == LIGHT).unwrap()["status"].clone()
    };
    assert_eq!(status_of(&h.send("GET", &path, None).await.1), Value::Null);
    h.draft("Buch").await;
    assert_eq!(status_of(&h.send("GET", &path, None).await.1), "changed");
    let (_, pages) = h.send("GET", "pages", None).await;
    let page = pages.as_array().unwrap().iter().find(has_light).unwrap();
    assert_eq!(page["changes"], 1);

    let (status, block) = h.send("GET", &format!("block/{LIGHT}"), None).await;
    assert_eq!((status, &block["block"]["uuid"]), (200, &json!(LIGHT)));
    let (status, _) = h.send("GET", "pages/nothing", None).await;
    assert_eq!(status, 404);
}

/// Somebody makes a user in the app.
fn new_user(ms: &Fake) {
    let uuid = crate::push_users::tests::BOB;
    let xml = format!(
        "<C Type=\"User\" V=\"179\" U=\"{uuid}\" Title=\"bob\" WF=\"16793600\" UsR=\"32\" LastEdit=\"9\"><HP H=\"aa\" Sc=\"3\" S=\"bb\" Alg=\"1\"/></C>"
    );
    let data = archive::compress_loxcc(xml.as_bytes()).unwrap();
    (ms.custom.lock().unwrap()).push((format!("{uuid}.LoxCC"), data));
    (ms.users.lock().unwrap()).push(crate::push_users::tests::user(uuid, "bob", 9));
}

#[tokio::test]
async fn a_user_made_in_the_app_is_taken_over() {
    let h = start().await;
    new_user(&h.ms);
    let v = h.check().await;
    assert_eq!(v["app"][0]["title"], "User bob", "{v}");
    assert_eq!(v["app"][0]["lines"][0], "+ New");
    assert_eq!(v["app"][0]["can_take"], true);

    // nothing else saves meanwhile
    h.draft("Buch").await;
    assert!(
        h.save().await["error"]
            .as_str()
            .unwrap()
            .contains("outside")
    );

    let checked = h.get("outside").await["checked"].clone();
    let take = |confirmed: bool| json!({"checked": checked, "confirmed": confirmed});
    let (status, _) = h.send("POST", "outside/app", Some(take(false))).await;
    assert_eq!(status, 422);

    // not what the person saw
    new_user(&h.ms);
    let (status, e) = h.send("POST", "outside/app", Some(take(true))).await;
    assert_eq!(status, 200, "{e}");
    assert!(h.saved().await["error"].is_string());
    assert!(!h.program().contains("Title=\"bob\""));
    h.ms.custom.lock().unwrap().pop();
    h.ms.users.lock().unwrap().pop();

    h.check().await;
    let checked = h.get("outside").await["checked"].clone();
    let body = json!({"checked": checked, "confirmed": true});
    let (status, e) = h.send("POST", "outside/app", Some(body)).await;
    assert_eq!(status, 200, "{e}");
    assert_eq!(h.saved().await["error"], Value::Null);
    assert!(h.program().contains("Title=\"bob\" WF=\"16384\""));
    assert!(h.program().contains("Buch"));
    assert_eq!(h.get("outside").await["app"], json!([]));
    assert_eq!(h.check().await["app"], json!([]));
}

#[tokio::test]
async fn taking_over_a_user_alone_is_a_save() {
    let h = start().await;
    new_user(&h.ms);
    let checked = h.check().await["checked"].clone();
    let body = json!({"checked": checked, "confirmed": true});
    h.send("POST", "outside/app", Some(body)).await;
    assert_eq!(h.saved().await["error"], Value::Null);
    let saves = h.get("saves").await;
    assert_eq!(saves[0]["subject"], "Take over changes from the app");
    assert_eq!(saves[0]["can_undo"], false);
}

/// Two lights from a template that share the template's default moods.
#[test]
fn a_light_with_shared_moods_gets_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let source = "page \"Licht Wohnzimmer\"

moods standard
\t\"Viel Licht\": all on
end

template Licht(titel: string, stimmungen: moods = standard)
\tlc = LightController2(\"{titel}\")

\tlc.moods = stimmungen
end

# the hall
gang = Licht(titel: \"Gang\")
bad = Licht(titel: \"Bad\")
";
    let file = project(dir.path(), source);
    let mut ws = Workspace::open(&file, &Draft::default()).unwrap();
    let c = ws.compile().unwrap();
    let uuid = c.lock.objects["gang_lc"].uuid.clone();
    // pin the identities, as a push would
    c.lock.save(&ws.project.lock).unwrap();
    let edits: Vec<moods::MoodEdit> = serde_json::from_value(json!([
        {"name": "Viel Licht", "was": "Viel Licht", "levels": {}},
        {"name": "Nacht", "was": null, "levels": {}},
    ]))
    .unwrap();
    let v = moods::view(&ws, &c, &uuid, &Value::Null).unwrap();
    assert_eq!((v.shared, v.linked), (1, false));
    moods::edit(&mut ws, &c, &uuid, &edits).unwrap();
    let text = &ws.files["licht.loxl"];
    assert!(
        text.contains("moods gang_stimmungen\n\t\"Viel Licht\""),
        "{text}"
    );
    assert!(
        text.contains(
            "end\n\n# the hall\ngang = Licht(titel: \"Gang\", stimmungen: gang_stimmungen)"
        ),
        "{text}"
    );
    assert!(text.contains("bad = Licht(titel: \"Bad\")"), "{text}");
    let c = ws.compile().unwrap();
    let v = moods::view(&ws, &c, &uuid, &Value::Null).unwrap();
    assert_eq!(v.shared, 0);
    let names: Vec<_> = v.moods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Viel Licht", "Nacht"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn shows_the_hardware_in_three_ways() {
    let h = build("127.0.0.1:0", Duration::ZERO, true).await;
    // this Miniserver has no FTP
    let cfg = Config {
        data_dir: h._dir.path().to_path_buf(),
        ..Default::default()
    };
    let cache = crate::snapshot::cache_path(&cfg);
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, h.program()).unwrap();
    for by in ["connection", "room", "function"] {
        let v = h.get(&format!("hardware?by={by}")).await;
        assert!(v["no_status"].is_null(), "{v}");
        assert!(!v["tree"].as_array().unwrap().is_empty(), "{by}");
        assert_eq!(v["functions"]["relay"], "Relays");
    }
    let v = h.get("hardware").await;
    assert_eq!(v["tree"][0]["type"], "Miniserver");
    assert_eq!(h.status("hardware?by=color").await, 400);
}

/// A house to try the pages with, without a Miniserver:
/// `cargo test web::tests::demo -- --ignored`, then http://127.0.0.1:8490
///
/// `LOX_DEMO` is what changed outside: `git`, `config`, `version`, `app` or `users`. `ai` adds an
/// assistant that follows a script.
///
/// To try the assistant with a language model and another house:
/// `LOX_DEMO_PROJECT=<dir> LOX_WEB_AI_URL=… LOX_WEB_AI_MODEL=… LOX_WEB_AI_KEY=…`.
/// It works on a copy, and never connects to a Miniserver. The rooms come from
/// the newest backup ZIP next to the project's base.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn demo() {
    let listen = std::env::var("LOX_DEMO_LISTEN").unwrap_or("127.0.0.1:8490".into());
    let h = match ai::demo(&listen).await {
        Some(h) => h,
        None if std::env::var("LOX_DEMO").as_deref() == Ok("people") => {
            let h = people::house(&listen, Duration::from_secs(1), true).await;
            let tag = json!({"id": people::TAG});
            *h.ms.people.touch.lock().unwrap() = Some((Duration::from_secs(6), tag));
            h.ms.care.fill();
            *h.ms.care.slow_file.lock().unwrap() = Duration::from_secs(2);
            h
        }
        None if std::env::var("LOX_DEMO").as_deref() == Ok("numbers") => {
            numbers::house(&listen).await
        }
        None => build(&listen, Duration::from_secs(1), true).await,
    };
    println!("{}", h.root.display());
    // every device of the program works, each with its own serial number
    let mut program = h.program();
    let none = "Serial=\"00000000\"";
    for n in 1..=program.matches(none).count() {
        program = program.replacen(none, &format!("Serial=\"B00000{n:02}\""), 1);
    }
    let doc = loxone_config::LoxoneDoc::parse(program.as_bytes()).unwrap();
    let devices = crate::hardware::program_devices(&doc).into_iter().map(|d| {
        let (tag, id) = match d.block_type.as_str() {
            "LoxLIVE" => ("Miniserver", "MAC"),
            "LoxTree" => ("TreeBranch", "Serial"),
            _ => ("TreeDevice", "Serial"),
        };
        let serial = d.serial.unwrap_or_default();
        let name = d.title;
        format!("<{tag} Name=\"{name}\" {id}=\"{serial}\" Version=\"17.3.12.11\"/>")
    });
    let status = format!("<Status>{}</Status>", devices.collect::<String>());
    *h.ms.status.lock().unwrap() = Some(status);
    // this Miniserver has no FTP: the list of devices reads the cache
    let cfg = Config {
        data_dir: h._dir.path().to_path_buf(),
        ..Default::default()
    };
    let cache = crate::snapshot::cache_path(&cfg);
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, program).unwrap();
    match std::env::var("LOX_DEMO").as_deref() {
        Ok("git") => {
            let other = h.other();
            h.draft("Buch").await;
            other.push(
                &[(
                    "pages/licht.loxl",
                    &SOURCE.replace("\"Lesen\":", "\"Roman\" was \"Lesen\":"),
                )],
                "Rename a mood",
            );
        }
        Ok("version") => {
            h.config("ConfigVersion=\"1", "ConfigVersion=\"2");
        }
        Ok("config") => {
            h.with_limits().await;
            let (from, to) = lesen(&h.program().replace("Buch", "Lesen"));
            h.config(&from.replace("Lesen", "Buch"), &to.replace("Lesen", "Buch"));
            h.config("Title=\"LED-Streifen\"", "Title=\"Streifen\"");
            h.set("Zu nass", "Def=\"70\"", "Def=\"65\"");
        }
        Ok("users") => new_user(&h.ms),
        Ok("app") => {
            let xml = format!("<C Type=\"LightController2\" U=\"{LIGHT}\"/>");
            let data = archive::compress_loxcc(xml.as_bytes()).unwrap();
            h.ms.custom
                .lock()
                .unwrap()
                .push((format!("{LIGHT}.LoxCC"), data));
            h.draft("Buch").await;
        }
        _ => {}
    }
    std::future::pending::<()>().await;
}

// ── Trying moods ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_mood_can_be_tried_on_the_lamps() {
    let mut st = structure();
    let mut subs = serde_json::Map::new();
    for (n, typ) in [(1, "Switch"), (2, "ColorPickerV2")] {
        let sub = json!({"name": "Lampe", "type": typ, "states": {}});
        subs.insert(format!("{LIGHT}/AI{n}"), sub);
    }
    st["controls"][LIGHT]["subControls"] = subs.into();
    let dir = tempfile::tempdir().unwrap();
    let file = project(dir.path(), SOURCE);
    let h = house_at("127.0.0.1:0", Duration::ZERO, dir, file, Some(st), None).await;
    let levels = |kelvin: u16| {
        Some(json!({"levels": {
            "1": {"kind": "on"},
            "2": {"kind": "white", "percent": 40, "kelvin": kelvin},
            "9": {"kind": "on"},
        }}))
    };
    let (status, v) = h.send("POST", &format!("try/{LIGHT}"), None).await;
    assert_eq!(status, 200, "{v}");
    let path = format!("try/{}", v["id"].as_str().unwrap());
    for kelvin in [2700, 2700, 4000] {
        assert_eq!(h.send("PUT", &path, levels(kelvin)).await.0, 200);
    }
    assert_eq!(h.send("PUT", &path, levels(100)).await.0, 422);
    assert_eq!(h.send("DELETE", &path, None).await.0, 200);
    assert_eq!(
        *h.ms.commands.lock().unwrap(),
        [
            "AI1/on",
            "AI2/temp(40,2700)",
            "AI2/temp(40,4000)",
            "changeTo/1"
        ]
        .map(|c| format!("{LIGHT}/{c}"))
    );
    // late messages change nothing
    assert_eq!(h.send("PUT", &path, levels(3000)).await.0, 410);
    assert_eq!(h.send("DELETE", &path, None).await.0, 200);
    assert_eq!(h.ms.commands.lock().unwrap().len(), 4);
    // nothing of it is in the draft
    assert_eq!(h.get("draft").await["files"], json!({}));

    // somebody else tries: the first one's lamps go back
    let (_, v) = h.send("POST", &format!("try/{LIGHT}"), None).await;
    let path = format!("try/{}", v["id"].as_str().unwrap());
    h.send("PUT", &path, levels(2700)).await;
    let (status, _) = h.send("POST", &format!("try/{LIGHT}"), None).await;
    assert_eq!(status, 200);
    let last = h.ms.commands.lock().unwrap().last().cloned();
    assert_eq!(last, Some(format!("{LIGHT}/changeTo/1")));
    assert_eq!(h.send("PUT", &path, levels(2700)).await.0, 410);

    assert_eq!(h.send("POST", "try/nothing", None).await.0, 422);
}

// ── The Miniserver's health ──────────────────────────────────────────────────

#[tokio::test]
async fn shows_how_the_miniserver_is() {
    let h = start().await;
    let s = h.get("system").await;
    assert_eq!(s["firmware"], "16.1.11.6");
    assert_eq!(s["program"], "running");
    assert_eq!(s["diag"]["cpu"], 12.0);
    assert_eq!(s["heap"], 25.0);
    let bath = &s["devices"].as_array().unwrap()[0];
    assert_eq!(bath["name"], "Klima Bad");
    assert_eq!(bath["problem"], 3);

    let log = h.get("system/log").await;
    assert_eq!(log["read"], 3);
    assert_eq!(
        log["lines"][0]["text"],
        "Mail to someone@example.com failed"
    );
    let found = h.get("system/log?find=OFFLINE").await;
    assert_eq!(found["found"], 1);
    assert_eq!(found["lines"][0]["time"], "2026-12-12 10:05:00.000");
    assert_eq!(h.get("system/log?level=error").await["found"], 0);
    let grouped = h.get("system/log?group=true").await;
    assert_eq!(grouped["groups"].as_array().unwrap().len(), 3);
    assert_eq!(grouped["groups"][0]["count"], 1);
    assert_eq!(grouped["lines"], Value::Null);

    let a = h.get("attention").await;
    assert_eq!(a["errors"], 0);
    assert_eq!(a["errorGroups"], json!([]));
    assert!(h.get("lint").await.is_array());
    assert_eq!(a["cpu"], Value::Null);
    assert_eq!(a["sdError"], false);

    // no meters in this house
    let e = h.get("energy").await;
    assert_eq!(e["flow"], Value::Null);
    assert_eq!(e["top"], json!([]));
}

#[tokio::test]
async fn shows_the_values_of_a_day() {
    let mut st = structure();
    st["controls"]["0b-1"] = json!({
        "name": "Temperatur Bad", "type": "InfoOnlyAnalog", "room": "r1",
        "states": {"value": "s9"},
        "statisticV2": {"groups": [{"id": 1, "mode": 8, "dataPoints": [{"output": "value", "title": "Temperatur"}]}]},
    });
    let dir = tempfile::tempdir().unwrap();
    let file = project(dir.path(), SOURCE);
    st["globalStates"] = json!({"operatingMode": "g1", "sunrise": "g2", "notifications": "g9"});
    st["operatingModes"] = json!({"8": "Samstag"});
    let h = house_at("127.0.0.1:0", Duration::ZERO, dir, file, Some(st), None).await;
    let house = h.get("house").await;
    // the page shows the mode, and sunrise and sunset
    assert_eq!(
        house["globals"],
        json!({"operatingMode": "g1", "sunrise": "g2"})
    );
    assert_eq!(house["modes"]["8"], "Samstag");
    let stats: Vec<&Value> = (house["controls"].as_array().unwrap().iter())
        .filter(|c| c["stats"] == true)
        .map(|c| &c["name"])
        .collect();
    assert_eq!(stats, [&json!("Temperatur Bad")]);

    let c = h.get("curve/0b-1?day=2025-12-12").await;
    assert_eq!(c["names"], json!(["Temperatur"]));
    let values: Vec<&Value> = c["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["v"][0])
        .collect();
    assert_eq!(values, [&json!(20.5), &json!(18.0), &json!(22.25)]);

    let (status, _) = h.send("GET", &format!("curve/{LIGHT}"), None).await;
    assert_eq!(status, 404);
    let (status, e) = h.send("GET", "curve/0b-1?day=../../x", None).await;
    assert_eq!(status, 422, "{e}");
}

#[tokio::test]
async fn shows_the_energy_of_a_period() {
    let mut st = structure();
    let node = |t: &str, name: &str, u: &str| json!({"nodeType": t, "title": name, "ctrlUuid": u});
    st["controls"]["0e-1"] = json!({
        "name": "Energy", "type": "EFM", "room": "r1", "states": {},
        "details": {"actualFormat": "%.3fkW", "nodes": [node("Load", "House", "0e-2"), node("Production", "Roof", "0e-3")]},
    });
    st["controls"]["0e-2"] = json!({
        "name": "House", "type": "Meter", "room": "r1", "states": {},
        "statisticV2": {"groups": [
            {"id": "2", "mode": 11, "accumulated": true, "dataPoints": [{"output": "total", "title": "Reading"}]},
        ]},
    });
    st["controls"]["0e-3"] = json!({
        "name": "Roof", "type": "Meter", "room": "r1", "states": {},
    });
    let dir = tempfile::tempdir().unwrap();
    let file = project(dir.path(), SOURCE);
    let h = house_at("127.0.0.1:0", Duration::ZERO, dir, file, Some(st), None).await;

    // the Miniserver of the tests answers with 12 December 2025
    let e = h.get("energy/history?until=2025-12-13&days=3").await;
    assert_eq!(e["unit"], "kW");
    let days: Vec<(&Value, bool)> = (e["days"].as_array().unwrap().iter())
        .map(|d| (&d["day"], d["consumption"].is_number()))
        .collect();
    assert_eq!(
        days,
        [
            (&json!("2025-12-11"), false),
            (&json!("2025-12-12"), true),
            (&json!("2025-12-13"), false)
        ]
    );
    assert_eq!(e["total"]["own"], Value::Null, "no grid meter");
    assert_eq!(e["missing"], json!(["Roof"]));
    assert_eq!(e["power"], json!([]));

    for wrong in ["until=tomorrow", "until=2999-01-01", "days=0", "days=367"] {
        let (status, m) = h
            .send("GET", &format!("energy/history?{wrong}"), None)
            .await;
        assert_eq!(status, 422, "{wrong}: {m}");
    }
}

#[tokio::test]
async fn the_pages_switch_what_is_harmless_and_ask_for_the_rest() {
    let h = build("127.0.0.1:0", Duration::ZERO, true).await;
    let act =
        async |uuid: &str, body: Value| h.send("POST", &format!("act/{uuid}"), Some(body)).await;
    let (status, v) = act(LIGHT, json!({"action": "off"})).await;
    assert_eq!(status, 200, "{v}");
    assert!(v["command"].as_str().unwrap().starts_with("loxli "), "{v}");
    let (status, v) = act(&h.uuids["leselampe"], json!({"action": "on"})).await;
    assert_eq!(status, 200, "{v}");
    // a switch that may open a door asks first
    let door = &h.uuids["oeffner"];
    let (status, v) = act(door, json!({"action": "on"})).await;
    assert_eq!(status, 428, "{v}");
    let (status, v) = act(door, json!({"action": "on", "confirmed": true})).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(act(LIGHT, json!({"action": "up"})).await.0, 422);
    assert_eq!(act("nothing", json!({"action": "on"})).await.0, 404);
    assert_eq!(
        *h.ms.commands.lock().unwrap(),
        [
            format!("{LIGHT}/changeTo/778"),
            format!("{}/on", h.uuids["leselampe"]),
            format!("{door}/on"),
        ]
    );
}
