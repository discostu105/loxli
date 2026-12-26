//! System messages (`loxli messages`, MCP `list_messages`/`confirm_message`,
//! `loxli status` and `loxli health`): the entries of the Miniserver's message
//! center with room names and local times, choosing one by name, and running
//! one of the actions it offers.
//!
//! Reading was checked on firmware 17.3.12.11. Running an action was not tested
//! on a Miniserver, so [`send`] reads the messages again to see what it did.

use anyhow::Result;
use loxone_client::client::LoxClient;
use loxone_client::messages::{Message, MessageAction, MessageState, Severity};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use crate::actions::{Action, is_message_confirm};
use crate::util::clean;

/// When to look whether a message is confirmed, after the command.
const CHECKS: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_millis(500),
    Duration::from_millis(1000),
];

/// The first group of a UUID: shorter text is a name ("Bad", "Cafe").
const UUID_START: usize = 8;

// ── Errors ────────────────────────────────────────────────────────────────────

/// A failure with its own error code. The text can hold a message's title, so
/// it must not pick the code.
#[derive(Debug)]
pub struct MessageError {
    pub code: &'static str,
    message: String,
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for MessageError {}

fn error(code: &'static str, message: String) -> anyhow::Error {
    MessageError { code, message }.into()
}

// ── Reading ───────────────────────────────────────────────────────────────────

/// Something a message offers to do.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ActionInfo {
    pub id: i64,
    /// In the language of the message
    pub title: String,
    /// The Loxone app opens a page for it; the Miniserver does not run it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub app_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Needs the visualization password
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secured: bool,
    /// The permission bits the user needs; 0 for none
    pub required_permissions: i64,
}

impl From<&MessageAction> for ActionInfo {
    fn from(a: &MessageAction) -> Self {
        Self {
            id: a.id,
            title: a.title.clone(),
            app_only: a.opens_page(),
            link: a.link.clone(),
            secured: a.secured,
            required_permissions: a.required_permissions,
        }
    }
}

/// A system message. Times are Unix seconds, and local time in `*_text`.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct MessageInfo {
    pub uuid: String,
    /// open, confirmed (the cause is still there) or past (the cause is gone)
    pub state: String,
    /// 1 info, 2 warning, 3 important, 4 critical
    pub severity: i64,
    /// `severity` in words
    pub severity_text: String,
    /// The device or control it is about
    pub name: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_uuid: Option<String>,
    /// Where the device is installed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// When it last happened
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_text: Option<String>,
    /// Every time it happened
    pub timestamps: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_at_text: Option<String>,
    /// Since when the cause is gone
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub past_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub past_at_text: Option<String>,
    /// When somebody opened it in the Loxone app
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at_text: Option<String>,
    /// The Loxone app locks the control the message is about
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locks_control: bool,
    /// The kind of message, as a number
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_uuids: Vec<String>,
    /// The action that confirms the message, if it offers one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_action: Option<i64>,
    pub actions: Vec<ActionInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_link: Option<String>,
}

