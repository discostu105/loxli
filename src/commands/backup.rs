//! `loxli backup`: a full, read-only backup of a Miniserver's files.

use super::RunContext;
use super::system::mac_serial;
use crate::backup::{self, About, Archive, Created, FileRecord, LeftOut, Plan, Selection};
use crate::config::Config;
use crate::gitops;
use crate::util::clean;
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local};
use clap::Subcommand;
use loxone_client::ftp::FileSession;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{IsTerminal, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Subcommand)]
pub(crate) enum BackupCmd {
    /// Download the Miniserver's files into one ZIP
    ///
    /// Reads over FTP, one file after the other, and changes nothing on the
    /// Miniserver. Needs an administrator. Temporary files and large parts of
    /// the firmware, such as the web interface, stay out unless --all is given.
    /// The ZIP holds password hashes, tokens and keys.
    /// --dry-run shows what would be read, and how much.
    Create {
        /// The file to write, or a directory for it [default: miniserver-<serial>-<time>.zip in the current directory]
        #[arg(long, value_name = "PATH")]
        save_as: Option<PathBuf>,
        /// Read every file, also temporary files and parts of the firmware
        #[arg(long)]
        all: bool,
        /// Leave out this file or directory of the Miniserver, e.g. /log (repeatable)
        #[arg(long, value_name = "PATH")]
        exclude: Vec<String>,
    },
    /// Check a backup: every file is intact, the program opens (exit 1 if not)
    Verify {
        /// The backup ZIP
        file: PathBuf,
    },
    /// List the directories in a backup, or the files under a path
    #[command(alias = "list")]
    Ls {
        /// The backup ZIP
        file: PathBuf,
        /// A file or directory of the Miniserver, e.g. /prog
        path: Option<String>,
    },
    /// Extract a backup, or the files under a path
    Extract {
        /// The backup ZIP
        file: PathBuf,
        /// A file or directory of the Miniserver, e.g. /prog [default: everything]
        path: Option<String>,
        /// The directory to extract to [default: the name of the ZIP, in the current directory]
        #[arg(long, value_name = "DIR")]
        to: Option<PathBuf>,
    },
}

const SECRETS: &str = "It holds password hashes, tokens and keys. Keep it as safe as a password.";

const NOT_WRITTEN: &str = "No backup was written";

pub fn cmd_backup(ctx: &RunContext, action: BackupCmd) -> Result<()> {
    let ok = match action {
        BackupCmd::Create {
            save_as,
            all,
            exclude,
        } => cmd_create(ctx, save_as, &Selection::new(all, &exclude)?)?,
        BackupCmd::Verify { file } => cmd_verify(ctx, &file)?,
        BackupCmd::Ls { file, path } => {
            cmd_ls(ctx, &file, path.as_deref())?;
            true
        }
        BackupCmd::Extract { file, path, to } => cmd_extract(ctx, &file, path.as_deref(), to)?,
    };
    if !ok {
        std::process::exit(1);
    }
    Ok(())
}

fn cmd_create(ctx: &RunContext, save_as: Option<PathBuf>, selection: &Selection) -> Result<bool> {
    let cfg = Config::load()?;
    let about = about(&cfg);
    let target = target_file(save_as, &default_name(&cfg, &about))?;
    backup::refuse_existing(&target)?;

    let mut line = StatusLine::new(ctx);
    let mut session = FileSession::open(&cfg.connection())?;
    let plan = backup::plan(&mut session, selection, &mut |dirs| {
        line.show(|| format!("Reading directories: {dirs}"));
    })
    .context(NOT_WRITTEN)?;
    line.clear();
    for path in &plan.unused_exclude {
        eprintln!("⚠  --exclude {path} matches nothing on the Miniserver.");
    }
    if ctx.dry_run {
        session.close();
        print!("{}", dry_run_output(ctx, &plan, &target)?);
        return Ok(true);
    }

    let (files, bytes) = (plan.files.len(), plan.bytes());
    let created = backup::create(&mut session, plan, &about, &target, &mut |p| {
        line.show(|| {
            let dir = p.path[1..].split('/').next().unwrap_or_default();
            format!(
                "{}/{files} files, {} of {}, /{}",
                p.files,
                size_text(p.bytes),
                size_text(bytes),
                clean(dir)
            )
        });
    })
    .context(NOT_WRITTEN)?;
    line.clear();
    session.close();

    let target = std::path::absolute(&target).unwrap_or(target);
    if ctx.json {
        println!("{}", pretty(&created_json(&created, &target))?);
    } else if !ctx.quiet {
        print!("{}", created_text(&created, &target));
    }
    // Shown with --quiet too: a cron job has nothing else to go by.
    eprint!("{}", findings(&created.verification));
    if !created.verification.ok() {
        eprintln!(
            "The backup is not complete. What it has is in {}.",
            target.display()
        );
    }
    Ok(created.verification.ok())
}

