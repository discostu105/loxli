//! The message center: the system messages the Loxone app shows (a device is
//! offline, a serial number differs, an update is ready).
//!
//! The structure file names it under `messageCenter` (firmware 10.0 and
//! newer). The Structure File document describes only that entry. The commands
//! and the form of the entries are what the Loxone app uses:
//!
//! - `jdev/sps/io/{message center}/getEntries/2` lists the messages.
//! - `jdev/sps/io/{message center}/action/{entry}/{action id}` runs one of
//!   the actions a message offers, such as "Confirm". Nobody has sent this one
//!   to a Miniserver from here yet.
//!
//! Listing changes nothing. The app also marks a message as read when it
//! opens it (`readEntry`) and can delete one (`deleteEntry`); this module does
//! neither.

use serde_json::Value;

use crate::client::{LoxClient, Retry, is_uuid, validate_uuid};
use crate::error::{Result, bail, err};
use crate::system::{check_ll, parse_json};

/// The action "Confirm".
pub const ACTION_CONFIRM: i64 = 1005;
/// The action "OK", which messages without a "Confirm" offer.
pub const ACTION_OK: i64 = 1003;
/// The action "go to the control": the app opens a page for it.
const ACTION_JUMP_TO_CONTROL: i64 = 1007;

/// The message center of the structure file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageCenter {
    /// Takes the commands (`uuidAction`).
    pub uuid: String,
    pub name: String,
    /// The state with the time of the last change to the messages. Empty when
    /// the structure file names none.
    pub state_changed: String,
}

/// How bad a message is. Ordered, the worst last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// A number this version does not know.
    Unknown,
    /// `1`
    Info,
    /// `2`
    Warning,
    /// `3`
    Important,
    /// `4`
    Critical,
}

impl Severity {
    /// Every severity, the mildest first.
    pub const ALL: [Severity; 5] = [
        Severity::Unknown,
        Severity::Info,
        Severity::Warning,
        Severity::Important,
        Severity::Critical,
    ];

    pub fn from_code(code: i64) -> Severity {
        match code {
            1 => Severity::Info,
            2 => Severity::Warning,
            3 => Severity::Important,
            4 => Severity::Critical,
            _ => Severity::Unknown,
        }
    }

    /// The Miniserver's number for it; 0 for an unknown one.
    pub fn code(self) -> i64 {
        match self {
            Severity::Unknown => 0,
            Severity::Info => 1,
            Severity::Warning => 2,
            Severity::Important => 3,
            Severity::Critical => 4,
        }
    }

    /// A lowercase name: `info`, `warning`, `important`, `critical`, `unknown`.
    pub fn name(self) -> &'static str {
        match self {
            Severity::Unknown => "unknown",
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Important => "important",
            Severity::Critical => "critical",
        }
    }
}

/// Where a message stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageState {
    /// The cause is there and nobody confirmed it.
    Open,
    /// Confirmed, and the cause is still there.
    Confirmed,
    /// The cause is gone.
    Past,
}

impl MessageState {
    /// A lowercase name: `open`, `confirmed`, `past`.
    pub fn name(self) -> &'static str {
        match self {
            MessageState::Open => "open",
            MessageState::Confirmed => "confirmed",
            MessageState::Past => "past",
        }
    }
}

/// Something a message offers to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageAction {
    pub id: i64,
    /// In the language of the Miniserver, or of the app that asked first.
    pub title: String,
    /// A place in the app, which the app opens itself.
    pub location: Option<String>,
    /// A web page, which the app opens itself.
    pub link: Option<String>,
    /// Needs the visualization password.
    pub secured: bool,
    /// The permission bits the user needs; 0 for none.
    pub required_permissions: i64,
}

impl MessageAction {
    /// Whether the app opens a page for this action. Such an action is not
    /// sent to the Miniserver.
    pub fn opens_page(&self) -> bool {
        self.id == ACTION_JUMP_TO_CONTROL || self.location.is_some() || self.link.is_some()
    }
}

/// One system message. Times are Unix seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub uuid: String,
    /// The kind of message, e.g. 519 for a device update.
    pub event_id: Option<i64>,
    /// As sent; [`Self::severity`] is the typed one.
    pub severity_code: i64,
    pub title: String,
    pub description: String,
    /// The name of the device or control it is about.
    pub affected_name: String,
    pub source_uuid: Option<String>,
    pub affected_uuids: Vec<String>,
    /// A room of the structure file.
    pub room_uuid: Option<String>,
    /// The place of installation, as free text.
    pub installation_place: Option<String>,
    /// When it happened, once per time.
    pub timestamps: Vec<i64>,
    /// `isHistoric` as sent.
    pub is_historic: bool,
    /// Since when the cause is gone.
    pub historic_at: Option<i64>,
    pub confirmed_at: Option<i64>,
    /// When somebody opened it in the app.
    pub read_at: Option<i64>,
    /// `isVisuLocked` as sent: the app locks the control the message is about.
    pub locks_control: bool,
    pub actions: Vec<MessageAction>,
    pub help_link: Option<String>,
}

