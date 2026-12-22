//! `loxli messages`: the Miniserver's system messages, and confirming one.
//! Also the line about them in `loxli status` and `loxli health`.

use anyhow::Result;
use clap::Subcommand;
use loxone_client::LoxClient;
use serde_json::{Value, json};

use crate::actions::{Risk, is_message_confirm};
use crate::commands::RunContext;
use crate::commands::access::confirm;
use crate::config::Config;
use crate::messages::{self, Inbox, MessageChange, MessageInfo};
use crate::util::clean;

#[derive(Subcommand)]
pub(crate) enum MessagesCmd {
    /// Show one message: description, times and the actions it offers
    Show {
        /// ID of the message, the start of it, or a part of its name or title
        message: String,
    },
    /// Confirm a message, with the "Confirm" or "OK" it offers
    ///
    /// Asks first; --yes skips the question. It never runs another action. Then it
    /// reads the messages again and fails when the message is still open.
    /// Not tested on a Miniserver yet.
    Confirm {
        /// ID of the message, the start of it, or a part of its name or title
        message: String,
        /// Skip the question
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Run another action a message offers, such as "Stop monitoring this device"
    ///
    /// `loxli messages show` lists the actions with their IDs. Asks first; --yes skips the
    /// question. Not tested on a Miniserver yet.
    Run {
        /// ID of the message, the start of it, or a part of its name or title
        message: String,
        /// ID of the action, e.g. 2009
        action: i64,
        /// Skip the question
        #[arg(long, short = 'y')]
        yes: bool,
    },
}

pub fn cmd_messages(ctx: &RunContext, all: bool, action: Option<MessagesCmd>) -> Result<()> {
    let mut lox = Config::load()?.client()?;
    let inbox = messages::read(&mut lox)?;
    match action {
        None => list(ctx, inbox, all),
        Some(MessagesCmd::Show { message }) => show(ctx, inbox.find(&message)?),
        Some(MessagesCmd::Confirm { message, yes }) => {
            change(ctx, &mut lox, inbox.plan_confirm(&message)?, yes)
        }
        Some(MessagesCmd::Run {
            message,
            action,
            yes,
        }) => change(ctx, &mut lox, inbox.plan_action(&message, action)?, yes),
    }
}

fn list(ctx: &RunContext, inbox: Inbox, all: bool) -> Result<()> {
    let total = inbox.messages.len();
    let open = inbox.messages.iter().filter(|m| m.is_open()).count();
    let shown: Vec<MessageInfo> = inbox
        .messages
        .into_iter()
        .filter(|m| all || m.is_open())
        .collect();
    if ctx.json {
        println!("{}", serde_json::to_string_pretty(&shown)?);
        return Ok(());
    }
    if shown.is_empty() {
        println!("No {}messages.", if all { "" } else { "open " });
        return Ok(());
    }
    // the state says something only next to other states
    let state = |s: &str| {
        if all {
            format!("{s:<10} ")
        } else {
            String::new()
        }
    };
    if !ctx.no_header {
        println!(
            "{:<10} {}{:<19} {:<24} {:<35} MESSAGE",
            "SEVERITY",
            state("STATE"),
            "TIME",
            "ROOM",
            "ID"
        );
        println!("{}", "─".repeat(if all { 136 } else { 125 }));
    }
    for m in &shown {
        println!(
            "{:<10} {}{:<19} {:<24} {:<35} {}",
            m.severity_text,
            state(&m.state),
            m.time_text.as_deref().unwrap_or("─"),
            m.location().as_deref().unwrap_or("─"),
            m.uuid,
            m.label()
        );
    }
    if !ctx.quiet {
        if all {
            println!("\n{total} messages, {open} open");
        } else {
            println!("\n{open} open message{}", if open == 1 { "" } else { "s" });
        }
    }
    Ok(())
}

fn show(ctx: &RunContext, m: &MessageInfo) -> Result<()> {
    if ctx.json {
        println!("{}", serde_json::to_string_pretty(m)?);
        return Ok(());
    }
    println!("{}\n", m.label());
    let row = |label: &str, value: Option<&str>| {
        if let Some(v) = value {
            println!("  {:<11} {}", format!("{label}:"), clean(v));
        }
    };
    row("Severity", Some(&m.severity_text));
    row("State", Some(&m.state));
    let time = m.time_text.as_ref().map(|t| match m.timestamps.len() {
        0 | 1 => t.clone(),
        n => format!("{t} ({n} times)"),
    });
    row("Time", time.as_deref());
    row("Confirmed", m.confirmed_at_text.as_deref());
    row("Over since", m.past_at_text.as_deref());
    row("Room", m.location().as_deref());
    row(
        "Locks",
        m.locks_control
            .then_some("the app locks the control the message is about"),
    );
    row("Help", m.help_link.as_deref());
    row("ID", Some(&m.uuid));
    if !m.description.is_empty() {
        println!();
        for line in m.description.lines() {
            println!("  {}", clean(line));
        }
    }
    if !m.actions.is_empty() {
        println!("\n  Actions:");
        for a in &m.actions {
            let note = if a.app_only {
                " (opens a page in the app)"
            } else if a.secured {
                " (needs the visualization password)"
            } else if m.confirm_action == Some(a.id) {
                " (loxli messages confirm)"
            } else if a.required_permissions != 0 {
                " (needs further rights)"
            } else {
                ""
            };
            println!("    {:<6} {}{note}", a.id, clean(&a.title));
        }
    }
    Ok(())
}

/// Show a planned action (--dry-run), or ask and run it.
fn change(ctx: &RunContext, lox: &mut LoxClient, mut c: MessageChange, yes: bool) -> Result<()> {
    if ctx.dry_run {
        c.dry_run = true;
        if ctx.json {
            println!("{}", serde_json::to_string_pretty(&c)?);
        } else if !ctx.quiet {
            println!("[dry-run] {}", c.question());
            println!("  would send: {}", c.request);
        }
        return Ok(());
    }
    if c.intent.risk() == Risk::Confirm {
        confirm(ctx, yes, &c.question())?;
    }
    messages::send(lox, &mut c)?;
    if ctx.json {
        println!("{}", serde_json::to_string_pretty(&c)?);
        return Ok(());
    }
    if !ctx.quiet {
        if is_message_confirm(c.action_id) {
            println!("✓  {} → confirmed", c.message.label());
        } else {
            println!("✓  {} → {}", c.message.label(), clean(&c.action));
        }
        if let Some(note) = &c.note {
            eprintln!("note: {}", clean(note));
        }
    }
    Ok(())
}

// ── loxli status, loxli health ────────────────────────────────────────────────

/// The open messages for an overview: one line of text and the JSON value.
pub struct Overview {
    pub text: String,
    pub json: Value,
}

/// `None` on a Miniserver without a message center. A failed read is part of
/// the overview, never an error.
pub fn overview(lox: &mut LoxClient) -> Option<Overview> {
    Some(match messages::summary(lox)? {
        Ok(s) => Overview {
            text: match s.worst() {
                Some(worst) => format!(
                    "{} open, worst: {} (loxli messages)",
                    s.open(),
                    worst.name()
                ),
                None => "none open".into(),
            },
            json: json!({
                "open": s.open(),
                "worst_severity": s.worst().map(|w| w.code()),
                "worst_severity_text": s.worst().map(|w| w.name()),
                "by_severity": s
                    .by_severity
                    .iter()
                    .map(|(severity, n)| (severity.name(), n))
                    .collect::<std::collections::BTreeMap<_, _>>(),
            }),
        },
        Err(e) => {
            let reason = clean(&format!("{e:#}"));
            Overview {
                text: format!("not readable: {reason}"),
                json: json!({ "open": null, "error": reason }),
            }
        }
    })
}
