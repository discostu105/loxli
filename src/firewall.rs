//! The Miniserver's application firewall, for every front-end: what it does
//! with a client in words, and lifting a block, with a look afterwards.

use anyhow::{Result, bail};
use loxone_client::LoxClient;
use loxone_client::firewall::{Client, FirewallStatus};

use crate::util::{clean, http_status};

/// The status. `None` on a firmware without the firewall.
pub fn read(lox: &LoxClient) -> Result<Option<FirewallStatus>> {
    match lox.firewall_status() {
        Ok(status) => Ok(Some(status)),
        Err(e) => {
            let e = anyhow::Error::from(e);
            match http_status(&e) {
                Some(h) if h.status == 404 => Ok(None),
                _ => Err(e),
            }
        }
    }
}

/// The status after a command: the firewall was there a moment ago.
fn read_again(lox: &LoxClient) -> Result<FirewallStatus> {
    match read(lox)? {
        Some(status) => Ok(status),
        None => bail!("The Miniserver accepted the command, but now it has no firewall"),
    }
}

/// Lift the block of one client. An error when it is still there afterwards.
pub fn unblock(lox: &LoxClient, client: &Client) -> Result<()> {
    lox.firewall_unblock(&client.reference)?;
    let after = read_again(lox)?;
    if after.restricted().any(|c| c.reference == client.reference) {
        bail!(
            "The Miniserver accepted the command, but {} is still blocked",
            clean(&client.address)
        );
    }
    Ok(())
}

/// Lift every block. An error when one is still there afterwards.
pub fn unblock_all(lox: &LoxClient) -> Result<()> {
    lox.firewall_unblock_all()?;
    match read_again(lox)?.restricted().count() {
        0 => Ok(()),
        1 => bail!("The Miniserver accepted the command, but 1 client is still blocked"),
        n => bail!("The Miniserver accepted the command, but {n} clients are still blocked"),
    }
}

/// End a lockdown. An error when it goes on.
pub fn end_lockdown(lox: &LoxClient) -> Result<()> {
    lox.firewall_end_lockdown()?;
    if read_again(lox)?.lockdown.active {
        bail!("The Miniserver accepted the command, but the lockdown is still active");
    }
    Ok(())
}

/// What the firewall does with a client, in words.
pub fn state(c: &Client) -> String {
    let wait = |secs: u64| match secs {
        0 => String::new(),
        s => format!(" for {}", time_left(s)),
    };
    if c.measure == "block" || c.block_remaining > 0 {
        format!("blocked{}", wait(c.block_remaining))
    } else if c.login_block_remaining > 0 {
        format!("login blocked{}", wait(c.login_block_remaining))
    } else {
        match c.measure.as_str() {
            "allow" => "allowed".into(),
            "delay" => "slowed down".into(),
            "tooMany" => "refused, too many requests".into(),
            other => clean(other),
        }
    }
}

/// `90 s`, `12 min`
pub fn time_left(secs: u64) -> String {
    match secs {
        s if s < 120 => format!("{s} s"),
        s => format!("{} min", s.div_ceil(60)),
    }
}
