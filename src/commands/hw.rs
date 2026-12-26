//! `loxli hw ls`, `search`, `identify`, `pair` and `replace`: the Miniserver's
//! device search (see [`crate::livelearn`] and [`crate::pairing`]).

use anyhow::{Context, Result, anyhow, bail};
use clap::ValueEnum;
use loxone_client::client::LoxClient;
use loxone_config::LoxoneDoc;
use loxone_config::form::{device_number, device_numbers};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use crate::commands::RunContext;
use crate::config::Config;
use crate::hardware;
use crate::livelearn::{self, Base, Found, LiveClock, LiveHttp, PairedDevice};
use crate::pairing::{self, Answer, Change, Plan, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Tech {
    Tree,
    Air,
    Link,
    All,
}

impl Tech {
    fn names(self) -> Vec<&'static str> {
        match self {
            Tech::Tree => vec!["tree"],
            Tech::Air => vec!["air"],
            Tech::Link => vec!["link"],
            Tech::All => livelearn::TECHS.to_vec(),
        }
    }
}

pub const MAX_SEARCH_SECONDS: u64 = 600;
pub const MAX_IDENTIFY_SECONDS: u64 = 300;

/// Catch Ctrl-C: the first one sets the flag (loxli then sends the stop
/// command), a second one ends loxli at once.
fn on_ctrl_c() -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    let set = flag.clone();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            let _ = ready_tx.send(());
            return;
        };
        rt.block_on(async move {
            let mut ctrl_c = std::pin::pin!(tokio::signal::ctrl_c());
            // the first poll installs the handler
            tokio::select! {
                biased;
                r = &mut ctrl_c => {
                    let _ = ready_tx.send(());
                    if r.is_err() { return; }
                    set.store(true, Ordering::SeqCst);
                }
                _ = async {} => { let _ = ready_tx.send(()); }
            }
            loop {
                ctrl_c.set(tokio::signal::ctrl_c());
                if ctrl_c.as_mut().await.is_err() {
                    return;
                }
                if set.swap(true, Ordering::SeqCst) {
                    std::process::exit(130);
                }
            }
        });
    });
    let _ = ready_rx.recv_timeout(Duration::from_secs(2));
    flag
}

/// The paired devices of the given technologies, with room names.
fn paired_devices(lox: &mut LoxClient, techs: &[&str]) -> Result<Vec<PairedDevice>> {
    let mut out = livelearn::paired(lox, techs)?;
    // names are a nicety: the list stands without the structure file
    if let Ok(st) = lox.get_structure() {
        let rooms = livelearn::room_names(st);
        for d in &mut out {
            d.room_name = d.room.as_ref().and_then(|r| rooms.get(r)).cloned();
        }
    }
    Ok(out)
}

fn print_json(v: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn table(heads: &[&str], rows: &[Vec<String>], header: bool) -> String {
    let mut widths: Vec<usize> = heads.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (w, c) in widths.iter_mut().zip(r) {
            *w = (*w).max(c.chars().count());
        }
    }
    let line = |cells: &[String]| -> String {
        let mut s = String::new();
        for (c, w) in cells.iter().zip(&widths) {
            s.push_str(&format!("{c:<w$}  "));
        }
        s.trim_end().to_string() + "\n"
    };
    let mut out = String::new();
    if header {
        out.push_str(&line(
            &heads.iter().map(|h| h.to_string()).collect::<Vec<_>>(),
        ));
        out.push_str(&format!(
            "{}\n",
            "─".repeat(widths.iter().sum::<usize>() + 2 * (widths.len() - 1))
        ));
    }
    for r in rows {
        out.push_str(&line(r));
    }
    out
}

