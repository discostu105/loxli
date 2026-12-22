//! `loxli firewall`: the Miniserver's application firewall.

use anyhow::{Result, bail};
use clap::Subcommand;
use loxone_client::LoxClient;
use loxone_client::firewall::{Client, END_LOCKDOWN, FirewallStatus, UNBLOCK_ALL, unblock_path};
use serde_json::json;

use crate::commands::RunContext;
use crate::commands::access::confirm;
use crate::commands::system::print_system_dry_run;
use crate::config::Config;
use crate::util::{clean, http_status};

#[derive(Subcommand)]
pub(crate) enum FirewallCmd {
    /// Lift the block of one client, or of all with --all
    ///
    /// Asks first; --yes skips the question. Then it reads the status again and fails when
    /// the block is still there.
    ///
    /// Failed logins block the address and the user name separately. `loxli firewall` lists the
    /// name as `name:<user>`: unblock both.
    Unblock {
        /// Address of the client, or its `ref` from `loxli firewall -o json`
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        client: Option<String>,
        /// Lift every block
        #[arg(long)]
        all: bool,
        /// Skip the question
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// End a lockdown before its time
    ///
    /// Asks first; --yes skips the question. Not tested on a Miniserver yet.
    EndLockdown {
        /// Skip the question
        #[arg(long, short = 'y')]
        yes: bool,
    },
}

pub fn cmd_firewall(ctx: &RunContext, action: Option<FirewallCmd>) -> Result<()> {
    let lox = Config::load()?.client()?;
    let status = read(&lox)?;
    match action {
        None => show(ctx, &status),
        Some(FirewallCmd::Unblock { client, yes, .. }) => match client {
            Some(name) => unblock(ctx, &lox, find(&status, &name)?, yes),
            None => unblock_all(ctx, &lox, &status, yes),
        },
        Some(FirewallCmd::EndLockdown { yes }) => end_lockdown(ctx, &lox, &status, yes),
    }
}

fn read(lox: &LoxClient) -> Result<FirewallStatus> {
    lox.firewall_status().map_err(|e| {
        let e = anyhow::Error::from(e);
        if http_status(&e).is_some_and(|h| h.status == 404) {
            return e.context(
                "This Miniserver has no application firewall. Firmware 17.3.12.11 has one: \
                 see `loxli update check`",
            );
        }
        e
    })
}

/// The one client with this address or reference.
fn find<'a>(status: &'a FirewallStatus, name: &str) -> Result<&'a Client> {
    let hits: Vec<&Client> = status
        .clients
        .iter()
        .filter(|c| c.address == name || c.reference == name)
        .collect();
    match hits[..] {
        [one] => Ok(one),
        [] => bail!("The firewall knows no client '{name}'. `loxli firewall` lists them"),
        _ => {
            let refs: Vec<String> = hits
                .iter()
                .map(|c| format!("{} ({})", clean(&c.reference), clean(&c.channel)))
                .collect();
            bail!(
                "'{name}' is the address of {} clients. Name one by its ref: {}",
                hits.len(),
                refs.join(", ")
            )
        }
    }
}

fn unblock(ctx: &RunContext, lox: &LoxClient, client: &Client, yes: bool) -> Result<()> {
    let path = unblock_path(&client.reference)?;
    let address = clean(&client.address);
    if !client.is_restricted() {
        return done(ctx, false, &format!("{address} is not blocked"));
    }
    if ctx.dry_run {
        print_system_dry_run(ctx, "firewall unblock", &path);
        return Ok(());
    }
    confirm(
        ctx,
        yes,
        &format!("Lift the block of {address} ({})?", state(client)),
    )?;
    lox.firewall_unblock(&client.reference)?;
    let after = read(lox)?;
    if after.restricted().any(|c| c.reference == client.reference) {
        bail!("The Miniserver accepted the command, but {address} is still blocked");
    }
    done(ctx, true, &format!("{address} is no longer blocked"))
}

