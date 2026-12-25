//! Pair a device a search found, or put it in the place of a paired one:
//! `livelearn/create` and `livelearn/replace`, the calls of the Loxone App's
//! device search.
//!
//! Read from the Loxone App 17.3.12.11 and tested live with a Tree device
//! (2026-12-23, firmware 17.3). An Air device has not been tried.
//! docs/research/2026-12-pairing-over-http.md has the protocol and the tests.
//!
//! The write goes out once, while the search that found the device is still
//! running, as in the app. The device list says afterwards what happened.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::ops::ControlFlow;
use std::time::Duration;

use crate::livelearn::{
    self, Base, Clock, Found, Http, KEEPALIVE, KEEPALIVE_CMD, NEEDS_RIGHTS, PairedDevice, Reply,
    capability, normalize_serial,
};
use crate::usermgmt::uri_component;

/// From this firmware on, a device says whether it takes a room.
const ROOM_CAPABILITY_SINCE: [u64; 4] = [16, 2, 11, 8];

/// How long the question before the pairing may stay open, with the search
/// running.
const ASK_FOR: Duration = Duration::from_secs(120);

/// How long the device list may take to show the change. A Tree device was in
/// it at once, and the program ran on.
const LIST_WITHIN: Duration = Duration::from_secs(60);
const LIST_EVERY: Duration = Duration::from_secs(2);

/// What to do before the next upload of a program. The Miniserver keeps the
/// pairing as a custom change, which an upload deletes.
pub const BEFORE_NEXT_PUSH: &str = "Run `loxli config merge` in your project before the next \
     `loxli config push`. It takes the device over.";

/// What a new device is given.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    /// `None`: the name the device reports
    pub name: Option<String>,
    /// UUID and name
    pub room: Option<(String, String)>,
    pub place: Option<String>,
    pub description: Option<String>,
    pub switchboard: Option<String>,
    pub row: Option<u8>,
    pub column: Option<u8>,
    /// UUID and name
    pub light_group: Option<(String, String)>,
    /// Let the Miniserver create its basic program blocks for the device
    pub autoconfig: bool,
}

impl Settings {
    /// Refuse a text the Loxone App does not let into its form. A `/` would
    /// also split the command. `called` says how the user knows a setting.
    pub fn check_texts(&self, called: impl Fn(&str) -> String) -> Result<()> {
        for (setting, text) in [
            ("name", &self.name),
            ("place", &self.place),
            ("description", &self.description),
            ("switchboard", &self.switchboard),
        ] {
            let Some(text) = text else { continue };
            let option = called(setting);
            if text.trim().is_empty() {
                bail!("{option} is empty.");
            }
            let odd = |c: &char| !(c.is_alphanumeric() || " _&.-\\+()'`".contains(*c));
            if let Some(c) = text.chars().find(odd) {
                bail!(
                    "{option} cannot contain '{}'. Use letters, digits, spaces and & . - _ + ( ) '.",
                    c.escape_debug()
                );
            }
        }
        Ok(())
    }

    /// Refuse what `found` cannot be given.
    fn check_against(
        &self,
        found: &Found,
        firmware: Option<[u64; 4]>,
        front: &dyn Front,
    ) -> Result<()> {
        let mask = offers(found, firmware);
        let wanted = [
            ("place", self.place.is_some(), capability::PLACE),
            (
                "switchboard",
                self.switchboard.is_some(),
                capability::SWITCHBOARD,
            ),
            ("row", self.row.is_some(), capability::ROW),
            ("column", self.column.is_some(), capability::COLUMN),
            ("autoconfig", self.autoconfig, capability::AUTOCONFIG),
            (
                "light-group",
                self.light_group.is_some(),
                capability::LIGHT_GROUP,
            ),
            ("room", self.room.is_some(), capability::ROOM),
        ];
        let refused: Vec<String> = wanted
            .iter()
            .filter(|(_, given, bit)| *given && mask & bit == 0)
            .map(|(setting, ..)| front.setting(setting))
            .collect();
        if refused.is_empty() {
            return Ok(());
        }
        let offers = if found.capability_names.is_empty() {
            format!(
                "only {} and {}",
                front.setting("name"),
                front.setting("description")
            )
        } else {
            found
                .capability_names
                .iter()
                .map(|n| front.setting(n))
                .collect::<Vec<_>>()
                .join(", ")
        };
        bail!(
            "{} ({}) does not take {}. It takes: {offers}.",
            found.serial,
            found.kind,
            refused.join(", ")
        )
    }