impl Message {
    pub fn severity(&self) -> Severity {
        Severity::from_code(self.severity_code)
    }

    pub fn state(&self) -> MessageState {
        if self.is_historic || self.historic_at.is_some() {
            MessageState::Past
        } else if self.confirmed_at.is_some() {
            MessageState::Confirmed
        } else {
            MessageState::Open
        }
    }

    pub fn is_open(&self) -> bool {
        self.state() == MessageState::Open
    }

    /// When it last happened.
    pub fn last_time(&self) -> Option<i64> {
        self.timestamps.iter().copied().max()
    }

    /// The offered action with this id.
    pub fn action(&self, id: i64) -> Option<&MessageAction> {
        self.actions.iter().find(|a| a.id == id)
    }

    /// The action that confirms the message: its "Confirm", else its "OK".
    /// Never another one. The order of the actions says nothing: "stop
    /// monitoring this device" can come first.
    pub fn confirm_action(&self) -> Option<&MessageAction> {
        [ACTION_CONFIRM, ACTION_OK]
            .into_iter()
            .filter_map(|id| self.action(id))
            .find(|a| !a.opens_page())
    }
}

/// The answer to `getEntries/2`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Messages {
    /// `isLimitedUser` as sent: the app offers such a user fewer settings.
    pub limited_user: bool,
    pub entries: Vec<Message>,
}

impl Messages {
    /// Parse the `value` of the answer: an object, or the same as JSON text.
    /// Unknown fields are ignored, missing and null ones are left empty.
    pub fn parse(value: &Value) -> Result<Messages> {
        let parsed;
        let v = match value.as_str() {
            Some(text) => {
                parsed = parse_json(text.as_bytes())
                    .map_err(|e| err!("The message center sent no valid JSON: {e}"))?;
                &parsed
            }
            None => value,
        };
        let Some(entries) = v.get("entries").and_then(Value::as_array) else {
            bail!("The message center's answer has no list of messages");
        };
        Ok(Messages {
            limited_user: flag(v, "isLimitedUser"),
            entries: entries.iter().map(message).collect(),
        })
    }
}

fn message(e: &Value) -> Message {
    Message {
        uuid: text(e, "entryUuid"),
        event_id: int(e, "eventId"),
        severity_code: int(e, "severity").unwrap_or(0),
        title: text(e, "title"),
        description: text(e, "desc"),
        affected_name: text(e, "affectedName"),
        source_uuid: opt_text(e, "sourceUuid"),
        affected_uuids: list(e, "affectedUuids")
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        room_uuid: opt_text(e, "roomUuid"),
        installation_place: opt_text(e, "installationPlace"),
        timestamps: list(e, "timestamps").filter_map(Value::as_i64).collect(),
        is_historic: flag(e, "isHistoric"),
        historic_at: int(e, "setHistoricAt"),
        confirmed_at: int(e, "confirmedAt"),
        read_at: int(e, "readAt"),
        locks_control: flag(e, "isVisuLocked"),
        actions: list(e, "actions").filter_map(action).collect(),
        help_link: opt_text(e, "helpLink"),
    }
}

/// `None` without an id: nothing could run it.
fn action(a: &Value) -> Option<MessageAction> {
    Some(MessageAction {
        id: int(a, "actionId")?,
        title: text(a, "title"),
        location: opt_text(a, "location"),
        link: opt_text(a, "link"),
        secured: flag(a, "isSecured"),
        required_permissions: int(a, "requiredPermissions").unwrap_or(0),
    })
}

fn opt_text(v: &Value, key: &str) -> Option<String> {
    let s = v.get(key)?.as_str()?.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn text(v: &Value, key: &str) -> String {
    opt_text(v, key).unwrap_or_default()
}

fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key)?.as_i64()
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// The command that runs the action `id` of the message `entry`.
pub fn action_cmd(entry: &str, id: i64) -> String {
    format!("action/{entry}/{id}")
}

impl LoxClient {
    /// The message center of the structure file; `None` when it has none
    /// (firmware older than 10.0).
    pub fn message_center(&mut self) -> Result<Option<MessageCenter>> {
        let structure = self.get_structure()?;
        let Some((key, entry)) = structure
            .get("messageCenter")
            .and_then(Value::as_object)
            .and_then(|m| m.iter().next())
        else {
            return Ok(None);
        };
        Ok(Some(MessageCenter {
            uuid: opt_text(entry, "uuidAction").unwrap_or_else(|| key.clone()),
            name: text(entry, "name"),
            state_changed: entry
                .get("states")
                .map(|s| text(s, "changed"))
                .unwrap_or_default(),
        }))
    }