fn devices_table(devs: &[PairedDevice], header: bool) -> String {
    let dash = |v: &Option<String>| v.clone().unwrap_or_else(|| "—".into());
    let rows: Vec<Vec<String>> = devs
        .iter()
        .map(|d| {
            vec![
                d.tech.clone(),
                d.name.clone(),
                d.kind.clone(),
                d.serial.clone(),
                d.base.clone(),
                dash(&d.room_name.clone().or_else(|| d.room.clone())),
                match d.online {
                    Some(true) => "online".into(),
                    Some(false) => "offline".into(),
                    None => "—".into(),
                },
            ]
        })
        .collect();
    let heads = ["TECH", "NAME", "TYPE", "SERIAL", "BASE", "ROOM", "STATE"];
    format!("{}\n{} devices\n", table(&heads, &rows, header), devs.len())
}

pub fn cmd_ls(ctx: &RunContext, tech: Tech) -> Result<()> {
    let mut lox = Config::load()?.client()?;
    let devs = paired_devices(&mut lox, &tech.names())?;
    if ctx.json {
        return print_json(&devs);
    }
    print!("{}", devices_table(&devs, !ctx.no_header));
    Ok(())
}

fn check_seconds(seconds: u64, max: u64) -> Result<Duration> {
    if seconds == 0 || seconds > max {
        bail!("--seconds must be between 1 and {max}");
    }
    Ok(Duration::from_secs(seconds))
}

/// The bases a search target names: every base of a technology, or one by
/// serial.
fn search_bases(lox: &LoxClient, target: &str) -> Result<Vec<Base>> {
    let offered = livelearn::miniservers(lox)?;
    // the common ones first: a serial is looked up in this order
    let mut techs: Vec<&str> = livelearn::TECHS.to_vec();
    for t in offered.iter().flat_map(|(_, t)| t) {
        if !techs.contains(&t.as_str()) {
            techs.push(t);
        }
    }
    if let Some(t) = techs.iter().find(|t| t.eq_ignore_ascii_case(target)) {
        let b = livelearn::bases(lox, &offered, t)?;
        if b.is_empty() {
            bail!("the Miniserver has no {t} base to search on");
        }
        return Ok(b);
    }
    livelearn::check_serial(target)?;
    let key = livelearn::normalize_serial(target);
    let mut known = Vec::new();
    for t in &techs {
        let of_tech = livelearn::bases(lox, &offered, t)?;
        if let Some(b) = of_tech.iter().find(|b| {
            b.serial.eq_ignore_ascii_case(target) || livelearn::normalize_serial(&b.serial) == key
        }) {
            return Ok(vec![b.clone()]);
        }
        known.extend(
            of_tech
                .iter()
                .filter(|_| matches!(*t, "tree" | "air"))
                .map(Base::label),
        );
    }
    bail!(
        "'{target}' is no search base. Search on a technology ({}) or one of: {}",
        techs
            .iter()
            .filter(|t| offered.iter().any(|(_, o)| o.iter().any(|o| o == *t)))
            .copied()
            .collect::<Vec<_>>()
            .join(", "),
        known.join(", ")
    )
}

/// `81 (place, autoconfig, room)`
fn capabilities(f: &Found) -> String {
    match f.capabilities {
        None => "—".into(),
        Some(0) => "0".into(),
        Some(c) => format!("{c} ({})", f.capability_names.join(", ")),
    }
}