/// When, which Miniserver and which firmware. A backup is worth more than
/// this, so a Miniserver that does not say goes on as unknown.
fn about(cfg: &Config) -> About {
    let known = |value: String| Some(value.trim().to_string()).filter(|v| !v.is_empty());
    let mut about = About {
        created: Local::now(),
        serial: known(cfg.serial.clone()),
        firmware: None,
    };
    let read = cfg.client().and_then(|lox| {
        about.firmware = known(lox.value("/jdev/cfg/version")?);
        if about.serial.is_none() {
            about.serial = mac_serial(&lox.value("/jdev/cfg/mac")?);
        }
        Ok(())
    });
    if let Err(e) = read {
        eprintln!("⚠  The backup will not name the Miniserver's firmware or serial number: {e:#}");
    }
    about
}

/// `miniserver-<serial or host>-<time>.zip`
fn default_name(cfg: &Config, about: &About) -> String {
    let id = match &about.serial {
        Some(serial) => serial.clone(),
        None => gitops::ms_dir(cfg),
    };
    let id: String = id
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '.' => c,
            _ => '-',
        })
        .collect();
    format!(
        "miniserver-{id}-{}.zip",
        about.created.format("%Y%m%d-%H%M%S")
    )
}

/// Where `--save-as` puts the backup. In a directory it gets its default name.
/// An error when the directory is missing: writing starts only after the
/// download.
fn target_file(save_as: Option<PathBuf>, default_name: &str) -> Result<PathBuf> {
    let file = match save_as {
        None => return Ok(default_name.into()),
        Some(dir) if dir.is_dir() => return Ok(dir.join(default_name)),
        Some(file) => file,
    };
    let names_directory = file.to_string_lossy().ends_with(std::path::is_separator);
    let directory = match file.parent() {
        _ if names_directory => file.as_path(),
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => return Ok(file),
    };
    if !directory.is_dir() {
        bail!(
            "There is no directory {}. Create it first.",
            directory.display()
        );
    }
    Ok(file)
}

fn dry_run_output(ctx: &RunContext, plan: &Plan, target: &Path) -> Result<String> {
    let files = || plan.files.iter().map(|f| (f.path.as_str(), f.size));
    if ctx.json {
        let files: Vec<Value> = files()
            .map(|(path, size)| json!({ "path": path, "size": size }))
            .collect();
        return pretty(&json!({
            "ok": true,
            "dry_run": true,
            "save_as": target,
            "content_bytes": plan.bytes(),
            "files": files,
            "left_out": plan.left_out,
        }))
        .map(|text| text + "\n");
    }
    if ctx.csv {
        return Ok(files_csv(
            files().map(|(p, s)| (p, s, None)),
            !ctx.no_header,
        ));
    }
    let mut out = directories_table(files(), !ctx.no_header);
    out.push_str(&left_out_text(&plan.left_out));
    let _ = writeln!(
        out,
        "Would write {}. Nothing was downloaded.",
        target.display()
    );
    Ok(out)
}

fn created_json(created: &Created, target: &Path) -> Value {
    let manifest = &created.manifest;
    let changed: Vec<_> = manifest
        .files
        .iter()
        .filter(|f| f.changed)
        .map(|f| &f.path)
        .collect();
    let v = &created.verification;
    json!({
        "ok": v.ok(),
        "saved_as": target,
        "bytes": created.bytes,
        "created": manifest.created,
        "serial": manifest.serial,
        "firmware": manifest.firmware,
        "files": manifest.files.len(),
        "content_bytes": v.bytes,
        "program": v.program,
        "changed": changed,
        "unreadable": manifest.unreadable,
        "left_out": manifest.left_out,
        "problems": v.problems().collect::<Vec<_>>(),
        "notes": v.notes,
        "holds_secrets": true,
    })
}

