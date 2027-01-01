//! `loxli hw tree`: all the hardware of the house (see [`crate::hardware_tree`]).

use anyhow::{Context, Result};
use loxone_config::LoxoneDoc;
use std::fmt::Write;

use crate::commands::RunContext;
use crate::commands::config_insight::{ConfigSource, load};
use crate::config::Config;
use crate::hardware::{self, HwStatus, LiveDevice, ProgramDevice};
use crate::hardware_tree::{self, By, Filter, Function, Level, Node, Row};
use crate::logic::BlockRef;
use crate::reach::Names;

#[derive(clap::Args, Debug)]
pub struct TreeArgs {
    /// Only what matches all these words: a name, room, type, serial or function
    words: Vec<String>,
    /// How to group the devices
    #[arg(long, value_enum, default_value = "connection")]
    by: By,
    /// Only inputs and outputs of this kind (repeatable)
    #[arg(long, value_enum, value_name = "KIND")]
    kind: Vec<Function>,
    /// Only inputs and outputs that nothing is wired to
    #[arg(long)]
    unused: bool,
    /// Only devices with a problem
    #[arg(long)]
    problems: bool,
    /// Only devices with an older firmware than others of their model
    #[arg(long)]
    older_firmware: bool,
    /// Show the inputs and outputs of every device
    #[arg(long)]
    io: bool,
    /// Also what devices tell about themselves: online, temperature
    #[arg(long)]
    all: bool,
    #[command(flatten)]
    src: ConfigSource,
}