pub fn cmd_search(ctx: &RunContext, target: &str, seconds: u64) -> Result<()> {
    let duration = check_seconds(seconds, MAX_SEARCH_SECONDS)?;
    let lox = Config::load()?.client()?;
    let bases = search_bases(&lox, target)?;

    if ctx.dry_run {
        let mut would_send = Vec::new();
        for b in &bases {
            would_send.push(livelearn::search_cmd(&b.target));
            would_send.push(format!(
                "{} every {} s, {} every {} s, for {} s",
                livelearn::KEEPALIVE_CMD,
                livelearn::KEEPALIVE.as_secs(),
                livelearn::RESULTS,
                livelearn::POLL.as_secs(),
                duration.as_secs()
            ));
            would_send.push(livelearn::STOP.to_string());
        }
        if ctx.json {
            return print_json(&serde_json::json!({ "bases": bases, "would_send": would_send }));
        }
        for c in would_send {
            println!("[dry-run] would send: {c}");
        }
        return Ok(());
    }

    let cancel = on_ctrl_c();
    let mut clock = LiveClock::new(|| cancel.load(Ordering::SeqCst));
    let mut http = LiveHttp(&lox);
    let mut done = Vec::new();
    let header = !ctx.no_header;
    let mut printed_header = false;
    for b in &bases {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        if !ctx.quiet {
            eprintln!(
                "▶ Searching {} {} ({}) for {} s; Ctrl-C ends the search…",
                b.tech,
                b.serial,
                b.name,
                duration.as_secs()
            );
        }
        let s = livelearn::search(&mut http, &mut clock, b, duration, |f: &Found| {
            if ctx.json {
                return;
            }
            if header && !printed_header {
                println!(
                    "{:<26} {:<24} {:<10} CAPABILITIES",
                    "SERIAL", "TYPE", "BASE"
                );
                printed_header = true;
            }
            println!(
                "{:<26} {:<24} {:<10} {}",
                f.serial,
                f.kind,
                f.base.as_deref().unwrap_or(&b.serial),
                capabilities(f)
            );
        })?;
        for w in &s.warnings {
            eprintln!("warning: {w}");
        }
        done.push(s);
    }
    if ctx.json {
        return print_json(&done);
    }
    let total: usize = done.iter().map(|s| s.found.len()).sum();
    if !ctx.quiet {
        let how = if done.iter().any(|s| s.cancelled) {
            "Search cancelled"
        } else {
            "Search done"
        };
        eprintln!("✓ {how}: {total} devices found");
    }
    Ok(())
}

/// The paired device with this serial, from every technology.
fn find_device(lox: &mut LoxClient, serial: &str) -> Result<PairedDevice> {
    let key = livelearn::normalize_serial(serial);
    let devs = paired_devices(lox, &livelearn::TECHS)?;
    devs.into_iter()
        .find(|d| livelearn::normalize_serial(&d.serial) == key)
        .with_context(|| not_paired(serial))
}

fn not_paired(serial: &str) -> String {
    format!("no paired device has the serial {serial}. `loxli hw ls` lists them.")
}

pub fn cmd_identify(ctx: &RunContext, serial: &str, seconds: u64) -> Result<()> {
    let duration = check_seconds(seconds, MAX_IDENTIFY_SECONDS)?;
    livelearn::check_serial(serial)?;
    let mut lox = Config::load()?.client()?;
    let dev = find_device(&mut lox, serial)?;

    if ctx.dry_run {
        let would_send = [
            livelearn::identify_cmd(&dev.base, &dev.serial),
            livelearn::identify_cmd(&dev.base, "0"),
            livelearn::IDENTIFY_STOP.to_string(),
        ];
        if ctx.json {
            return print_json(&serde_json::json!({ "device": dev, "would_send": would_send }));
        }
        for c in would_send {
            println!("[dry-run] would send: {c}");
        }
        return Ok(());
    }

    if !ctx.quiet {
        eprintln!(
            "▶ Identifying {} ({} {}) for {} s; Ctrl-C ends it…",
            dev.name,
            dev.kind,
            dev.serial,
            duration.as_secs()
        );
    }
    let cancel = on_ctrl_c();
    let mut clock = LiveClock::new(|| cancel.load(Ordering::SeqCst));
    let i = livelearn::identify(
        &mut LiveHttp(&lox),
        &mut clock,
        &dev.base,
        &dev.serial,
        duration,
    )?;
    for w in &i.warnings {
        eprintln!("warning: {w}");
    }
    if ctx.json {
        return print_json(&serde_json::json!({ "device": dev, "identify": i }));
    }
    if !ctx.quiet {
        eprintln!("✓ Identify of {} ended", dev.name);
    }
    Ok(())
}