    fn json(&self, found: &Found) -> Value {
        let mut m = Map::new();
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(v) = value {
                m.insert(key.into(), v);
            }
        };
        put("name", Some(json!(self.name_for(found))));
        put("roomUuid", self.room.as_ref().map(|(uuid, _)| json!(uuid)));
        put("place", self.place.as_ref().map(|v| json!(v.trim())));
        put(
            "description",
            self.description.as_ref().map(|v| json!(v.trim())),
        );
        put(
            "switchboard",
            self.switchboard.as_ref().map(|v| json!(v.trim())),
        );
        put("row", self.row.map(|v| json!(v)));
        put("column", self.column.map(|v| json!(v)));
        put(
            "groupID",
            self.light_group.as_ref().map(|(uuid, _)| json!(uuid)),
        );
        put("autoconfig", self.autoconfig.then_some(json!(true)));
        Value::Object(m)
    }

    fn name_for<'a>(&'a self, found: &'a Found) -> &'a str {
        match (&self.name, &found.name) {
            (Some(n), _) => n.trim(),
            (None, Some(n)) => n,
            (None, None) => &found.kind,
        }
    }

    /// `"Hall" in Kitchen, place "Door", …`
    pub fn summary(&self, found: Option<&Found>) -> String {
        let mut s = match (&self.name, found) {
            (None, None) => "the name it reports".to_string(),
            (Some(n), None) => format!("\"{}\"", n.trim()),
            (_, Some(f)) => format!("\"{}\"", self.name_for(f)),
        };
        if let Some((_, room)) = &self.room {
            s.push_str(&format!(" in {room}"));
        }
        for (what, text) in [
            ("place", self.place.as_deref()),
            ("switchboard", self.switchboard.as_deref()),
            (
                "light group",
                self.light_group.as_ref().map(|(_, n)| n.as_str()),
            ),
            ("description", self.description.as_deref()),
        ] {
            if let Some(t) = text {
                s.push_str(&format!(", {what} \"{}\"", t.trim()));
            }
        }
        for (what, n) in [("row", self.row), ("column", self.column)] {
            if let Some(n) = n {
                s.push_str(&format!(", {what} {n}"));
            }
        }
        if self.autoconfig {
            s.push_str(", with the Miniserver's basic program blocks");
        }
        s
    }
}

/// What `found` can be given, as [`capability`] bits. Older firmware does not
/// say that a device takes a room, but each one does.
pub fn offers(found: &Found, firmware: Option<[u64; 4]>) -> u64 {
    let room = if firmware.is_some_and(|f| f < ROOM_CAPABILITY_SINCE) {
        capability::ROOM
    } else {
        0
    };
    found.capabilities.unwrap_or(0) | room
}

/// What to do with the device once it is found.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Create(Settings),
    /// Put it in the place of this one
    Replace(PairedDevice),
}

/// `create/<Miniserver>|<base>/<serial>/<settings>`, with the Miniserver's
/// serial written as a MAC. The app sends the JSON inside an encrypted
/// command; in a plain path it has to be percent-encoded.
fn create_cmd(found: &Found, base: &Base, settings: &Value) -> String {
    let ext = found.base.as_deref().unwrap_or(&base.serial);
    let target = match &found.ms_serial {
        Some(ms) => format!("{}%7C{}", as_mac(ms), uri_component(ext)),
        None => uri_component(ext),
    };
    format!(
        "jdev/sps/livelearn/create/{target}/{}/{}",
        found.serial,
        uri_component(&settings.to_string())
    )
}

/// `replace/<new serial>/<UUID of the old device>`. The app names no base and
/// sends no settings: the new device takes over those of the old one.
fn replace_cmd(new_serial: &str, old_uuid: &str) -> String {
    format!("jdev/sps/livelearn/replace/{new_serial}/{old_uuid}")
}

/// `504F94000001` → `50:4F:94:00:00:01`; one with colons stays.
fn as_mac(serial: &str) -> String {
    if serial.contains(':') || !serial.is_ascii() {
        return serial.to_string();
    }
    serial
        .as_bytes()
        .chunks(2)
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .collect::<Vec<_>>()
        .join(":")
}

/// The commands [`run`] would send on `base`, readable: not percent-encoded,
/// and with `<name>` for what only the device knows.
pub fn preview(serial: &str, change: &Change, base: &Base) -> Vec<String> {
    let write = match change {
        Change::Create(s) => {
            let unknown = Found {
                serial: serial.to_string(),
                kind: String::new(),
                name: Some("<the name it reports>".into()),
                base: None,
                ms_serial: None,
                capabilities: None,
                capability_names: Vec::new(),
            };
            format!(
                "jdev/sps/livelearn/create/{}|{}/{serial}/{}",
                as_mac(&base.ms_serial),
                base.serial,
                s.json(&unknown)
            )
        }
        Change::Replace(old) => replace_cmd(serial, &old.uuid),
    };
    vec![
        livelearn::search_cmd(&base.target),
        KEEPALIVE_CMD.to_string(),
        write,
        livelearn::STOP.to_string(),
    ]
}

/// Types the app lets replace each other.
const GENERATIONS: &[&[&str]] = &[
    &["KeypadAir", "NFCCodeTouchAir"],
    &["KeypadTree", "NFCCodeTouchTree"],
    &[
        "CeilingSpotRgbwTree",
        "DownlightSpotRgbwTree",
        "RdsSpotRgbwTree",
    ],
    &["CeilingSpotWwTree", "DownlightSpotWwTree", "RdsSpotWwTree"],
    &["TouchPureCo2Tree", "TouchPureTree"],
    &["SmokePresenceAir_EU", "PresenceSensorAir"],
    &["SmokePresenceTree_US", "PresenceSensorTree"],
];

