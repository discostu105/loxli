//! The Miniserver's application firewall: its status, and lifting a block.
//!
//! It watches the requests, slows down a client that behaves like an attack
//! and locks it out for a while. No Loxone document describes the interface.
//! The paths are the ones Loxone Config 17.3.12.11 uses:
//!
//! - `jdev/sys/firewallstatus` answers with the status as plain JSON, without
//!   the `LL` envelope. Seen on firmware 17.3.12.11.
//! - `jdev/sys/firewall/unblock/{ref}`, `unblock/all` and `endlockdown` lift
//!   a block and end a lockdown. Nobody has sent these to a Miniserver from
//!   here yet.

use serde::Serialize;
use serde_json::Value;

use crate::client::LoxClient;
use crate::error::{HttpStatusError, Result, bail, err};
use crate::system::code_of;

/// What the firewall reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FirewallStatus {
    /// `enforce` when attacks are slowed down and blocked.
    pub mode: String,
    pub lockdown: Lockdown,
    /// Why the Miniserver could not read its firewall settings; empty when it
    /// could.
    pub config_error: String,
    /// The counters, one entry per way in.
    pub channels: Vec<Channel>,
    /// Who sent requests lately.
    pub clients: Vec<Client>,
}

/// The state in which the firewall restricts everybody of a channel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Lockdown {
    pub active: bool,
    /// Seconds until it ends.
    pub remaining: u64,
}

/// A way into the Miniserver and what came through it since the last start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Channel {
    /// `lan`, `external`, `remoteConnect` or `internal`.
    pub channel: String,
    pub requests: u64,
    pub failed_logins: u64,
    pub not_found: u64,
    /// Requests answered late.
    pub delayed: u64,
    /// Requests refused with "too many requests".
    pub too_many: u64,
    pub blocked: u64,
}

/// A client the firewall keeps a score for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Client {
    /// Names the client in [`LoxClient::firewall_unblock`].
    #[serde(rename = "ref")]
    pub reference: String,
    /// Its address.
    pub address: String,
    pub channel: String,
    /// The user it is logged in as, when the Miniserver names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_uuid: Option<String>,
    /// What happens to its requests: `allow`, `delay`, `tooMany`, `block`.
    pub measure: String,
    pub score: u64,
    /// Seconds until its block ends.
    pub block_remaining: u64,
    /// Seconds until it may log in again.
    pub login_block_remaining: u64,
    pub failed_logins: u64,
    pub max_failed_logins: u64,
    /// Seconds since its last request.
    pub idle: u64,
}

impl Client {
    /// Whether the firewall slows it down or locks it out now.
    pub fn is_restricted(&self) -> bool {
        self.measure != "allow" || self.block_remaining > 0 || self.login_block_remaining > 0
    }
}

/// A count at `key`; 0 when it is missing or something else.
fn num(v: &Value, key: &str) -> u64 {
    v[key]
        .as_u64()
        .or_else(|| v[key].as_f64().map(|f| f.max(0.0) as u64))
        .unwrap_or(0)
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn list<T>(v: &Value, key: &str, read: impl Fn(&Value) -> T) -> Vec<T> {
    v[key]
        .as_array()
        .map(|a| a.iter().map(read).collect())
        .unwrap_or_default()
}

impl FirewallStatus {
    /// Read the answer to `jdev/sys/firewallstatus`.
    pub fn parse(answer: &str) -> Result<FirewallStatus> {
        let v: Value = serde_json::from_str(answer)
            .map_err(|_| err!("the Miniserver sent no firewall status"))?;
        if v["mode"].as_str().is_none() {
            bail!("the Miniserver sent no firewall status");
        }
        Ok(FirewallStatus {
            mode: text(&v, "mode"),
            lockdown: Lockdown {
                active: v["lockdown"]["active"].as_bool().unwrap_or(false),
                remaining: num(&v["lockdown"], "remaining"),
            },
            config_error: text(&v["firewallJson"], "lastError"),
            channels: list(&v, "channels", |c| Channel {
                channel: text(c, "channel"),
                requests: num(c, "requests"),
                failed_logins: num(c, "loginFailed"),
                not_found: num(c, "notFound"),
                delayed: num(&c["measures"], "delay"),
                too_many: num(&c["measures"], "tooMany"),
                blocked: num(&c["measures"], "block"),
            }),
            clients: list(&v, "clients", |c| Client {
                reference: text(c, "ref"),
                address: text(c, "key"),
                channel: text(c, "channel"),
                user_uuid: c["userUuid"]
                    .as_str()
                    .filter(|u| !u.is_empty())
                    .map(str::to_string),
                measure: text(c, "measure"),
                score: num(c, "score"),
                block_remaining: num(c, "blockRemaining"),
                login_block_remaining: num(c, "loginBlockRemaining"),
                failed_logins: num(c, "loginFailures"),
                max_failed_logins: num(c, "maxLoginFailures"),
                idle: num(c, "idle"),
            }),
        })
    }

    /// The clients the firewall slows down or locks out now.
    pub fn restricted(&self) -> impl Iterator<Item = &Client> {
        self.clients.iter().filter(|c| c.is_restricted())
    }
}

/// The path that lifts the block of one client. The reference goes into the
/// path as it is, so only the characters the Miniserver uses pass.
pub fn unblock_path(reference: &str) -> Result<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_');
    // "all" would lift every block
    if reference.is_empty() || reference == "all" || !reference.chars().all(plain) {
        bail!("{reference:?} is not a client reference of the firewall");
    }
    Ok(format!("/jdev/sys/firewall/unblock/{reference}"))
}