fn created_text(created: &Created, target: &Path) -> String {
    let mut out = format!(
        "✓  Saved {} files ({}) to {} ({})\n",
        created.manifest.files.len(),
        size_text(created.verification.bytes),
        target.display(),
        size_text(created.bytes)
    );
    out.push_str(&left_out_text(&created.manifest.left_out));
    let _ = writeln!(out, "{SECRETS}");
    out
}

fn cmd_verify(ctx: &RunContext, file: &Path) -> Result<bool> {
    let mut archive = Archive::open(file)?;
    let v = archive.verify();
    let manifest = &archive.manifest;
    if ctx.json {
        let report = json!({
            "ok": v.ok(),
            "file": file,
            "created": manifest.created,
            "serial": manifest.serial,
            "firmware": manifest.firmware,
            "loxli": manifest.loxli,
            "files": v.files,
            "content_bytes": v.bytes,
            "program": v.program,
            "problems": v.problems().collect::<Vec<_>>(),
            "notes": v.notes,
        });
        println!("{}", pretty(&report)?);
        return Ok(v.ok());
    }
    eprint!("{}", findings(&v));
    if !v.ok() {
        eprintln!("{} is not a complete backup.", file.display());
    } else if !ctx.quiet {
        println!(
            "✓  {} files ({}) are intact, and the program {} opens",
            v.files,
            size_text(v.bytes),
            clean(v.program.as_deref().unwrap_or_default()),
        );
        println!("{}", origin(manifest));
    }
    Ok(v.ok())
}

/// The problems and notes of a check, a line each.
fn findings(v: &backup::Verification) -> String {
    let mut out = String::new();
    for problem in v.problems() {
        let _ = writeln!(out, "✗  {problem}");
    }
    for note in &v.notes {
        let _ = writeln!(out, "⚠  {note}");
    }
    out
}

/// `Miniserver 504F94AABBCC, firmware 17.3.12.11, 2026-12-21 02:03`
fn origin(manifest: &backup::Manifest) -> String {
    let created = DateTime::parse_from_rfc3339(&manifest.created).map_or_else(
        |_| manifest.created.clone(),
        |t| t.format("%Y-%m-%d %H:%M").to_string(),
    );
    clean(&format!(
        "Miniserver {}, firmware {}, {created}",
        manifest.serial.as_deref().unwrap_or("unknown"),
        manifest.firmware.as_deref().unwrap_or("unknown"),
    ))
}

fn cmd_ls(ctx: &RunContext, file: &Path, path: Option<&str>) -> Result<()> {
    let archive = Archive::open(file)?;
    let files = archive.select(path)?;
    let manifest = &archive.manifest;
    if ctx.json {
        let listing = json!({
            "created": manifest.created,
            "serial": manifest.serial,
            "firmware": manifest.firmware,
            "loxli": manifest.loxli,
            "files": files,
            "unreadable": manifest.unreadable,
            "left_out": manifest.left_out,
            "empty_directories": manifest.empty_directories,
        });
        println!("{}", pretty(&listing)?);
    } else if ctx.csv {
        let rows = files
            .iter()
            .map(|f| (f.path.as_str(), f.size, Some(f.sha256.as_str())));
        print!("{}", files_csv(rows, !ctx.no_header));
    } else if path.is_some() {
        print!("{}", files_table(&files, !ctx.no_header));
    } else {
        let sizes = files.iter().map(|f| (f.path.as_str(), f.size));
        print!("{}", directories_table(sizes, !ctx.no_header));
        print!("{}", left_out_text(&manifest.left_out));
        println!("{}", origin(manifest));
    }
    Ok(())
}