/// Whether the app would offer a device of type `new` for one of type `old`:
/// the same type, another version of it (`_V2`), or another generation.
pub fn replaces(old: &str, new: &str) -> bool {
    fn plain(kind: &str) -> &str {
        let kind = kind.split('-').next().unwrap_or(kind);
        match kind.rsplit_once("_V") {
            Some((stem, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => stem,
            _ => kind,
        }
    }
    let (old, new) = (plain(old), plain(new));
    old == new
        || GENERATIONS
            .iter()
            .any(|g| g.contains(&old) && g.contains(&new))
}

/// Reasons to look twice before `found` goes in the place of `old`.
pub fn mismatches(old: &PairedDevice, found: &Found) -> Vec<String> {
    let mut out = Vec::new();
    if !replaces(&old.kind, &found.kind) {
        out.push(format!(
            "{} is a {}, but {} is a {}. The Loxone App does not offer this replacement.",
            old.name, old.kind, found.serial, found.kind
        ));
    }
    if let Some(ms) = &found.ms_serial
        && normalize_serial(ms) != normalize_serial(&old.ms_serial)
    {
        out.push(format!(
            "{} is paired on another Miniserver than the one that found {}.",
            old.name, found.serial
        ));
    }
    out
}

/// The question before the write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// Nobody has answered yet; ask again shortly
    Waiting,
}

/// What [`run`] needs from its front-end.
pub trait Front {
    /// A search on `base` starts.
    fn searching(&mut self, base: &Base);
    /// Go ahead with this device? Asked again until it is not
    /// [`Answer::Waiting`]; the search keeps running meanwhile.
    fn ask(&mut self, found: &Found, warnings: &[String]) -> Answer;
    /// The paired devices, read anew.
    fn paired(&mut self) -> Result<Vec<PairedDevice>>;
    /// What the user knows a setting as, such as `--place`.
    fn setting(&self, name: &str) -> String;
    /// Where the user finds the paired devices.
    fn device_list(&self) -> &'static str;
}

/// A device that was paired.
#[derive(Debug, Clone, Serialize)]
pub struct Done {
    /// As the device list has it afterwards
    pub device: PairedDevice,
    /// As the search found it
    pub found: Found,
    /// The device it took the place of
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced: Option<PairedDevice>,
    /// The command that was sent
    pub sent: String,
    /// The Miniserver's answer to it; `null` when none came
    pub answer: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// What to do before the next upload of a program
    pub next: &'static str,
}

/// The write and what came back.
struct Sent {
    found: Found,
    command: String,
    reply: Result<Reply>,
    warnings: Vec<String>,
}

/// The device to pair and what to do with it.
pub struct Plan<'a> {
    pub serial: &'a str,
    pub change: &'a Change,
    /// Where to search, one after the other
    pub bases: &'a [Base],
    /// How long to search each base
    pub duration: Duration,
    /// The Miniserver's firmware, if known
    pub firmware: Option<[u64; 4]>,
}

/// Search for the device, ask, pair it, end the search, and read the device
/// list until it shows the change.
pub fn run<H, C>(http: &mut H, clock: &mut C, plan: &Plan, front: &mut dyn Front) -> Result<Done>
where
    H: Http + ?Sized,
    C: Clock + ?Sized,
{
    let key = normalize_serial(plan.serial);
    let mut others: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for base in plan.bases {
        front.searching(base);
        let mut sent = None;
        let s = livelearn::search_until(http, clock, base, plan.duration, |http, clock, f| {
            if normalize_serial(&f.serial) != key {
                others.push(format!("{} ({})", f.serial, f.kind));
                return Ok(ControlFlow::Continue(()));
            }
            sent = Some(write(http, clock, plan, base, f, front)?);
            Ok(ControlFlow::Break(()))
        })?;
        warnings.extend(s.warnings);
        if let Some(sent) = sent {
            return finish(clock, plan, sent, warnings, front);
        }
        if s.cancelled {
            bail!("Aborted — nothing was changed");
        }
    }
    let on: Vec<String> = plan.bases.iter().map(Base::label).collect();
    let others = match others.as_slice() {
        [] => String::new(),
        list => format!(" The search found {}.", list.join(", ")),
    };
    bail!(
        "{} did not show up within {} s on {}. Put it into learn mode and try again.{others}",
        plan.serial,
        plan.duration.as_secs(),
        on.join(", ")
    )
}