/// The path that lifts every block.
pub const UNBLOCK_ALL: &str = "/jdev/sys/firewall/unblock/all";
/// The path that ends a lockdown.
pub const END_LOCKDOWN: &str = "/jdev/sys/firewall/endlockdown";

impl LoxClient {
    /// The firewall's status. Changes nothing. The error is an HTTP 404 on a
    /// firmware without the firewall, also when the 404 comes in the envelope.
    pub fn firewall_status(&self) -> Result<FirewallStatus> {
        let path = "/jdev/sys/firewallstatus";
        let answer = self.get_text(path)?;
        if serde_json::from_str(&answer).is_ok_and(|v| code_of(&v) == Some(404)) {
            return Err(HttpStatusError {
                status: 404,
                path: path.into(),
            }
            .into());
        }
        // a refusal comes in the usual envelope
        Self::value_of(path, &answer)?;
        FirewallStatus::parse(&answer)
    }

    /// Lift the block of one client, named by its [`Client::reference`].
    pub fn firewall_unblock(&self, reference: &str) -> Result<()> {
        self.command_value(&unblock_path(reference)?).map(drop)
    }

    /// Lift every block.
    pub fn firewall_unblock_all(&self) -> Result<()> {
        self.command_value(UNBLOCK_ALL).map(drop)
    }

    /// End a lockdown before its time.
    pub fn firewall_end_lockdown(&self) -> Result<()> {
        self.command_value(END_LOCKDOWN).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::Connection;
    use httpmock::prelude::*;

    const SAMPLE: &str = include_str!("../tests/fixtures/firewallstatus.json");

    #[test]
    fn the_status_reads_channels_and_clients() {
        let s = FirewallStatus::parse(SAMPLE).unwrap();
        assert_eq!(s.mode, "enforce");
        assert_eq!(s.lockdown, Lockdown::default());
        assert_eq!(s.config_error, "");
        let lan = &s.channels[0];
        assert_eq!(
            (lan.channel.as_str(), lan.requests, lan.failed_logins),
            ("lan", 126_658, 46)
        );
        assert_eq!((lan.delayed, lan.too_many, lan.blocked), (416, 8, 0));
        assert_eq!(s.clients.len(), 4);
        assert_eq!(s.clients[1].user_uuid, None);
    }

    #[test]
    fn a_block_a_login_block_and_a_measure_restrict_a_client() {
        let s = FirewallStatus::parse(SAMPLE).unwrap();
        let restricted: Vec<&str> = s.restricted().map(|c| c.address.as_str()).collect();
        assert_eq!(restricted, ["192.0.2.45", "198.51.100.7"]);
        let mut c = s.clients[0].clone();
        assert!(!c.is_restricted());
        c.login_block_remaining = 1;
        assert!(c.is_restricted());
    }

    #[test]
    fn something_else_is_no_status() {
        for answer in ["", "<html/>", "{}", r#"{"LL":{"value":"1","Code":"200"}}"#] {
            assert!(FirewallStatus::parse(answer).is_err(), "{answer}");
        }
    }

    #[test]
    fn a_firmware_without_the_firewall_is_a_404_in_either_form() {
        for (status, body) in [
            (404, ""),
            (200, r#"{"LL":{"control":"x","value":"","Code":"404"}}"#),
        ] {
            let server = MockServer::start();
            server.mock(|when, then| {
                when.method(GET).path("/jdev/sys/firewallstatus");
                then.status(status).body(body);
            });
            let lox = LoxClient::new(Connection::new(server.base_url(), "test", "test")).unwrap();
            let e = lox.firewall_status().unwrap_err();
            assert_eq!(e.http_status().map(|s| s.status), Some(404), "{body}");
        }
    }

    #[test]
    fn a_reference_cannot_change_the_path() {
        assert_eq!(
            unblock_path("ref:0:0a1b").unwrap(),
            "/jdev/sys/firewall/unblock/ref:0:0a1b"
        );
        for bad in ["", "all", "a/b", "../reboot", "a?b", "a b", "a%2fb"] {
            assert!(unblock_path(bad).is_err(), "{bad}");
        }
        // the reference comes from the Miniserver and may end up on a terminal
        let e = unblock_path("ref:\u{1b}[2J").unwrap_err().to_string();
        assert!(!e.contains('\u{1b}'), "{e:?}");
    }
}