impl MessageInfo {
    fn new(m: &Message, rooms: &HashMap<String, String>) -> Self {
        Self {
            uuid: m.uuid.clone(),
            state: m.state().name().into(),
            severity: m.severity_code,
            severity_text: m.severity().name().into(),
            name: m.affected_name.clone(),
            title: m.title.clone(),
            description: plain(&m.description),
            room: m.room_uuid.as_ref().and_then(|u| rooms.get(u)).cloned(),
            room_uuid: m.room_uuid.clone(),
            place: m.installation_place.clone(),
            time: m.last_time(),
            time_text: m.last_time().and_then(local_time),
            timestamps: m.timestamps.clone(),
            confirmed_at: m.confirmed_at,
            confirmed_at_text: m.confirmed_at.and_then(local_time),
            past_at: m.historic_at,
            past_at_text: m.historic_at.and_then(local_time),
            read_at: m.read_at,
            read_at_text: m.read_at.and_then(local_time),
            locks_control: m.locks_control,
            event_id: m.event_id,
            source_uuid: m.source_uuid.clone(),
            affected_uuids: m.affected_uuids.clone(),
            confirm_action: m.confirm_action().map(|a| a.id),
            actions: m.actions.iter().map(ActionInfo::from).collect(),
            help_link: m.help_link.clone(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.state == MessageState::Open.name()
    }

    /// `Device 1: Device Offline`, safe to print.
    pub fn label(&self) -> String {
        let parts = [&self.name, &self.title].map(|s| clean(s));
        parts
            .iter()
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(": ")
    }

    /// The room and the place of installation.
    pub fn location(&self) -> Option<String> {
        let parts: Vec<&str> = [&self.room, &self.place]
            .into_iter()
            .filter_map(|p| p.as_deref())
            .collect();
        (!parts.is_empty()).then(|| clean(&parts.join(", ")))
    }
}

/// The Miniserver writes some line breaks as HTML.
fn plain(text: &str) -> String {
    let mut out = text.to_string();
    for tag in ["<br>", "<br/>", "<br />", "<BR>"] {
        out = out.replace(tag, "\n");
    }
    out
}

/// Unix seconds as local time.
fn local_time(unix: i64) -> Option<String> {
    use chrono::TimeZone;
    let t = chrono::Local.timestamp_opt(unix, 0).single()?;
    Some(t.format("%Y-%m-%d %H:%M:%S").to_string())
}

/// The message center and its messages, the newest first.
#[derive(Debug, Clone)]
pub struct Inbox {
    pub center: String,
    pub messages: Vec<MessageInfo>,
}

/// Read every message: open, confirmed and past ones. Changes nothing, and
/// does not mark them as read.
pub fn read(lox: &mut LoxClient) -> Result<Inbox> {
    let Some(center) = lox.message_center()? else {
        return Err(error(
            "no_message_center",
            "The structure file has no message center. It needs firmware 10.0 or newer; \
             after an update, run `loxli cache refresh`."
                .into(),
        ));
    };
    read_center(lox, &center.uuid)
}

fn read_center(lox: &mut LoxClient, center: &str) -> Result<Inbox> {
    let mut entries = lox.messages(center)?.entries;
    entries.sort_by_key(|m| std::cmp::Reverse(m.last_time()));
    let rooms = room_names(lox)?;
    Ok(Inbox {
        center: center.to_string(),
        messages: entries
            .iter()
            .map(|m| MessageInfo::new(m, &rooms))
            .collect(),
    })
}

/// The rooms of the structure file, by UUID.
fn room_names(lox: &mut LoxClient) -> Result<HashMap<String, String>> {
    let rooms = lox
        .get_structure()?
        .get("rooms")
        .and_then(|r| r.as_object());
    Ok(rooms
        .into_iter()
        .flatten()
        .filter_map(|(uuid, r)| Some((uuid.clone(), r.get("name")?.as_str()?.to_string())))
        .collect())
}

// ── Summary ───────────────────────────────────────────────────────────────────

/// The open messages by severity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub by_severity: BTreeMap<Severity, usize>,
}

impl Summary {
    pub fn new(messages: &[Message]) -> Self {
        let mut by_severity = BTreeMap::new();
        for m in messages.iter().filter(|m| m.is_open()) {
            *by_severity.entry(m.severity()).or_default() += 1;
        }
        Self { by_severity }
    }

    pub fn open(&self) -> usize {
        self.by_severity.values().sum()
    }

    /// Every severity with its number of open messages, also 0.
    pub fn counts(&self) -> impl Iterator<Item = (Severity, usize)> {
        Severity::ALL
            .into_iter()
            .map(|s| (s, self.by_severity.get(&s).copied().unwrap_or(0)))
    }