fn cmd_extract(
    ctx: &RunContext,
    file: &Path,
    path: Option<&str>,
    to: Option<PathBuf>,
) -> Result<bool> {
    let mut archive = Archive::open(file)?;
    let to = to.unwrap_or_else(|| backup::default_directory(file));
    let to = std::path::absolute(&to).unwrap_or(to);
    let targets = archive.targets(path, &to)?;
    if ctx.dry_run {
        let bytes = targets.iter().map(|t| t.size()).sum();
        if ctx.json {
            let files: Vec<Value> = targets
                .iter()
                .map(|t| json!({ "path": t.path(), "size": t.size(), "save_as": t.to }))
                .collect();
            println!(
                "{}",
                pretty(&json!({ "ok": true, "dry_run": true, "directory": to, "files": files }))?
            );
        } else {
            println!(
                "Would extract {} files ({}) to {}",
                targets.len(),
                size_text(bytes),
                to.display()
            );
        }
        return Ok(true);
    }
    let done = archive.extract(&targets)?;
    let ok = done.damaged.is_empty();
    if ctx.json {
        let report = json!({
            "ok": ok,
            "directory": to,
            "files": done.files,
            "content_bytes": done.bytes,
            "damaged": done.damaged,
        });
        println!("{}", pretty(&report)?);
    } else {
        for damage in &done.damaged {
            eprintln!("✗  {damage} and was not extracted");
        }
        if !ctx.quiet {
            println!(
                "{}  Extracted {} files ({}) to {}",
                if ok { "✓" } else { "▶" },
                done.files,
                size_text(done.bytes),
                to.display()
            );
        }
    }
    Ok(ok)
}

fn pretty(value: &Value) -> Result<String> {
    Ok(serde_json::to_string_pretty(value)?)
}

/// `512 B`, `1.5 KB`, `43.1 MB`
fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KB", b / 1024.0),
        _ => format!("{:.1} MB", b / 1_048_576.0),
    }
}

/// One row per directory that holds files, with a total.
fn directories_table<'a>(files: impl Iterator<Item = (&'a str, u64)>, header: bool) -> String {
    let mut dirs: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for (path, size) in files {
        let dir = match path.rsplit_once('/') {
            Some((dir, _)) if !dir.is_empty() => dir,
            _ => "/",
        };
        let sum = dirs.entry(dir).or_default();
        sum.0 += 1;
        sum.1 += size;
    }
    let mut out = String::new();
    if header {
        let _ = writeln!(out, "{:>7} {:>10}  DIRECTORY", "FILES", "SIZE");
        let _ = writeln!(out, "{}", "─".repeat(48));
    }
    for (dir, (count, size)) in &dirs {
        let _ = writeln!(out, "{count:>7} {:>10}  {}", size_text(*size), clean(dir));
    }
    let count: usize = dirs.values().map(|d| d.0).sum();
    let size = dirs.values().map(|d| d.1).sum();
    let _ = writeln!(out, "\n{count} files, {}", size_text(size));
    out
}

fn files_table(files: &[&FileRecord], header: bool) -> String {
    let mut out = String::new();
    if header {
        let _ = writeln!(out, "{:>10}  FILE", "SIZE");
        let _ = writeln!(out, "{}", "─".repeat(48));
    }
    for file in files {
        let _ = writeln!(out, "{:>10}  {}", size_text(file.size), clean(&file.path));
    }
    let size = files.iter().map(|f| f.size).sum();
    let _ = writeln!(out, "\n{} files, {}", files.len(), size_text(size));
    out
}

fn files_csv<'a>(
    files: impl Iterator<Item = (&'a str, u64, Option<&'a str>)>,
    header: bool,
) -> String {
    let mut out = String::new();
    if header {
        out.push_str("path,size,sha256\n");
    }
    for (path, size, sha256) in files {
        let _ = writeln!(
            out,
            "\"{}\",{size},{}",
            clean(path).replace('"', "\"\""),
            sha256.unwrap_or_default()
        );
    }
    out
}