/// Check, ask and send the one write. Everything before it is an error that
/// changed nothing; its own failure is part of the result.
fn write<H, C>(
    http: &mut H,
    clock: &mut C,
    plan: &Plan,
    base: &Base,
    found: &Found,
    front: &mut dyn Front,
) -> Result<Sent>
where
    H: Http + ?Sized,
    C: Clock + ?Sized,
{
    // what the Miniserver reports goes into the path as it is
    livelearn::check_serial(&found.serial)?;
    let (command, warnings) = match plan.change {
        Change::Create(settings) => {
            settings.check_against(found, plan.firmware, &*front)?;
            let mut warnings = Vec::new();
            if let Some(name) = &settings.switchboard {
                warnings.extend(new_switchboard(http, found, name.trim()));
            }
            (create_cmd(found, base, &settings.json(found)), warnings)
        }
        Change::Replace(old) => (
            replace_cmd(&found.serial, &old.uuid),
            mismatches(old, found),
        ),
    };
    let asked = clock.elapsed();
    let mut keepalive = asked + KEEPALIVE;
    loop {
        match front.ask(found, &warnings) {
            Answer::Yes => break,
            Answer::No => bail!("Aborted — nothing was changed"),
            Answer::Waiting if clock.elapsed() >= asked + ASK_FOR => bail!(
                "Aborted — nobody answered within {} s, nothing was changed",
                ASK_FOR.as_secs()
            ),
            Answer::Waiting => {}
        }
        if !clock.sleep(Duration::from_millis(200)) {
            bail!("Aborted — nothing was changed");
        }
        if clock.elapsed() >= keepalive {
            livelearn::call_ok(http, KEEPALIVE_CMD, "keeping the search alive")?;
            keepalive = clock.elapsed() + KEEPALIVE;
        }
    }
    // The answer can take longer than the app's keepalive interval, and
    // nothing else is sent until it is here.
    livelearn::call_ok(http, KEEPALIVE_CMD, "keeping the search alive")?;
    let reply = http.write(&command);
    Ok(Sent {
        found: found.clone(),
        command,
        reply,
        warnings,
    })
}

/// The names of the switchboards `found` can be put into.
pub fn switchboards<H: Http + ?Sized>(http: &mut H, found: &Found) -> Result<Vec<String>> {
    let kind = if found.kind.starts_with("Wallbox") {
        "wallboxswitchboard"
    } else if found.capabilities.unwrap_or(0) & capability::ROW == 0 {
        "heatswitchboard"
    } else {
        "switchboard"
    };
    Ok(options(http, kind)?.into_iter().map(|(_, n)| n).collect())
}

/// The app sends a switchboard by its name; one the Miniserver does not know
/// is a new one. A typo should not pass silently.
fn new_switchboard<H: Http + ?Sized>(http: &mut H, found: &Found, name: &str) -> Option<String> {
    match switchboards(http, found) {
        Ok(known) if known.iter().any(|n| n == name) => None,
        Ok(known) => Some(format!(
            "The Miniserver knows no switchboard \"{name}\" for this device, so this may create \
             one. It knows: {}.",
            match known.as_slice() {
                [] => "none".to_string(),
                list => list
                    .iter()
                    .map(|n| format!("\"{n}\""))
                    .collect::<Vec<_>>()
                    .join(", "),
            }
        )),
        Err(e) => Some(format!("Cannot check the switchboard \"{name}\": {e:#}")),
    }
}

/// `getoptions/<kind>`: UUID and name of what a device can be given.
pub fn options<H: Http + ?Sized>(http: &mut H, kind: &str) -> Result<Vec<(String, String)>> {
    let r = livelearn::call_ok(
        http,
        &format!("jdev/sps/livelearn/getoptions/{kind}"),
        "reading the options",
    )?;
    let list = loxone_client::system::parse_json(r.value.as_bytes())
        .with_context(|| format!("unexpected answer from the Miniserver: {}", r.value))?;
    let field = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| Some((field(v, "uuid").unwrap_or_default(), field(v, "name")?)))
        .collect())
}

/// Why the Miniserver refused, from the codes the app knows.
fn reason(found: &Found, r: &Reply) -> String {
    let is_air = normalize_serial(&found.serial).len() == 16;
    match r.code {
        401 | 403 => NEEDS_RIGHTS.to_string(),
        405 => "The serial is already in use.".into(),
        406 => "The base has no room for another device.".into(),
        500 if is_air => "The device did not answer. Move it closer to the Air base, put it into \
                          learn mode and try again."
            .into(),
        _ if r.value.trim().is_empty() => "It gave no reason.".into(),
        _ => format!("It answered: {}", r.value.trim()),
    }
}