    /// The messages of the message center `center`, in the Miniserver's
    /// order: open, confirmed and past ones. Marks nothing as read.
    pub fn messages(&self, center: &str) -> Result<Messages> {
        self.messages_with(Retry::Read, center)
    }

    /// Like [`messages`](Self::messages), but asks only once after a timeout
    /// or a server error: for a caller that can do without the answer.
    pub fn messages_once(&self, center: &str) -> Result<Messages> {
        self.messages_with(Retry::Command, center)
    }

    fn messages_with(&self, policy: Retry, center: &str) -> Result<Messages> {
        validate_uuid(center)?;
        let v = self.get_json_with(policy, &format!("/jdev/sps/io/{center}/getEntries/2"))?;
        check_ll("Reading the system messages", &v)?;
        let Some(value) = v.pointer("/LL/value") else {
            bail!("The message center's answer has no value");
        };
        Messages::parse(value)
    }

    /// Run the action `id` of the message `entry`. Sent once. The caller
    /// checks that the message offers the action. Not tested on a Miniserver
    /// yet: read the messages again to see what it did.
    pub fn run_message_action(&self, center: &str, entry: &str, id: i64) -> Result<()> {
        validate_uuid(center)?;
        // without a sub-control: `<uuid>/x` would reach another command
        if !is_uuid(entry) || entry.contains('/') {
            bail!("Invalid message UUID: '{entry}'");
        }
        let v = self.send_cmd(center, &action_cmd(entry, id))?;
        check_ll("Running the message's action", &v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Connection;
    use httpmock::prelude::*;
    use serde_json::json;

    const CENTER: &str = "1f000000-001a-0000-ffff000000000000";
    const ENTRY: &str = "1f000000-0000-0000-ffff000000000000";

    /// Synthetic, in the form a Miniserver on 17.3.12.11 answered.
    fn sample() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/message_center.json")).unwrap()
    }

    fn client(server: &MockServer) -> LoxClient {
        LoxClient::new(Connection::new(server.base_url(), "test", "test")).unwrap()
    }

    fn answer(server: &MockServer, body: Value) -> httpmock::Mock<'_> {
        server.mock(|when, then| {
            when.method(GET)
                .path(format!("/jdev/sps/io/{CENTER}/getEntries/2"));
            then.status(200).json_body(body);
        })
    }

    #[test]
    fn the_sample_parses_as_text_and_as_an_object() {
        let m = Messages::parse(&sample()).unwrap();
        assert_eq!(
            m,
            Messages::parse(&Value::String(sample().to_string())).unwrap()
        );
        assert!(!m.limited_user);
        let states: Vec<_> = m.entries.iter().map(|e| e.state().name()).collect();
        assert_eq!(states.iter().filter(|s| **s == "open").count(), 5);
        assert_eq!(states.iter().filter(|s| **s == "confirmed").count(), 1);
        assert_eq!(states.iter().filter(|s| **s == "past").count(), 3);
        let first = &m.entries[0];
        assert_eq!(first.uuid, ENTRY);
        assert_eq!(first.event_id, Some(1016));
        assert_eq!(first.severity(), Severity::Important);
        assert_eq!(first.affected_name, "Device 1");
        assert_eq!(first.installation_place.as_deref(), Some("Hall"));
        assert_eq!(first.last_time(), Some(1_767_229_200));
        assert_eq!(first.historic_at, None);
    }

    /// The first message lists "stop monitoring" before "confirm".
    #[test]
    fn confirming_never_picks_another_action() {
        let m = Messages::parse(&sample()).unwrap();
        assert_eq!(m.entries[0].actions[0].id, 2009);
        assert_eq!(m.entries[0].confirm_action().unwrap().id, ACTION_CONFIRM);
        assert_eq!(m.entries[1].confirm_action().unwrap().id, ACTION_OK);
        // the confirmed one offers only "stop monitoring"
        let device6 = &m.entries[5];
        assert_eq!(device6.state(), MessageState::Confirmed);
        assert!(device6.action(2009).is_some());
        assert_eq!(device6.confirm_action(), None);
    }

    #[test]
    fn an_action_that_opens_a_page_does_not_confirm() {
        let m = Messages::parse(&json!({ "entries": [{
            "entryUuid": ENTRY,
            "actions": [
                { "actionId": 1005, "title": "Confirm", "link": "https://example.com" },
                { "actionId": 1003, "title": "OK" },
                { "actionId": 1007, "title": "Go to the control" },
                { "title": "no id" },
            ],
        }] }))
        .unwrap();
        let e = &m.entries[0];
        assert_eq!(e.actions.len(), 3);
        assert_eq!(e.confirm_action().unwrap().id, ACTION_OK);
        assert!(e.action(1007).unwrap().opens_page());
    }