    /// The worst severity of an open message.
    pub fn worst(&self) -> Option<Severity> {
        self.by_severity.keys().next_back().copied()
    }
}

/// The open messages, for an overview: `None` on a Miniserver without a
/// message center. The caller shows an error instead of failing on it, since
/// a user may lack the right to read the messages.
pub fn summary(lox: &mut LoxClient) -> Option<Result<Summary>> {
    let center = match lox.message_center() {
        Ok(center) => center?,
        Err(e) => return Some(Err(e.into())),
    };
    Some(
        lox.messages_once(&center.uuid)
            .map(|m| Summary::new(&m.entries))
            .map_err(Into::into),
    )
}

// ── Choosing a message ────────────────────────────────────────────────────────

impl Inbox {
    /// The message `query` names: its UUID, the start of it (the first group
    /// at least), or a part of its name or title. A name finds an open message
    /// first. More than one is an error, never a guess.
    pub fn find(&self, query: &str) -> Result<&MessageInfo> {
        let q = query.trim().to_lowercase();
        if let Some(m) = self
            .messages
            .iter()
            .find(|m| !q.is_empty() && m.uuid.to_lowercase() == q)
        {
            return Ok(m);
        }
        let by_name = |open: bool| {
            let hits: Vec<&MessageInfo> = self
                .messages
                .iter()
                .filter(|m| m.is_open() == open && m.label().to_lowercase().contains(&q))
                .collect();
            let exact = |m: &&MessageInfo| {
                m.name.to_lowercase() == q
                    || m.title.to_lowercase() == q
                    || m.label().to_lowercase() == q
            };
            match hits.iter().copied().filter(exact).collect::<Vec<_>>() {
                e if !e.is_empty() => e,
                _ => hits,
            }
        };
        let by_uuid = || {
            self.messages
                .iter()
                .filter(|m| q.len() >= UUID_START && m.uuid.to_lowercase().starts_with(&q))
                .collect::<Vec<_>>()
        };
        let mut hits = Vec::new();
        if !q.is_empty() {
            hits = by_uuid();
            if hits.is_empty() {
                hits = by_name(true);
            }
            if hits.is_empty() {
                hits = by_name(false);
            }
        }
        match hits.as_slice() {
            [one] => Ok(one),
            [] => Err(error(
                "message_not_found",
                format!(
                    "No message matching '{query}'. List all messages to see their names and IDs."
                ),
            )),
            many => {
                let list: Vec<String> = many
                    .iter()
                    .map(|m| format!("  {}  {} ({})", m.uuid, m.label(), m.state))
                    .collect();
                Err(error(
                    "ambiguous_message",
                    format!(
                        "'{query}' matches {} messages. Use the ID of one:\n{}",
                        many.len(),
                        list.join("\n")
                    ),
                ))
            }
        }
    }

    /// Plan to confirm the message `query` names, with its own "Confirm" or
    /// "OK". Never with another action it offers.
    pub fn plan_confirm(&self, query: &str) -> Result<MessageChange> {
        let m = self.find(query)?;
        if !m.is_open() {
            let (text, at) = if m.state == MessageState::Confirmed.name() {
                ("is confirmed already", &m.confirmed_at_text)
            } else {
                ("is over: its cause is gone", &m.past_at_text)
            };
            let since = at.as_ref().map(|t| format!(" ({t})")).unwrap_or_default();
            return Err(error(
                "message_not_open",
                format!(
                    "'{}' {text}{since}. There is nothing to confirm.",
                    m.label()
                ),
            ));
        }
        let action = m
            .confirm_action
            .and_then(|id| m.actions.iter().find(|a| a.id == id));
        match action {
            Some(a) => self.plan(m, a),
            None => Err(error(
                "action_not_available",
                format!(
                    "'{}' offers no action to confirm it. {}",
                    m.label(),
                    offers(m)
                ),
            )),
        }
    }

    /// Plan to run the action `id` of the message `query` names.
    pub fn plan_action(&self, query: &str, id: i64) -> Result<MessageChange> {
        let m = self.find(query)?;
        match m.actions.iter().find(|a| a.id == id) {
            Some(a) => self.plan(m, a),
            None => Err(error(
                "action_not_available",
                format!("'{}' has no action {id}. {}", m.label(), offers(m)),
            )),
        }
    }

    fn plan(&self, m: &MessageInfo, a: &ActionInfo) -> Result<MessageChange> {
        let refuse = |why: String| {
            Err(error(
                "action_not_available",
                format!("'{}' ({}) {why}", clean(&a.title), a.id),
            ))
        };
        if a.app_only {
            return refuse(match &a.link {
                Some(link) => format!("only opens a page: {link}"),
                None => "only opens a page in the Loxone app.".into(),
            });
        }
        if a.secured {
            return refuse("needs the visualization password. Run it in the Loxone app.".into());
        }
        let action = Action::Message {
            entry: m.uuid.clone(),
            action: a.id,
        };
        Ok(MessageChange {
            ok: true,
            action_id: a.id,
            action: a.title.clone(),
            request: format!("GET /jdev/sps/io/{}/{}", self.center, action.main_command()),
            dry_run: false,
            confirmed_by_user: false,
            note: None,
            message: m.clone(),
            center: self.center.clone(),
            intent: action,
        })
    }
}

/// The actions a message offers, for an error text.
fn offers(m: &MessageInfo) -> String {
    if m.actions.is_empty() {
        return "It offers no actions.".into();
    }
    let list: Vec<String> = m
        .actions
        .iter()
        .map(|a| format!("{} \"{}\"", a.id, clean(&a.title)))
        .collect();
    format!("It offers: {}.", list.join(", "))
}

// ── Running an action ─────────────────────────────────────────────────────────

/// An action of a system message, planned or done.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct MessageChange {
    pub ok: bool,
    pub action_id: i64,
    /// The action's title, in the language of the message
    pub action: String,
    pub request: String,
    /// Nothing was sent (dry run)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
    /// The user confirmed the action when asked (MCP)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed_by_user: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The message as last read: after the action, unless it is a dry run
    pub message: MessageInfo,
    #[serde(skip)]
    center: String,
    /// What is sent, with its risk
    #[serde(skip)]
    pub intent: Action,
}