fn unblock_all(
    ctx: &RunContext,
    lox: &LoxClient,
    status: &FirewallStatus,
    yes: bool,
) -> Result<()> {
    let n = status.restricted().count();
    if n == 0 {
        return done(ctx, false, "No client is blocked");
    }
    if ctx.dry_run {
        print_system_dry_run(ctx, "firewall unblock --all", UNBLOCK_ALL);
        return Ok(());
    }
    confirm(ctx, yes, &format!("Lift the block of {}?", clients(n)))?;
    lox.firewall_unblock_all()?;
    let left = read(lox)?.restricted().count();
    if left > 0 {
        bail!(
            "The Miniserver accepted the command, but {} still blocked. `loxli firewall` lists them",
            if left == 1 {
                "1 client is".to_string()
            } else {
                format!("{left} clients are")
            }
        );
    }
    done(ctx, true, "No client is blocked any more")
}

fn end_lockdown(
    ctx: &RunContext,
    lox: &LoxClient,
    status: &FirewallStatus,
    yes: bool,
) -> Result<()> {
    if !status.lockdown.active {
        return done(ctx, false, "There is no lockdown");
    }
    if ctx.dry_run {
        print_system_dry_run(ctx, "firewall end-lockdown", END_LOCKDOWN);
        return Ok(());
    }
    confirm(ctx, yes, "End the lockdown now?")?;
    lox.firewall_end_lockdown()?;
    if read(lox)?.lockdown.active {
        bail!("The Miniserver accepted the command, but the lockdown is still active");
    }
    done(ctx, true, "The lockdown is over")
}

fn done(ctx: &RunContext, changed: bool, message: &str) -> Result<()> {
    if ctx.json {
        println!(
            "{}",
            json!({ "ok": true, "changed": changed, "message": message })
        );
    } else if !ctx.quiet {
        println!("✓  {message}");
    }
    Ok(())
}

fn clients(n: usize) -> String {
    format!("{n} client{}", if n == 1 { "" } else { "s" })
}

/// What the firewall does with a client, in words.
fn state(c: &Client) -> String {
    let wait = |secs: u64| match secs {
        0 => String::new(),
        s if s < 120 => format!(" for {s} s"),
        s => format!(" for {} min", s.div_ceil(60)),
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

fn show(ctx: &RunContext, status: &FirewallStatus) -> Result<()> {
    if ctx.json {
        let mut v = serde_json::to_value(status)?;
        for (entry, c) in v["clients"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .zip(&status.clients)
        {
            entry["restricted"] = json!(c.is_restricted());
        }
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    if !ctx.quiet {
        match status.mode.as_str() {
            "enforce" => println!("Firewall: on, it slows down and blocks attacks"),
            other => println!("Firewall: {}", clean(other)),
        }
        if status.lockdown.active {
            println!("Lockdown: active, {} s left", status.lockdown.remaining);
        }
        if !status.config_error.is_empty() {
            println!("Settings: not read, {}", clean(&status.config_error));
        }
        println!();
    }
    if !ctx.no_header {
        println!(
            "{:<14} {:>10} {:>13} {:>10} {:>8} {:>8} {:>8}",
            "CHANNEL", "REQUESTS", "FAILED LOGINS", "NOT FOUND", "DELAYED", "REFUSED", "BLOCKED"
        );
        println!("{}", "─".repeat(77));
    }
    for c in &status.channels {
        println!(
            "{:<14} {:>10} {:>13} {:>10} {:>8} {:>8} {:>8}",
            clean(&c.channel),
            c.requests,
            c.failed_logins,
            c.not_found,
            c.delayed,
            c.too_many,
            c.blocked
        );
    }
    println!();
    if !ctx.no_header {
        println!(
            "{:<40} {:<14} {:<13} STATE",
            "CLIENT", "CHANNEL", "FAILED LOGINS"
        );
        println!("{}", "─".repeat(90));
    }
    // the restricted ones first
    let mut sorted: Vec<&Client> = status.clients.iter().collect();
    sorted.sort_by_key(|c| !c.is_restricted());
    for c in sorted {
        println!(
            "{:<40} {:<14} {:<13} {}",
            clean(&c.address),
            clean(&c.channel),
            format!("{} of {}", c.failed_logins, c.max_failed_logins),
            state(c)
        );
    }
    if !ctx.quiet {
        println!(
            "\n{}, {} restricted",
            clients(status.clients.len()),
            status.restricted().count()
        );
    }
    Ok(())
}