#[derive(clap::Args)]
pub struct PairArgs {
    /// The device's serial, as printed on it or shown by `loxli hw search`
    serial: String,
    /// Where to search: a base's serial, `tree` or `air` (default: every base
    /// that fits the serial)
    #[arg(long)]
    base: Option<String>,
    /// Name (default: the one the device reports)
    #[arg(long)]
    name: Option<String>,
    /// Room, by name or UUID
    #[arg(long)]
    room: Option<String>,
    /// Where in the room it is mounted
    #[arg(long)]
    place: Option<String>,
    /// Description
    #[arg(long)]
    description: Option<String>,
    /// Switchboard, by name; a new name may create one
    #[arg(long)]
    switchboard: Option<String>,
    /// Row in the switchboard (1 to 100)
    #[arg(long, requires = "switchboard", value_parser = clap::value_parser!(u8).range(1..=100))]
    row: Option<u8>,
    /// Column in the switchboard (1 to 100)
    #[arg(long, requires = "switchboard", value_parser = clap::value_parser!(u8).range(1..=100))]
    column: Option<u8>,
    /// Light group, by name or UUID
    #[arg(long)]
    light_group: Option<String>,
    /// Let the Miniserver create its basic program blocks for the device
    #[arg(long)]
    autoconfig: bool,
    /// How long to search each base (1 to 600)
    #[arg(long, default_value_t = 60)]
    seconds: u64,
    /// Skip the confirmation prompt
    #[arg(long, short = 'y')]
    yes: bool,
}

/// `yes`, or somebody to ask. Checked before anything is searched.
fn check_confirmable(ctx: &RunContext, yes: bool) -> Result<()> {
    if yes || ctx.dry_run || crate::commands::access::can_ask(ctx) {
        return Ok(());
    }
    bail!("this change requires --yes: there is no terminal to confirm it on")
}

/// The technology of a serial: an Air device has a MAC of 16 digits.
fn tech_of(serial: &str) -> Result<&'static str> {
    match livelearn::normalize_serial(serial).len() {
        16 => Ok("air"),
        8 => Ok("tree"),
        _ => bail!(
            "'{serial}' is neither a Tree serial (8 hex digits) nor an Air serial (16). \
             `loxli hw search` shows the serials."
        ),
    }
}

/// The bases to pair on. The device list, which has the last word, covers
/// these technologies only.
fn pair_bases(lox: &LoxClient, target: &str) -> Result<Vec<Base>> {
    let bases = search_bases(lox, target)?;
    match bases
        .iter()
        .find(|b| !livelearn::TECHS.contains(&b.tech.as_str()))
    {
        Some(b) => bail!(
            "loxli does not pair {} devices. Use a Tree or Air base, or `link`.",
            b.tech
        ),
        None => Ok(bases),
    }
}

fn check_not_paired(devs: &[PairedDevice], serial: &str) -> Result<()> {
    let key = livelearn::normalize_serial(serial);
    match devs
        .iter()
        .find(|d| livelearn::normalize_serial(&d.serial) == key)
    {
        Some(d) => bail!(
            "{} is already paired as \"{}\" ({}).",
            d.serial,
            d.name,
            d.kind
        ),
        None => Ok(()),
    }
}

/// `place` → `--place`
fn option(setting: &str) -> String {
    format!("--{setting}")
}

/// Asks on the terminal and reports on stderr.
struct Terminal<'a> {
    ctx: &'a RunContext,
    lox: &'a LoxClient,
    change: &'a Change,
    seconds: u64,
    yes: bool,
    answer: Option<Receiver<bool>>,
    /// How many warnings are on the terminal already
    warned: usize,
}