/// The search has ended: read the answer and check it against the device list.
fn finish<C: Clock + ?Sized>(
    clock: &mut C,
    plan: &Plan,
    sent: Sent,
    mut warnings: Vec<String>,
    front: &mut dyn Front,
) -> Result<Done> {
    let Sent {
        found,
        command,
        reply,
        warnings: earlier,
    } = sent;
    warnings.splice(0..0, earlier);
    let answer = match &reply {
        Ok(r) if (200..400).contains(&r.code) => Some(r.value.clone()),
        Ok(r) => bail!(
            "The Miniserver refused to pair {} (code {}). {}",
            found.serial,
            r.code,
            reason(&found, r)
        ),
        Err(_) => None,
    };
    let old = match plan.change {
        Change::Create(_) => None,
        Change::Replace(old) => Some(old),
    };
    let key = normalize_serial(&found.serial);
    let start = clock.elapsed();
    let (device, list) = loop {
        let missing = match front.paired() {
            Ok(list) => match list.iter().find(|d| normalize_serial(&d.serial) == key) {
                Some(d) => break (d.clone(), list),
                None => format!("{} is not in the device list", found.serial),
            },
            Err(e) => format!("the device list cannot be read ({e:#})"),
        };
        if clock.elapsed() >= start + LIST_WITHIN || !clock.sleep(LIST_EVERY) {
            let happened = match (&reply, answer.as_deref().map(str::trim)) {
                (Err(e), _) => format!("No answer to the pairing command ({e:#})"),
                (_, None | Some("")) => "The Miniserver accepted the pairing".to_string(),
                (_, Some(a)) => format!("The Miniserver accepted the pairing and answered {a}"),
            };
            bail!(
                "{happened}, but {missing}. Look for {} in {} before you try again.",
                found.serial,
                front.device_list()
            );
        }
    };
    if let Err(e) = &reply {
        warnings.push(format!(
            "The answer to the pairing command got lost ({e:#}), but the device is paired."
        ));
    }
    if let Some(old) = old {
        if device.uuid != old.uuid {
            warnings.push(format!(
                "{} is paired under another UUID than {} was ({} instead of {}). Check what the \
                 old device was wired to.",
                device.serial, old.serial, device.uuid, old.uuid
            ));
        }
        let old_key = normalize_serial(&old.serial);
        if list.iter().any(|d| normalize_serial(&d.serial) == old_key) {
            warnings.push(format!("{} is still in the device list.", old.serial));
        }
    }
    Ok(Done {
        device,
        found,
        replaced: old.cloned(),
        sent: command,
        answer,
        warnings,
        next: BEFORE_NEXT_PUSH,
    })
}

/// The firmware `16.2.11.8`.
pub fn parse_firmware(version: &str) -> Option<[u64; 4]> {
    let parts: Option<Vec<u64>> = version.trim().split('.').map(|n| n.parse().ok()).collect();
    parts?.try_into().ok()
}

/// The firmware of the structure file's `softwareVersion`.
pub fn firmware(structure: &Value) -> Option<[u64; 4]> {
    let parts: Vec<u64> = structure
        .get("softwareVersion")?
        .as_array()?
        .iter()
        .map_while(Value::as_u64)
        .collect();
    parts.try_into().ok()
}