impl MessageChange {
    /// The question a confirmation asks.
    pub fn question(&self) -> String {
        let m = &self.message;
        let since = m
            .time_text
            .as_ref()
            .map(|t| format!(", {t}"))
            .unwrap_or_default();
        let what = format!("'{}' ({}{since})", m.label(), m.severity_text);
        if is_message_confirm(self.action_id) {
            format!("Confirm the system message {what}?")
        } else {
            format!(
                "Run '{}' ({}) of the system message {what}?",
                clean(&self.action),
                self.action_id
            )
        }
    }

    /// The `loxli` command that does the same.
    pub fn cli(&self) -> String {
        self.intent.to_cli(&self.message.uuid, None)
    }
}

/// Send the planned action, once, and read the messages again to see what it
/// did. An error when a confirmed message is still open afterwards.
pub fn send(lox: &mut LoxClient, change: &mut MessageChange) -> Result<()> {
    lox.run_message_action(&change.center, &change.message.uuid, change.action_id)?;
    let confirming = is_message_confirm(change.action_id);
    let checks: &[Duration] = if confirming { &CHECKS } else { &CHECKS[..1] };
    for wait in checks {
        std::thread::sleep(*wait);
        let inbox = match read_center(lox, &change.center) {
            Ok(inbox) => inbox,
            Err(e) => {
                change.note = Some(format!(
                    "The Miniserver accepted it. Reading the messages again failed: {e:#}"
                ));
                return Ok(());
            }
        };
        match inbox
            .messages
            .into_iter()
            .find(|m| m.uuid == change.message.uuid)
        {
            Some(m) => change.message = m,
            None => {
                change.note = Some("The message is no longer in the list.".into());
                return Ok(());
            }
        }
        if !confirming || !change.message.is_open() {
            return Ok(());
        }
    }
    Err(error(
        "not_confirmed",
        format!(
            "The Miniserver accepted the command, but '{}' is still open. Confirm it in the Loxone app.",
            change.message.label()
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loxone_client::messages::Messages;
    use serde_json::{Value, json};

    const CENTER: &str = "1f000000-001a-0000-ffff000000000000";

    fn uuid(n: u32) -> String {
        format!("1f0000{n:02x}-0000-0000-ffff000000000000")
    }

    fn message(n: u32, name: &str, title: &str, more: Value) -> Value {
        let mut m = json!({
            "entryUuid": uuid(n), "severity": 2, "affectedName": name, "title": title,
            "timestamps": [1_767_229_200 + n],
            "actions": [{ "actionId": 1005, "title": "Confirm" }],
        });
        for (k, v) in more.as_object().unwrap() {
            m[k] = v.clone();
        }
        m
    }

    fn inbox(entries: &[Value]) -> Inbox {
        let parsed = Messages::parse(&json!({ "entries": entries })).unwrap();
        Inbox {
            center: CENTER.into(),
            messages: parsed
                .entries
                .iter()
                .map(|m| MessageInfo::new(m, &HashMap::new()))
                .collect(),
        }
    }

    fn code(e: anyhow::Error) -> &'static str {
        crate::categorize_error(&e)
    }

    #[test]
    fn a_name_finds_the_exact_and_the_open_message_first() {
        let i = inbox(&[
            message(1, "Lamp", "Offline", json!({ "setHistoricAt": 5 })),
            message(2, "Lamp", "Offline", json!({})),
            message(3, "Lamp 2", "Offline", json!({})),
            message(4, "Bad", "Battery low", json!({ "confirmedAt": 5 })),
        ]);
        assert_eq!(i.find("lamp").unwrap().uuid, uuid(2));
        assert_eq!(i.find("Lamp 2: Offline").unwrap().uuid, uuid(3));
        // nothing open: the confirmed one
        assert_eq!(i.find("battery").unwrap().uuid, uuid(4));
        assert_eq!(i.find(&uuid(1).to_uppercase()).unwrap().uuid, uuid(1));
        assert_eq!(i.find("1f000003").unwrap().uuid, uuid(3));
        assert_eq!(code(i.find("offline").unwrap_err()), "ambiguous_message");
        // too short for an ID, and in no name
        assert_eq!(code(i.find("1f0000").unwrap_err()), "message_not_found");
    }

    #[test]
    fn line_breaks_are_line_breaks() {
        let text = json!({ "desc": "No answer.<br>Check the power.<br />Then the cable." });
        let i = inbox(&[message(1, "Lamp", "Offline", text)]);
        assert_eq!(
            i.messages[0].description,
            "No answer.\nCheck the power.\nThen the cable."
        );
    }

    /// The title must not pick the code of the error.
    #[test]
    fn errors_keep_their_code_whatever_the_title_says() {
        let i = inbox(&[message(
            1,
            "Gateway",
            "Connection timeout",
            json!({ "confirmedAt": 5 }),
        )]);
        assert_eq!(
            code(i.plan_confirm("gateway").unwrap_err()),
            "message_not_open"
        );
        assert_eq!(
            code(i.plan_action("gateway", 7).unwrap_err()),
            "action_not_available"
        );
    }

    #[test]
    fn actions_for_the_app_are_refused() {
        let i = inbox(&[message(
            1,
            "Lamp",
            "Offline",
            json!({ "actions": [
                { "actionId": 1005, "title": "Confirm", "isSecured": true },
                { "actionId": 1100, "title": "Open", "link": "https://example.com/x" },
                { "actionId": 1007, "title": "Go to the control" },
            ] }),
        )]);
        for (id, expected) in [
            (1005, "visualization password"),
            (1100, "https://example.com/x"),
            (1007, "in the Loxone app"),
        ] {
            let e = i.plan_action("lamp", id).unwrap_err().to_string();
            assert!(e.contains(expected), "{e}");
        }
        assert!(i.plan_confirm("lamp").is_err());
    }

    #[test]
    fn a_plan_asks_for_exactly_what_it_sends() {
        let i = inbox(&[message(
            1,
            "La\u{1b}[31mmp",
            "Offline",
            json!({ "actions": [
                { "actionId": 2009, "title": "Stop monitoring" },
                { "actionId": 1003, "title": "OK" },
            ] }),
        )]);
        let c = i.plan_confirm("offline").unwrap();
        assert!(c.request.ends_with(&format!("/action/{}/1003", uuid(1))));
        assert_eq!(c.cli(), format!("loxli messages confirm {}", uuid(1)));
        assert_eq!(c.intent.risk(), crate::actions::Risk::Confirm);
        let q = c.question();
        assert!(q.starts_with("Confirm the system message 'Lamp: Offline' (warning, "));
        let c = i.plan_action("offline", 2009).unwrap();
        assert!(c.question().starts_with("Run 'Stop monitoring' (2009)"));
        assert_eq!(c.cli(), format!("loxli messages run {} 2009", uuid(1)));
    }

    #[test]
    fn the_summary_counts_open_messages_only() {
        let parsed = Messages::parse(&json!({ "entries": [
            message(1, "A", "x", json!({ "severity": 4, "confirmedAt": 5 })),
            message(2, "B", "x", json!({ "severity": 3 })),
            message(3, "C", "x", json!({ "severity": 1 })),
            message(4, "D", "x", json!({ "severity": 77 })),
        ] }))
        .unwrap();
        let s = Summary::new(&parsed.entries);
        assert_eq!((s.open(), s.worst()), (3, Some(Severity::Important)));
        let counts: Vec<_> = s.counts().map(|(s, n)| (s.name(), n)).collect();
        assert_eq!(
            counts,
            [
                ("unknown", 1),
                ("info", 1),
                ("warning", 0),
                ("important", 1),
                ("critical", 0)
            ]
        );
        assert_eq!(Summary::new(&[]).worst(), None);
    }
}