impl pairing::Front for Terminal<'_> {
    fn searching(&mut self, base: &Base) {
        if !self.ctx.quiet {
            eprintln!(
                "▶ Searching {} {} for {} s; Ctrl-C ends the search…",
                base.tech,
                base.label(),
                self.seconds
            );
        }
    }

    fn ask(&mut self, found: &Found, warnings: &[String]) -> Answer {
        if let Some(answer) = &self.answer {
            return match answer.try_recv() {
                Ok(true) => Answer::Yes,
                Err(TryRecvError::Empty) => Answer::Waiting,
                Ok(false) | Err(TryRecvError::Disconnected) => Answer::No,
            };
        }
        if !self.ctx.quiet {
            eprintln!(
                "▶ Found {} ({}) on {}",
                found.serial,
                found.kind,
                found.base.as_deref().unwrap_or("—")
            );
        }
        for w in warnings {
            eprintln!("warning: {w}");
        }
        self.warned = warnings.len();
        if self.yes {
            return Answer::Yes;
        }
        match self.change {
            Change::Create(s) => eprint!("Pair it as {}? [y/N] ", s.summary(Some(found))),
            Change::Replace(old) => eprint!(
                "Put it in the place of \"{}\" ({}, {})? [y/N] ",
                old.name, old.kind, old.serial
            ),
        }
        // the search has to be kept alive while nobody answers
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = std::io::stdin().read_line(&mut line);
            let yes = matches!(line.trim().to_lowercase().as_str(), "y" | "yes");
            let _ = tx.send(read.is_ok() && yes);
        });
        self.answer = Some(rx);
        Answer::Waiting
    }

    fn paired(&mut self) -> Result<Vec<PairedDevice>> {
        livelearn::paired(self.lox, &livelearn::TECHS)
    }

    fn setting(&self, name: &str) -> String {
        option(name)
    }

    fn device_list(&self) -> &'static str {
        "`loxli hw ls`"
    }
}

/// Run a planned change and report it.
fn pair(
    ctx: &RunContext,
    lox: &LoxClient,
    plan: &Plan,
    rooms: &BTreeMap<String, String>,
    yes: bool,
) -> Result<()> {
    if ctx.dry_run {
        let would_send: Vec<String> = plan
            .bases
            .iter()
            .flat_map(|b| pairing::preview(plan.serial, plan.change, b))
            .collect();
        if ctx.json {
            return print_json(
                &serde_json::json!({ "bases": plan.bases, "would_send": would_send }),
            );
        }
        for c in would_send {
            println!("[dry-run] would send: {c}");
        }
        println!(
            "[dry-run] it stops at the first base that finds {}",
            plan.serial
        );
        return Ok(());
    }
    let cancel = on_ctrl_c();
    let mut clock = LiveClock::new(|| cancel.load(Ordering::SeqCst));
    let mut front = Terminal {
        ctx,
        lox,
        change: plan.change,
        seconds: plan.duration.as_secs(),
        yes,
        answer: None,
        warned: 0,
    };
    let mut done = pairing::run(&mut LiveHttp(lox), &mut clock, plan, &mut front)?;
    let room = done.device.room.as_ref();
    done.device.room_name = room.and_then(|r| rooms.get(r)).cloned();
    for w in done.warnings.iter().skip(front.warned) {
        eprintln!("warning: {w}");
    }
    if ctx.json {
        return print_json(&done);
    }
    let d = &done.device;
    println!(
        "✓  {} ({}) → {} \"{}\" on {}",
        d.serial,
        d.kind,
        if done.replaced.is_some() {
            "took the place of"
        } else {
            "paired as"
        },
        d.name,
        d.base
    );
    println!("   {}", done.next);
    Ok(())
}