/// A room or light group by UUID or by its whole name, whatever its case.
pub fn pick(what: &str, given: &str, known: &[(String, String)]) -> Result<(String, String)> {
    let same = |a: &str| a.to_lowercase() == given.trim().to_lowercase();
    if let Some(hit) = known.iter().find(|(uuid, _)| same(uuid)) {
        return Ok(hit.clone());
    }
    let hits: Vec<_> = known.iter().filter(|(_, name)| same(name)).collect();
    let list = |of: &mut dyn Iterator<Item = String>| of.collect::<Vec<_>>().join(", ");
    match hits.as_slice() {
        [one] => Ok((*one).clone()),
        [] => bail!(
            "No {what} is called '{given}'. The Miniserver has: {}.",
            match known {
                [] => "none".to_string(),
                _ => list(&mut known.iter().map(|(_, n)| n.clone())),
            }
        ),
        many => bail!(
            "Several {what}s are called '{given}'. Give the UUID: {}.",
            list(&mut many.iter().map(|(uuid, _)| uuid.clone()))
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::livelearn::tests::{FakeClock, FakeHttp, TREE_DEVS, base};
    use crate::livelearn::{STOP, parse_devices};

    const TOUCH: &str = r#"[{"serialNr":"B0000008","type":"RelayTree","extension":"13000001","msSerial":"504F94000001","capabilities":2},{"serialNr":"B0000009","name":"Touch","type":"TouchTree","extension":"13000001","msSerial":"504F94000001","capabilities":81}]"#;
    const OLD_UUID: &str = "10000000-0000-0011-ffff000000000001";

    /// Answers `ask` with its script, then Yes, and the device list with its
    /// own.
    #[derive(Default)]
    struct FakeFront {
        answers: Vec<Answer>,
        asked: Vec<Vec<String>>,
        searched: Vec<String>,
        lists: Vec<Result<Vec<PairedDevice>, String>>,
    }

    impl Front for FakeFront {
        fn searching(&mut self, base: &Base) {
            self.searched.push(base.serial.clone());
        }
        fn ask(&mut self, _: &Found, warnings: &[String]) -> Answer {
            self.asked.push(warnings.to_vec());
            match self.answers.len() {
                0 => Answer::Yes,
                1 => self.answers[0],
                _ => self.answers.remove(0),
            }
        }
        fn paired(&mut self) -> Result<Vec<PairedDevice>> {
            let next = match self.lists.len() {
                0 => Ok(Vec::new()),
                1 => self.lists[0].clone(),
                _ => self.lists.remove(0),
            };
            next.map_err(|e| anyhow::anyhow!(e))
        }
        fn setting(&self, name: &str) -> String {
            format!("--{name}")
        }
        fn device_list(&self) -> &'static str {
            "the list"
        }
    }

    fn before() -> Vec<PairedDevice> {
        parse_devices(&serde_json::from_str(TREE_DEVS).unwrap(), "tree")
    }

    fn old() -> PairedDevice {
        before().into_iter().find(|d| d.uuid == OLD_UUID).unwrap()
    }

    /// The list with B0000009 in it, under `uuid`.
    fn after(uuid: &str) -> Vec<PairedDevice> {
        let mut list = before();
        list.retain(|d| d.uuid != uuid);
        list.push(PairedDevice {
            serial: "B0000009".into(),
            uuid: uuid.into(),
            ..old()
        });
        list
    }

    fn finds(results: &str) -> FakeHttp {
        FakeHttp {
            results: ["[]", results].map(String::from).into(),
            ..Default::default()
        }
    }

    fn listed(uuid: &str) -> FakeFront {
        FakeFront {
            lists: vec![Ok(after(uuid))],
            ..Default::default()
        }
    }

    fn go(http: &mut FakeHttp, front: &mut FakeFront, change: &Change) -> Result<Done> {
        go_with(http, front, change, &mut FakeClock::new(None))
    }

    fn go_with(
        http: &mut FakeHttp,
        front: &mut FakeFront,
        change: &Change,
        clock: &mut FakeClock,
    ) -> Result<Done> {
        let plan = Plan {
            serial: "b0000009",
            change,
            bases: &[base("tree", "13000001")],
            duration: Duration::from_secs(30),
            firmware: Some([17, 3, 12, 11]),
        };
        run(http, clock, &plan, front)
    }

    fn writes(http: &FakeHttp) -> Vec<&String> {
        http.sent
            .iter()
            .filter(|c| c.contains("/create/") || c.contains("/replace/"))
            .collect()
    }

    /// Whatever happened: at most one write, and the search was ended after it.
    fn assert_ended(http: &FakeHttp) {
        assert!(writes(http).len() <= 1, "{:?}", http.sent);
        assert_eq!(http.sent.last().unwrap(), STOP, "{:?}", http.sent);
    }

    fn hall() -> Change {
        Change::Create(Settings {
            name: Some("Hall & Stairs".into()),
            room: Some(("20000000-0000-0001-ffff000000000001".into(), "Hall".into())),
            place: Some("Door".into()),
            ..Default::default()
        })
    }

    #[test]
    fn a_found_device_is_paired_once_while_the_search_runs() {
        let mut http = finds(TOUCH);
        let mut front = listed("10000000-0000-0099-ffff000000000001");
        let done = go(&mut http, &mut front, &hall()).unwrap();

        assert_ended(&http);
        let n = http.sent.len();
        assert_eq!(
            http.sent[n - 3..],
            [
                KEEPALIVE_CMD.to_string(),
                "jdev/sps/livelearn/create/50:4F:94:00:00:01%7C13000001/B0000009/\
                 %7B%22name%22%3A%22Hall%20%26%20Stairs%22%2C%22place%22%3A%22Door%22%2C\
                 %22roomUuid%22%3A%2220000000-0000-0001-ffff000000000001%22%7D"
                    .to_string(),
                STOP.to_string(),
            ]
        );
        assert_eq!(done.device.serial, "B0000009");
        assert_eq!(done.answer.as_deref(), Some(""));
        assert!(done.replaced.is_none() && done.warnings.is_empty());
        assert_eq!(front.asked, [Vec::<String>::new()]);
    }

    #[test]
    fn without_a_name_the_device_keeps_the_one_it_reports() {
        let mut http = finds(TOUCH);
        go(
            &mut http,
            &mut listed("u"),
            &Change::Create(Settings::default()),
        )
        .unwrap();
        assert!(writes(&http)[0].ends_with("/B0000009/%7B%22name%22%3A%22Touch%22%7D"));
    }

    #[test]
    fn options_the_device_does_not_offer_are_refused_before_the_write() {
        let mut http = finds(TOUCH);
        let change = Change::Create(Settings {
            switchboard: Some("R01".into()),
            row: Some(2),
            light_group: Some(("u".into(), "Spots".into())),
            ..Default::default()
        });
        let e = go(&mut http, &mut FakeFront::default(), &change).unwrap_err();
        assert_eq!(
            e.to_string(),
            "B0000009 (TouchTree) does not take --switchboard, --row, --light-group. \
             It takes: --place, --autoconfig, --room."
        );
        assert!(writes(&http).is_empty());
        assert_ended(&http);
    }

    #[test]
    fn older_firmware_has_no_say_about_rooms() {
        let found = &livelearn::parse_results(r#"[{"serialNr":"B0000009","type":"TouchTree"}]"#)
            .unwrap()[0];
        let s = Settings {
            room: Some(("u".into(), "Hall".into())),
            ..Default::default()
        };
        assert!(
            s.check_against(found, Some([16, 2, 11, 7]), &FakeFront::default())
                .is_ok()
        );
        assert!(s.check_against(found, None, &FakeFront::default()).is_err());
        let e = s
            .check_against(found, Some([16, 2, 11, 8]), &FakeFront::default())
            .unwrap_err();
        assert!(
            e.to_string()
                .ends_with("does not take --room. It takes: only --name and --description."),
            "{e}"
        );
        assert_eq!(
            firmware(&json!({"softwareVersion": [17, 3, 12, 11]})),
            Some([17, 3, 12, 11])
        );
        assert_eq!(firmware(&json!({})), None);
    }

    #[test]
    fn a_device_that_does_not_show_up_is_not_paired() {
        let other = r#"[{"serialNr":"B0000008","type":"RelayTree"}]"#;
        let mut http = finds(other);
        let e = go(&mut http, &mut FakeFront::default(), &hall()).unwrap_err();
        let e = e.to_string();
        assert!(e.starts_with("b0000009 did not show up within 30 s"), "{e}");
        assert!(e.contains("B0000008 (RelayTree)"), "{e}");
        assert!(writes(&http).is_empty());
        assert_ended(&http);
    }

    #[test]
    fn the_bases_are_searched_one_after_the_other() {
        let mut http = finds("[]");
        let change = hall();
        let plan = Plan {
            serial: "B0000009",
            change: &change,
            bases: &[base("tree", "13000001"), base("tree", "13000003")],
            duration: Duration::from_secs(4),
            firmware: None,
        };
        let mut front = FakeFront::default();
        run(&mut http, &mut FakeClock::new(None), &plan, &mut front).unwrap_err();
        assert_eq!(front.searched, ["13000001", "13000003"]);
        assert_eq!(http.sent.iter().filter(|c| *c == STOP).count(), 2);
    }

    #[test]
    fn a_refusal_says_why_and_is_not_tried_again() {
        for (code, says) in [
            (403, "Expert mode"),
            (405, "already in use"),
            (406, "no room for another device"),
            (500, "It gave no reason."),
        ] {
            let mut http = finds(TOUCH);
            http.codes = vec![("jdev/sps/livelearn/create/".into(), code)];
            let e = go(&mut http, &mut FakeFront::default(), &hall()).unwrap_err();
            let e = e.to_string();
            assert!(e.contains(says) && e.contains(&code.to_string()), "{e}");
            assert_eq!(writes(&http).len(), 1);
            assert_ended(&http);
        }
        let air =
            &livelearn::parse_results(r#"[{"serialNr":"50:4F:94:FF:FE:00:00:09","type":"x"}]"#)
                .unwrap()[0];
        let silent = Reply {
            code: 500,
            value: "x".into(),
        };
        assert!(reason(air, &silent).contains("did not answer"));
    }

    #[test]
    fn a_lost_answer_is_settled_by_the_device_list() {
        let lost = || FakeHttp {
            fail: vec!["jdev/sps/livelearn/create/".into()],
            ..finds(TOUCH)
        };
        let mut http = lost();
        let done = go(&mut http, &mut listed("u"), &hall()).unwrap();
        assert_eq!(done.answer, None);
        assert!(done.warnings[0].contains("got lost"), "{done:?}");
        assert_ended(&http);

        let mut http = lost();
        let e = go(&mut http, &mut FakeFront::default(), &hall()).unwrap_err();
        let e = e.to_string();
        assert!(e.contains("No answer to the pairing command"), "{e}");
        assert!(e.contains("the list before you try again"), "{e}");
        assert_eq!(writes(&http).len(), 1);
        assert_ended(&http);
    }

    #[test]
    fn the_device_list_may_take_a_moment() {
        let mut http = finds(TOUCH);
        let mut front = FakeFront {
            lists: vec![
                Err("connection refused".into()),
                Ok(before()),
                Ok(after("u")),
            ],
            ..Default::default()
        };
        go(&mut http, &mut front, &hall()).unwrap();

        // accepted, but it never shows up
        let mut front = FakeFront {
            lists: vec![Ok(before())],
            ..Default::default()
        };
        let e = go(&mut finds(TOUCH), &mut front, &hall()).unwrap_err();
        assert!(e.to_string().contains("accepted the pairing"), "{e}");
        assert!(e.to_string().contains("not in the device list"), "{e}");
    }

    #[test]
    fn no_and_silence_and_ctrl_c_change_nothing() {
        for (answers, cancel_at) in [
            (vec![Answer::Waiting, Answer::No], None),
            (vec![Answer::Waiting], None),
            (vec![Answer::Waiting], Some(Duration::from_secs(8))),
        ] {
            let mut http = finds(TOUCH);
            let mut front = FakeFront {
                answers,
                ..Default::default()
            };
            let mut clock = FakeClock::new(cancel_at);
            let e = go_with(&mut http, &mut front, &hall(), &mut clock).unwrap_err();
            assert!(e.to_string().starts_with("Aborted"), "{e}");
            assert!(e.to_string().contains("nothing was changed"), "{e}");
            assert!(writes(&http).is_empty());
            assert_ended(&http);
        }
        // Ctrl-C before the device shows up
        let mut http = finds("[]");
        let mut clock = FakeClock::new(Some(Duration::from_secs(5)));
        let e = go_with(&mut http, &mut FakeFront::default(), &hall(), &mut clock).unwrap_err();
        assert!(e.to_string().contains("nothing was changed"), "{e}");
        assert_ended(&http);
    }

    #[test]
    fn the_search_stays_alive_while_the_question_is_open() {
        let mut http = finds(TOUCH);
        let mut answers = vec![Answer::Waiting; 26 * 5];
        answers.push(Answer::Yes);
        let mut front = FakeFront {
            answers,
            ..listed("u")
        };
        go(&mut http, &mut front, &hall()).unwrap();
        let keepalives = http.sent.iter().filter(|c| *c == KEEPALIVE_CMD).count();
        assert_eq!(keepalives, 3, "after 10 s, 20 s and before the write");
    }

    #[test]
    fn replace_names_the_old_device_by_its_uuid() {
        let mut http = finds(&TOUCH.replace("TouchTree", "TouchFlexTree-1"));
        let mut front = listed(OLD_UUID);
        let done = go(&mut http, &mut front, &Change::Replace(old())).unwrap();
        assert_eq!(
            writes(&http),
            [&format!("jdev/sps/livelearn/replace/B0000009/{OLD_UUID}")]
        );
        assert_ended(&http);
        assert_eq!(done.replaced.unwrap().serial, "B0000002");
        assert_eq!(front.asked, [Vec::<String>::new()], "TouchFlexTree_V2 fits");
        assert!(done.warnings.is_empty(), "{:?}", done.warnings);
    }

    #[test]
    fn a_replacement_that_does_not_fit_is_named_before_and_after() {
        let results = TOUCH.replace("504F94000001", "504F94000002");
        let mut front = listed("10000000-0000-0099-ffff000000000001");
        let done = go(&mut finds(&results), &mut front, &Change::Replace(old())).unwrap();
        let asked = front.asked[0].join("\n");
        assert!(asked.contains("Touch is a TouchFlexTree_V2, but B0000009 is a TouchTree"));
        assert!(asked.contains("another Miniserver"), "{asked}");
        let all = done.warnings.join("\n");
        assert!(all.starts_with(&asked), "{all}");
        assert!(all.contains("under another UUID"), "{all}");
        assert!(
            all.contains("B0000002 is still in the device list"),
            "{all}"
        );
    }

    #[test]
    fn types_replace_their_versions_and_generations() {
        assert!(replaces("TouchTree", "TouchTree"));
        assert!(replaces("NanoIO", "NanoIO_V2"));
        assert!(replaces("NanoIO_V2", "NanoIO-7"));
        assert!(replaces("KeypadAir", "NFCCodeTouchAir"));
        assert!(!replaces("KeypadAir", "NFCCodeTouchTree"));
        assert!(!replaces("TouchTree", "TouchAir"));
        assert!(!replaces("PresenceSensorAir", "PresenceSensorTree"));
    }

    #[test]
    fn an_unknown_switchboard_is_pointed_out() {
        let results = TOUCH.replace("\"capabilities\":81", "\"capabilities\":14");
        let change = Change::Create(Settings {
            switchboard: Some("R1".into()),
            row: Some(2),
            column: Some(3),
            ..Default::default()
        });
        let mut http = finds(&results);
        http.options = r#"[{"name":"R01"},{"name":"R02"}]"#.into();
        let mut front = listed("u");
        go(&mut http, &mut front, &change).unwrap();
        assert!(front.asked[0][0].contains("no switchboard \"R1\""));
        assert!(front.asked[0][0].contains("\"R01\", \"R02\""));
        assert!(
            http.sent
                .contains(&"jdev/sps/livelearn/getoptions/switchboard".to_string())
        );
        assert!(writes(&http)[0].contains("%22row%22%3A2"));

        http = finds(&results);
        http.options = r#"[{"name":"R1"}]"#.into();
        let mut front = listed("u");
        go(&mut http, &mut front, &change).unwrap();
        assert!(front.asked[0].is_empty());
    }

    #[test]
    fn texts_are_limited_to_what_the_app_lets_in() {
        let named = |n: &str| Settings {
            name: Some(n.into()),
            ..Default::default()
        };
        assert!(
            named("Fenster Küche (links) + Tür 2")
                .check_texts(|s| format!("--{s}"))
                .is_ok()
        );
        for bad in ["a/b", "say \"hi\"", "a\nb", "a?b", " ", "50%"] {
            assert!(
                named(bad).check_texts(|s| format!("--{s}")).is_err(),
                "{bad}"
            );
        }
        let e = named("a/b").check_texts(|s| format!("--{s}")).unwrap_err();
        assert!(e.to_string().starts_with("--name cannot contain '/'."));
    }

    #[test]
    fn rooms_are_picked_by_name_or_uuid() {
        let rooms = [("u1", "Kitchen"), ("u2", "Bath"), ("u3", "Bath")]
            .map(|(u, n)| (u.to_string(), n.to_string()));
        assert_eq!(pick("room", "kitchen", &rooms).unwrap().0, "u1");
        assert_eq!(pick("room", "u3", &rooms).unwrap().1, "Bath");
        let e = pick("room", "Bath", &rooms).unwrap_err().to_string();
        assert!(e.contains("Give the UUID: u2, u3"), "{e}");
        let e = pick("room", "Attic", &rooms).unwrap_err().to_string();
        assert!(e.contains("Kitchen, Bath"), "{e}");
    }
}