    #[test]
    fn missing_and_null_fields_leave_a_message_readable() {
        let m = Messages::parse(&json!({ "entries": [
            { "entryUuid": ENTRY, "title": "T", "severity": 9, "roomUuid": null,
              "timestamps": null, "actions": null, "confirmedAt": null },
            { "isHistoric": true },
        ] }))
        .unwrap();
        let e = &m.entries[0];
        assert!(e.is_open());
        assert_eq!(e.severity(), Severity::Unknown);
        assert_eq!((e.last_time(), e.confirm_action()), (None, None));
        assert_eq!(m.entries[1].state(), MessageState::Past);
        assert!(Severity::Unknown < Severity::Info && Severity::Important < Severity::Critical);
        for s in Severity::ALL {
            assert_eq!(Severity::from_code(s.code()), s);
        }
    }

    #[test]
    fn the_center_comes_from_the_structure_file() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/data/LoxApp3.json");
            then.status(200)
                .json_body(json!({ "messageCenter": { CENTER: {
                "name": "Systemstatus", "uuidAction": CENTER,
                "states": { "changed": "1f000000-001b-0000-ffff000000000000" },
            } } }));
        });
        let center = client(&server).message_center().unwrap().unwrap();
        assert_eq!(center.uuid, CENTER);
        assert_eq!(center.name, "Systemstatus");
        assert_eq!(center.state_changed, "1f000000-001b-0000-ffff000000000000");
    }

    #[test]
    fn older_firmware_has_no_center() {
        let server = MockServer::start();
        let m = server.mock(|when, then| {
            when.method(GET).path("/data/LoxApp3.json");
            then.status(200).json_body(json!({ "controls": {} }));
        });
        assert_eq!(client(&server).message_center().unwrap(), None);
        m.assert_calls(1);
    }

    #[test]
    fn the_list_is_read_from_the_envelope() {
        let server = MockServer::start();
        let m = answer(
            &server,
            json!({ "LL": { "control": "x", "value": sample().to_string(), "Code": "200" } }),
        );
        assert_eq!(client(&server).messages(CENTER).unwrap().entries.len(), 9);
        m.assert_calls(1);
    }

    #[test]
    fn a_refusal_and_a_strange_answer_are_errors() {
        for (body, expected) in [
            (
                json!({ "LL": { "value": "", "Code": "403" } }),
                "Code 403 (forbidden",
            ),
            (json!({ "LL": { "value": "", "Code": 404 } }), "Code 404"),
            (
                json!({ "LL": { "value": "", "Code": "200" } }),
                "no valid JSON",
            ),
            (
                json!({ "LL": { "value": {}, "Code": "200" } }),
                "no list of messages",
            ),
            (json!({ "LL": { "Code": "200" } }), "no value"),
        ] {
            let server = MockServer::start();
            answer(&server, body);
            let e = client(&server).messages(CENTER).unwrap_err().to_string();
            assert!(e.contains(expected), "{e}");
        }
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET);
            then.status(403);
        });
        let e = client(&server).messages(CENTER).unwrap_err();
        assert_eq!(e.http_status().map(|s| s.status), Some(403));
    }

    #[test]
    fn messages_once_does_not_repeat_a_failed_read() {
        let server = MockServer::start();
        let m = server.mock(|when, then| {
            when.method(GET);
            then.status(503);
        });
        assert!(client(&server).messages_once(CENTER).is_err());
        m.assert_calls(1);
    }

    #[test]
    fn an_action_is_sent_once() {
        let server = MockServer::start();
        let m = server.mock(|when, then| {
            when.method(GET)
                .path(format!("/jdev/sps/io/{CENTER}/action/{ENTRY}/1005"));
            then.status(500);
        });
        let lox = client(&server);
        assert!(lox.run_message_action(CENTER, ENTRY, 1005).is_err());
        m.assert_calls(1);
        // nothing leaves the message center's path
        for entry in ["", "../x", "all", "1f000000-0000-0000-ffff000000000000/x"] {
            assert!(
                lox.run_message_action(CENTER, entry, 1005).is_err(),
                "{entry}"
            );
        }
        m.assert_calls(1);
    }

    #[test]
    fn a_refused_action_is_an_error() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET)
                .path(format!("/jdev/sps/io/{CENTER}/action/{ENTRY}/2009"));
            then.status(200)
                .json_body(json!({ "LL": { "value": "", "Code": "403" } }));
        });
        let e = client(&server)
            .run_message_action(CENTER, ENTRY, 2009)
            .unwrap_err();
        assert!(e.to_string().contains("forbidden"), "{e}");
    }
}