pub fn cmd_pair(ctx: &RunContext, args: PairArgs) -> Result<()> {
    let duration = check_seconds(args.seconds, MAX_SEARCH_SECONDS)?;
    livelearn::check_serial(&args.serial)?;
    let mut settings = Settings {
        name: args.name,
        room: None,
        place: args.place,
        description: args.description,
        switchboard: args.switchboard,
        row: args.row,
        column: args.column,
        light_group: None,
        autoconfig: args.autoconfig,
    };
    settings.check_texts(option)?;
    let target = match &args.base {
        Some(b) => b.as_str(),
        None => tech_of(&args.serial)?,
    };
    check_confirmable(ctx, args.yes)?;

    let mut lox = Config::load()?.client()?;
    let (rooms, firmware) = match lox.get_structure() {
        Ok(st) => (livelearn::room_names(st), pairing::firmware(st)),
        Err(e) if args.room.is_some() => return Err(e).context("Cannot look up the room"),
        Err(_) => Default::default(),
    };
    if let Some(room) = &args.room {
        let known: Vec<(String, String)> =
            rooms.iter().map(|(u, n)| (u.clone(), n.clone())).collect();
        // the structure file leaves out rooms the user has no control in
        settings.room = Some(match pairing::pick("room", room, &known) {
            Err(_) if loxone_client::client::is_uuid(room) && !room.contains('/') => {
                (room.clone(), room.clone())
            }
            picked => picked?,
        });
    }
    check_not_paired(&livelearn::paired(&lox, &livelearn::TECHS)?, &args.serial)?;
    let bases = pair_bases(&lox, target)?;
    if let Some(group) = &args.light_group {
        let known = pairing::options(&mut LiveHttp(&lox), "lightgroup")?;
        settings.light_group = Some(pairing::pick("light group", group, &known)?);
    }
    let plan = Plan {
        serial: &args.serial,
        change: &Change::Create(settings),
        bases: &bases,
        duration,
        firmware,
    };
    pair(ctx, &lox, &plan, &rooms, args.yes)
}

pub fn cmd_replace(
    ctx: &RunContext,
    old: &str,
    new: &str,
    base: Option<&str>,
    seconds: u64,
    yes: bool,
) -> Result<()> {
    let duration = check_seconds(seconds, MAX_SEARCH_SECONDS)?;
    // a 1-Wire number is often written with dots
    let (old, new) = (&*old.replace('.', ""), &*new.replace('.', ""));
    livelearn::check_serial(old)?;
    livelearn::check_serial(new)?;
    check_confirmable(ctx, yes)?;

    let cfg = Config::load()?;
    let mut lox = cfg.client()?;
    let rooms = lox
        .get_structure()
        .map(livelearn::room_names)
        .unwrap_or_default();
    let devs = livelearn::paired(&lox, &livelearn::TECHS)?;
    let key = livelearn::normalize_serial(old);
    let found = (devs.iter()).find(|d| livelearn::normalize_serial(&d.serial) == key);
    let Some(old) = found.cloned() else {
        let doc = (crate::snapshot::current(&cfg).ok())
            .and_then(|snap| LoxoneDoc::parse(&snap.bytes).ok());
        let how = doc.and_then(|doc| by_number(&doc, old, new));
        return Err(how.unwrap_or_else(|| anyhow!(not_paired(old))));
    };
    check_not_paired(&devs, new)?;
    loxone_client::client::validate_uuid(&old.uuid)
        .with_context(|| format!("the Miniserver lists {} without a UUID", old.serial))?;
    let bases = pair_bases(&lox, base.unwrap_or(&old.base))?;
    let plan = Plan {
        serial: new,
        change: &Change::Replace(old),
        bases: &bases,
        duration,
        firmware: None,
    };
    pair(ctx, &lox, &plan, &rooms, yes)
}