pub fn cmd_tree(ctx: &RunContext, args: TreeArgs) -> Result<()> {
    let (snap, _) = load(&args.src)?;
    let doc = LoxoneDoc::parse(&snap.bytes)
        .with_context(|| format!("Cannot read the program file {}", snap.label))?;
    let live = match ask_miniserver() {
        Ok(l) => Some(l),
        Err(e) if args.problems || args.older_firmware => {
            return Err(e.context("Cannot tell the status of the devices"));
        }
        Err(e) => {
            eprintln!("The Miniserver did not answer, so the status is missing: {e:#}");
            None
        }
    };
    let live = live.filter(|(devices, _)| {
        let same = same_house(devices, &hardware::program_devices(&doc));
        if !same {
            eprintln!("This is the program of another Miniserver, so the status is missing");
        }
        same
    });
    if live.is_none() && (args.problems || args.older_firmware) {
        anyhow::bail!("Cannot tell the status of the devices of another Miniserver");
    }
    let (devices, names) = live.unzip();
    let mut tree = hardware_tree::tree(&doc, devices.as_deref(), &names.unwrap_or_default())?;
    if !args.all {
        tree = hardware_tree::without_system(tree);
    }
    let filter = Filter {
        words: args.words,
        functions: args.kind,
        problems: args.problems,
        unused: args.unused,
        older_firmware: args.older_firmware,
    };
    let tree = filter.apply(hardware_tree::grouped(tree, args.by));
    let totals = hardware_tree::totals(&tree);
    if ctx.json {
        let v = serde_json::json!({"config": snap.label, "by": args.by, "tree": tree, "totals": totals});
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else if ctx.csv {
        print!("{}", csv(&hardware_tree::rows(tree), !ctx.no_header));
    } else {
        // what was asked for is there to be seen
        let io = args.io || args.all || filter.by_port() || !filter.words.is_empty();
        print!("{}", text(&tree, io));
        let devices = if totals.devices == 1 {
            "device"
        } else {
            "devices"
        };
        let mut end = format!("{} {devices}", totals.devices);
        if totals.problems > 0 {
            let _ = write!(end, ", {} with problems", totals.problems);
        }
        let ports: usize = totals.ports.values().sum();
        let _ = write!(
            end,
            ", {ports} inputs and outputs, {} unused",
            totals.unused
        );
        println!("\n{end}");
    }
    Ok(())
}

/// Whether the program is the one of this Miniserver, as far as the serials tell.
fn same_house(live: &[LiveDevice], program: &[ProgramDevice]) -> bool {
    let here = live.iter().find(|d| d.tag == "Miniserver");
    let there: Vec<&String> = (program.iter())
        .filter(|d| d.block_type == "LoxLIVE")
        .filter_map(|d| d.serial.as_ref())
        .collect();
    here.is_none_or(|h| there.is_empty() || there.contains(&&h.serial))
}

/// The devices it reports, and the controls of its app.
fn ask_miniserver() -> Result<(Vec<LiveDevice>, Names)> {
    let mut lox = Config::load()?.client()?;
    let live = hardware::read_live(&lox)?;
    let controls = lox.get_structure()?["controls"].as_object();
    let names = (controls.into_iter().flatten())
        .filter_map(|(u, c)| Some((u.clone(), c["name"].as_str()?.to_string())))
        .collect();
    Ok((live, names))
}

fn text(tree: &[Node], io: bool) -> String {
    let mut out = String::new();
    for n in tree {
        out.push_str(&line(n, io, None));
        out.push('\n');
        below(n, io, "", &mut out);
    }
    out
}

fn below(n: &Node, io: bool, indent: &str, out: &mut String) {
    let shown: Vec<&Node> = (n.children.iter())
        .filter(|c| io || c.level != Level::Port)
        .collect();
    for (i, c) in shown.iter().enumerate() {
        let last = i + 1 == shown.len();
        let (branch, next) = if last {
            ("└─ ", "   ")
        } else {
            ("├─ ", "│  ")
        };
        let _ = writeln!(out, "{indent}{branch}{}", line(c, io, n.room.as_deref()));
        below(c, io, &format!("{indent}{next}"), out);
    }
}

/// `around` is the room of the device, which its inputs and outputs need not
/// repeat.
fn line(n: &Node, io: bool, around: Option<&str>) -> String {
    let mut s = n.title.clone();
    if n.level == Level::Group {
        if let Some(c) = counts(n).filter(|_| !io) {
            let _ = write!(s, "  ({c})");
        }
        return s;
    }
    let mut facts: Vec<String> = Vec::new();
    if n.level == Level::Device {
        let kind = n.kind.clone().filter(|k| *k != n.title);
        facts.extend(kind);
        facts.extend(n.room.clone());
        if !io {
            facts.extend(counts(n));
        }
        if let Some(s) = n.status.filter(|s| *s != HwStatus::Ok) {
            facts.push(s.label().to_uppercase());
        }
        if n.older_firmware {
            let firmware = n.firmware.as_deref().unwrap_or_default();
            facts.push(format!("older firmware {firmware}"));
        }
    } else {
        facts.extend(n.room.clone().filter(|r| Some(r.as_str()) != around));
    }
    if !facts.is_empty() {
        let _ = write!(s, "  ({})", facts.join(", "));
    }
    if n.unused {
        s.push_str("  unused");
    } else if !n.uses.is_empty() {
        let arrow = if n.output { "←" } else { "→" };
        let _ = write!(s, "  {arrow} {}", uses(&n.uses));
    } else if n.in_app {
        s.push_str("  in the app");
    }
    s
}

/// `2 relays, 6 keys, 6 inputs`
fn counts(n: &Node) -> Option<String> {
    let mut by = std::collections::BTreeMap::<(u8, &str, &str), usize>::new();
    for p in n
        .children
        .iter()
        .filter(|c| c.level == Level::Port && !c.system)
    {
        let words = match p.function {
            Some(Function::Relay) => (0, "relay", "relays"),
            Some(Function::Light) => (1, "light output", "light outputs"),
            Some(Function::Key) if !p.output => (2, "key", "keys"),
            _ if p.output => (4, "output", "outputs"),
            _ => (3, "input", "inputs"),
        };
        *by.entry(words).or_default() += 1;
    }
    let parts: Vec<String> = (by.into_iter())
        .map(|((_, one, many), n)| format!("{n} {}", if n == 1 { one } else { many }))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The first few by name, each once.
fn uses(all: &[BlockRef]) -> String {
    const MOST: usize = 3;
    let mut names: Vec<&str> = Vec::new();
    for b in all {
        if !names.contains(&b.title.as_str()) {
            names.push(&b.title);
        }
    }
    let more = names.len().saturating_sub(MOST);
    names.truncate(MOST);
    let mut s = names.join(", ");
    if more > 0 {
        let _ = write!(s, " and {more} more");
    }
    s
}

fn csv(rows: &[Row], header: bool) -> String {
    fn field(s: &str) -> String {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    }
    let mut out = String::new();
    if header {
        out.push_str("device,model,through,port,connector,function,room,status,serial,firmware,unused,used_by,uuid\n");
    }
    for r in rows {
        let used: Vec<&str> = r.uses.iter().map(|b| b.title.as_str()).collect();
        let used = used.join("; ");
        let opt = |v: &Option<String>| v.clone().unwrap_or_default();
        let fields = [
            r.device.clone(),
            r.model.clone(),
            opt(&r.through),
            opt(&r.port),
            opt(&r.connector),
            r.function
                .map(|f| f.label().to_string())
                .unwrap_or_default(),
            opt(&r.room),
            r.status.map(|s| s.key().to_string()).unwrap_or_default(),
            opt(&r.serial),
            opt(&r.firmware),
            r.unused.to_string(),
            used,
            opt(&r.uuid),
        ];
        out.push_str(&fields.map(|f| field(&f)).join(","));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware_tree::tests::house;

    #[test]
    fn the_tree_counts_what_it_does_not_show() {
        let tree = hardware_tree::without_system(house());
        let short = text(&tree, false);
        assert!(short.contains("├─ Digital outputs  (1 relay)"), "{short}");
        assert!(
            short.contains("Nano A  (Nano IO Air, Kitchen, 2 relays, 1 key, 1 input, OFFLINE"),
            "{short}"
        );
        assert!(!short.contains("Relay 1"));
        let long = text(&tree, true);
        assert!(long.contains("Relay 1  ← Open"), "{long}");
        assert!(long.contains("Relay 2  unused"), "{long}");
        assert!(!long.contains("Online Nano"));
    }

    #[test]
    fn knows_the_program_of_another_house() {
        let doc = LoxoneDoc::parse(hardware_tree::tests::PROGRAM.as_bytes()).unwrap();
        let program = hardware::program_devices(&doc);
        let live = |mac: &str| {
            hardware::parse_status(&format!("<Status><Miniserver MAC=\"{mac}\"/></Status>"))
        };
        assert!(same_house(&live("504F94000001"), &program));
        assert!(!same_house(&live("504F94000002"), &program));
        assert!(same_house(&live("504F94000002"), &[]));
    }

    #[test]
    fn csv_has_a_line_for_each_input_and_output() {
        let filter = Filter {
            words: vec!["relay".into(), "kitchen".into()],
            ..Filter::default()
        };
        let rows = hardware_tree::rows(filter.apply(house()));
        let out = csv(&rows, true);
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines[0].starts_with("device,model,through,port,"));
        assert!(
            lines.iter().any(|l| l.starts_with(
                "Nano A,Nano IO Air,Tree › Bridge,Relay 1,AQ1,Relays,Kitchen,offline,"
            )),
            "{out}"
        );
        assert!(!csv(&rows, false).contains("device,model"));
    }
}