/// `Left out (part of the firmware): /update, /web`, a line per reason. The
/// language archives are one item.
fn left_out_text(left_out: &[LeftOut]) -> String {
    let mut by_reason: Vec<(&str, Vec<String>)> = Vec::new();
    for l in left_out {
        let item = if backup::is_language_archive(&l.path) {
            "/sys/sys_*.zip".into()
        } else {
            clean(&l.path)
        };
        let reason = l.reason.text();
        match by_reason.iter_mut().find(|(known, _)| *known == reason) {
            Some((_, items)) if items.contains(&item) => {}
            Some((_, items)) => items.push(item),
            None => by_reason.push((reason, vec![item])),
        }
    }
    by_reason
        .iter()
        .map(|(reason, items)| format!("Left out ({reason}): {}\n", items.join(", ")))
        .collect()
}

/// A line on the terminal that is written over again. Nothing when stderr is
/// not a terminal, or with --quiet.
struct StatusLine {
    on: bool,
    shown: Option<Instant>,
}

impl StatusLine {
    fn new(ctx: &RunContext) -> Self {
        StatusLine {
            on: !ctx.quiet && std::io::stderr().is_terminal(),
            shown: None,
        }
    }

    fn show(&mut self, text: impl FnOnce() -> String) {
        let due = self
            .shown
            .is_none_or(|t| t.elapsed() > Duration::from_millis(100));
        if self.on && due {
            eprint!("\r\x1b[K{}", text());
            let _ = std::io::stderr().flush();
            self.shown = Some(Instant::now());
        }
    }

    fn clear(&mut self) {
        if self.shown.take().is_some() {
            eprint!("\r\x1b[K");
        }
    }
}

/// An error message must not land behind the status line.
impl Drop for StatusLine {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::Reason;

    #[test]
    fn the_table_sums_up_by_directory() {
        let files = [
            ("/readme.txt", 12),
            ("/stats/a.xml", 1000),
            ("/stats/b.xml", 1048),
            ("/sys/cert/ms.pem", 3 << 20),
        ];
        assert_eq!(
            directories_table(files.into_iter(), false),
            "      1       12 B  /\n      2     2.0 KB  /stats\n      1     3.0 MB  /sys/cert\n\
             \n4 files, 3.0 MB\n"
        );
    }

    #[test]
    fn names_from_the_miniserver_cannot_control_the_terminal() {
        let table = directories_table([("/a\u{1b}[2J\u{9b}b/x", 1)].into_iter(), false);
        assert!(!table.contains(['\u{1b}', '\u{9b}']), "{table:?}");
    }

    #[test]
    fn csv_quotes_the_path() {
        let rows = [("/a, \"b\".txt", 5, Some("00ff"))];
        assert_eq!(
            files_csv(rows.into_iter(), true),
            "path,size,sha256\n\"/a, \"\"b\"\".txt\",5,00ff\n"
        );
    }

    #[test]
    fn what_is_left_out_is_named_with_its_reason() {
        let left_out = [
            ("/sys/sys_DEU.zip", Reason::Firmware),
            ("/sys/sys_ENG.zip", Reason::Firmware),
            ("/temp", Reason::Temporary),
            ("/web", Reason::Firmware),
        ]
        .map(|(path, reason)| LeftOut {
            path: path.into(),
            reason,
        });
        assert_eq!(
            left_out_text(&left_out),
            "Left out (part of the firmware): /sys/sys_*.zip, /web\n\
             Left out (temporary files): /temp\n"
        );
        assert_eq!(left_out_text(&[]), "");
    }

    #[test]
    fn a_directory_gets_the_default_name() {
        let dir = tempfile::tempdir().unwrap();
        let file = |save_as| target_file(save_as, "m.zip").unwrap();
        assert_eq!(file(None), Path::new("m.zip"));
        assert_eq!(file(Some("x.zip".into())), Path::new("x.zip"));
        assert_eq!(file(Some(dir.path().into())), dir.path().join("m.zip"));
        assert_eq!(
            file(Some(dir.path().join("x.zip"))),
            dir.path().join("x.zip")
        );
    }

    #[test]
    fn a_missing_directory_is_refused_before_the_download() {
        let dir = tempfile::tempdir().unwrap();
        for typed in ["missing/", "missing/x.zip"] {
            let err = target_file(Some(dir.path().join(typed)), "m.zip").unwrap_err();
            assert!(err.to_string().contains("There is no directory"), "{err}");
        }
    }
}