/// How to replace a device that no search finds: its number stands in the
/// program. `None` when the program has no such device with the number `old`.
fn by_number(doc: &LoxoneDoc, old: &str, new: &str) -> Option<anyhow::Error> {
    let key = livelearn::normalize_serial(old);
    let device = (hardware::program_devices(doc).into_iter())
        .find(|d| d.serial.as_ref() == Some(&key) && !device_numbers(&d.block_type).is_empty())?;
    let typ = &device.block_type;
    let setting = *device_numbers(typ).first()?;
    let number = match device_number(setting, new) {
        Ok(n) => n,
        Err(why) => return Some(anyhow!("the new number {why}")),
    };
    let slug = loxone_config::logic::slugify(&device.title);
    let mut lines = format!(
        "\"{}\" is not paired with a search. Its number is part of the program. Write the new \
         one into your project and run `loxli config push`:\n\n\
         extern {slug} = {typ}(uuid: \"{}\")\n\
         {slug}.{setting} = \"{number}\"\n",
        device.title, device.uuid
    );
    if typ == "NetworkDevice" {
        lines += &format!("{slug}.Addr = \"...\"  # only if its address changed too\n");
    }
    lines += &format!(
        "\nIf the project has the device already, use its name there. If it declares the device, \
         `{setting}:` goes into the declaration."
    );
    Some(anyhow!(lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::livelearn::tests::{AIR_DEVS, TREE_DEVS};

    #[test]
    fn the_device_table_shows_room_names_and_state() {
        let mut devs = livelearn::parse_devices(&serde_json::from_str(TREE_DEVS).unwrap(), "tree");
        devs.extend(livelearn::parse_devices(
            &serde_json::from_str(AIR_DEVS).unwrap(),
            "air",
        ));
        devs[0].room_name = Some("Kitchen".into());
        let t = devices_table(&devs, true);
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines[0].starts_with("TECH"), "{t}");
        assert!(
            lines[2].contains("Kitchen") && lines[2].ends_with("online"),
            "{t}"
        );
        assert!(lines[4].ends_with("offline"), "{t}");
        assert!(t.contains("50:4F:94:FF:FE:00:00:01  0C000A01"), "{t}");
        assert!(t.ends_with("\n5 devices\n"), "{t}");
        assert!(!devices_table(&devs, false).starts_with("TECH"));
    }

    #[test]
    fn the_serial_tells_tree_from_air() {
        assert_eq!(tech_of("B0000009").unwrap(), "tree");
        assert_eq!(tech_of("50:4F:94:FF:FE:00:00:09").unwrap(), "air");
        assert!(tech_of("504F94000001").is_err());
    }

    #[test]
    fn capabilities_show_their_names() {
        let f = |c: &str| {
            let r = format!(r#"[{{"serialNr":"B0000009","type":"x"{c}}}]"#);
            capabilities(&livelearn::parse_results(&r).unwrap()[0])
        };
        assert_eq!(f(r#","capabilities":81"#), "81 (place, autoconfig, room)");
        assert_eq!(f(r#","capabilities":0"#), "0");
        assert_eq!(f(""), "—");
    }

    #[test]
    fn a_device_without_a_search_is_replaced_in_the_project() {
        let doc = LoxoneDoc::parse(
            r#"<ControlList><C Type="Document" U="d">
<C Type="NetworkDevice" U="u1" Title="Haustür" MAC="504F94000001" Addr="door:7091"/>
<C Type="Lox1wireDevice" U="u2" Title="Pool" ROMID="28AABBCCDDEE0167"/>
<C Type="TreeDevice" U="u3" Title="Touch" Serial="B0000001"/>
</C></ControlList>"#
                .as_bytes(),
        )
        .unwrap();
        let said = |old: &str, new: &str| by_number(&doc, old, new).map(|e| e.to_string());
        let door = said("50:4F:94:00:00:01", "50:4f:94:00:00:09").unwrap();
        for line in [
            "extern haustuer = NetworkDevice(uuid: \"u1\")\n",
            "haustuer.MAC = \"504F94000009\"\n",
            "haustuer.Addr",
        ] {
            assert!(door.contains(line), "{door}");
        }
        let pool = said("28AABBCCDDEE0167", "2802000000000070").unwrap();
        assert!(pool.contains("pool.ROMID = \"2802000000000070\""), "{pool}");
        assert!(!pool.contains("Addr"), "{pool}");
        let wrong = said("28AABBCCDDEE0167", "2802000000000071").unwrap();
        assert!(wrong.contains("wrong digit"), "{wrong}");
        // a search finds these
        assert!(said("B0000001", "B0000009").is_none());
        assert!(said("28000000000000FF", "2802000000000070").is_none());
    }

    #[test]
    fn seconds_are_bounded() {
        assert!(check_seconds(0, 600).is_err());
        assert!(check_seconds(601, 600).is_err());
        assert_eq!(check_seconds(60, 600).unwrap(), Duration::from_secs(60));
    }
}
