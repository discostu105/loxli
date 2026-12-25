//! `loxli backup`: the Miniserver's files, read over FTP into one ZIP.
//!
//! [`plan`] walks the directories and decides what to take, [`create`] reads
//! the files one after the other and writes the archive. A failed listing or
//! a dropped connection ends the backup and leaves no archive; a single file
//! that cannot be read is recorded in the manifest. [`Archive`] reads a
//! backup back.

mod archive;

pub(crate) use archive::{Archive, Verification, default_directory};

use crate::firmware::mac_serial;
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Datelike, Local, Timelike};
use loxone_client::LoxClient;
use loxone_client::ftp::{self, BackupInfo, DirRead, EntryKind, FileRead, FileSession};
use loxone_client::private_file;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// The manifest's name in the archive. The Miniserver's files are under
/// [`FILES`], so none of them can take its place.
const MANIFEST: &str = "manifest.json";
const FILES: &str = "files";
const FORMAT: &str = "loxli-miniserver-backup";
const FORMAT_VERSION: u32 = 1;

/// The directory of the program files, and a file with the Miniserver's
/// settings. A backup without them is not one.
const PROGRAMS: &str = "/prog";
const SETTINGS: &str = "/sys/config.xml";

/// Left out unless `--all` is given: large, and part of the firmware by name
/// and size (Gen 2, firmware 17.3.12.11). Small files that may be replaceable
/// too are kept, as is everything unknown. The key of the remote connection is
/// one the Miniserver never sends (`550 … Permission denied`).
const REPLACEABLE: [(&str, Reason); 8] = [
    ("/temp", Reason::Temporary),
    ("/update", Reason::Firmware),
    // the web interface once more, packed
    ("/updateweb", Reason::Firmware),
    ("/web", Reason::Firmware),
    ("/sys/IconLibrary.zip", Reason::Firmware),
    ("/sys/licenses.txt", Reason::Firmware),
    ("/sys/licenses-mscompact.txt", Reason::Firmware),
    ("/sys/remoteconnect/sshconnectkeyRc", Reason::Protected),
];

/// Directories in /web that may show the directory of the same name in `/`.
const SECOND_COPIES: [(&str, &str); 2] = [("/web/data", "/data"), ("/web/stats", "/stats")];

/// Deeper than any directory of a Miniserver. A server that answers every
/// listing with the same directory would never end.
const MAX_DEPTH: usize = 20;

/// Why a file or directory is not in the backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Reason {
    Firmware,
    Temporary,
    Excluded,
    Duplicate,
    Special,
    Protected,
}

impl Reason {
    pub fn text(self) -> &'static str {
        match self {
            Reason::Firmware => "part of the firmware",
            Reason::Temporary => "temporary files",
            Reason::Excluded => "excluded",
            Reason::Duplicate => "second copy of the same files",
            Reason::Special => "not a regular file",
            Reason::Protected => "the Miniserver does not send it",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LeftOut {
    pub path: String,
    pub reason: Reason,
}

/// A file that was listed, and that the Miniserver then did not hand over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Unreadable {
    pub path: String,
    /// The size in the listing.
    pub size: u64,
    /// The Miniserver's answer.
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileRecord {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// The file changed while it was read: the content may be from two
    /// moments, or cut short.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
}

/// `manifest.json` of a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub format: String,
    pub format_version: u32,
    /// When the backup was started (RFC 3339, local time).
    pub created: String,
    /// The loxli version that made it.
    pub loxli: String,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub files: Vec<FileRecord>,
    pub unreadable: Vec<Unreadable>,
    pub left_out: Vec<LeftOut>,
    /// Directories without anything in them. That is normal for some, such as
    /// /sys/custom when the app changed nothing.
    pub empty_directories: Vec<String>,
}

/// Whether `path` is `dir` or in it.
fn covers(dir: &str, path: &str) -> bool {
    path.strip_prefix(dir)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether `path` is one of the interface's languages, `/sys/sys_DEU.zip`.
pub(crate) fn is_language_archive(path: &str) -> bool {
    path.strip_prefix("/sys/sys_")
        .and_then(|rest| rest.strip_suffix(".zip"))
        .is_some_and(|lang| lang.len() == 3 && lang.bytes().all(|b| b.is_ascii_uppercase()))
}

/// Why `path` is left out by default.
fn replaceable(path: &str) -> Option<Reason> {
    if is_language_archive(path) {
        return Some(Reason::Firmware);
    }
    let known = REPLACEABLE.iter().find(|(known, _)| *known == path)?;
    Some(known.1)
}

/// What a backup needs of `path`, a file or directory.
fn needed_in(path: &str) -> Option<&'static str> {
    let path = path.trim_end_matches('/');
    [PROGRAMS, SETTINGS].into_iter().find(|n| covers(path, n))
}

/// The program file at `path`, if it is one.
fn program(path: &str) -> Option<BackupInfo> {
    let name = path.strip_prefix(PROGRAMS)?.strip_prefix('/')?;
    ftp::parse_backup_name(name, 0)
}

/// The name of a Miniserver file in the archive.
fn entry_name(path: &str) -> String {
    format!("{FILES}{path}")
}

fn sha256(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// A path on the Miniserver as the user typed it: absolute, no `/` at the end.
fn remote_path(typed: &str) -> Result<String> {
    let path = typed.trim_matches('/');
    if path.is_empty() || path.split('/').any(|p| matches!(p, "" | "." | "..")) {
        bail!(
            "'{typed}' is not a file or directory of the Miniserver. Expected a path like /stats."
        );
    }
    Ok(format!("/{path}"))
}

/// Where the files come from: the Miniserver, or a fake in tests.
pub(crate) trait Source {
    fn list(&mut self, dir: &str) -> Result<DirRead>;
    fn read(&mut self, path: &str, on_bytes: &mut dyn FnMut(usize)) -> Result<FileRead>;
}

impl Source for FileSession {
    fn list(&mut self, dir: &str) -> Result<DirRead> {
        Ok(FileSession::list(self, dir)?)
    }

    fn read(&mut self, path: &str, on_bytes: &mut dyn FnMut(usize)) -> Result<FileRead> {
        Ok(FileSession::read(self, path, on_bytes)?)
    }
}

/// What the user wants to have in the backup.
#[derive(Debug, Default)]
pub(crate) struct Selection {
    /// Also what is left out by default.
    all: bool,
    /// Files and directories to leave out.
    exclude: Vec<String>,
}

impl Selection {
    /// An error when `exclude` has something a backup needs.
    pub fn new(all: bool, exclude: &[String]) -> Result<Self> {
        let exclude = exclude.iter().map(|typed| {
            let path = remote_path(typed)?;
            if let Some(needed) = needed_in(&path) {
                bail!("A backup needs {needed}, so it cannot leave out {path}.");
            }
            Ok(path)
        });
        Ok(Selection {
            all,
            exclude: exclude.collect::<Result<_>>()?,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PlannedFile {
    /// The path as FTP needs it.
    remote: String,
    pub path: String,
    pub size: u64,
}

/// What a backup will read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub files: Vec<PlannedFile>,
    pub left_out: Vec<LeftOut>,
    empty_directories: Vec<String>,
    /// Paths in `--exclude` that name nothing.
    pub unused_exclude: Vec<String>,
}

impl Plan {
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Take the files of [`SECOND_COPIES`] once. Only when all names and sizes
    /// are the same: whether the directories are the same is not known.
    fn drop_second_copies(&mut self) {
        for (copy, original) in SECOND_COPIES {
            let files_in = |dir: &str| -> Vec<(String, u64)> {
                let files = self.files.iter().filter(|f| covers(dir, &f.path));
                files
                    .map(|f| (f.path[dir.len()..].to_string(), f.size))
                    .collect()
            };
            let copied = files_in(copy);
            if !copied.is_empty() && copied == files_in(original) {
                self.files.retain(|f| !covers(copy, &f.path));
                self.left_out.push(LeftOut {
                    path: copy.into(),
                    reason: Reason::Duplicate,
                });
            }
        }
    }
}

/// List the Miniserver's directories and choose the files of the backup.
/// `on_dir` gets the number of directories listed so far.
pub(crate) fn plan(
    source: &mut dyn Source,
    selection: &Selection,
    on_dir: &mut dyn FnMut(usize),
) -> Result<Plan> {
    let exclude = &selection.exclude;
    let left_out_for = |path: &str, kind: EntryKind| {
        if exclude.iter().any(|e| e == path) {
            Some(Reason::Excluded)
        } else if let (Some(reason), false) = (replaceable(path), selection.all) {
            Some(reason)
        } else {
            (kind == EntryKind::Other).then_some(Reason::Special)
        }
    };

    let (mut files, mut left_out) = (Vec::new(), Vec::new());
    let mut empty_directories = Vec::new();
    let mut dirs = vec![String::new()];
    let mut listed = 0;
    while let Some(dir) = dirs.pop() {
        let shown = if dir.is_empty() { "/" } else { &dir };
        if dir.matches('/').count() > MAX_DEPTH {
            bail!("The directories of the Miniserver do not end: {shown}");
        }
        let entries = match source.list(shown)? {
            DirRead::Entries(entries) => entries,
            DirRead::Refused(answer) => {
                let shown = ftp::readable_name(shown);
                let way_out = match needed_in(&shown) {
                    Some(_) => "Try again, or restart the Miniserver.".into(),
                    None => format!("`--exclude {shown}` makes a backup without it."),
                };
                bail!("The Miniserver does not list {shown}: {answer}. {way_out}")
            }
        };
        listed += 1;
        on_dir(listed);
        if entries.is_empty() && !dir.is_empty() {
            empty_directories.push(ftp::readable_name(&dir));
        }
        for entry in entries {
            let remote = format!("{dir}/{}", entry.name);
            let path = ftp::readable_name(&remote);
            if let Some(reason) = left_out_for(&path, entry.kind) {
                left_out.push(LeftOut { path, reason });
            } else if entry.kind == EntryKind::Directory {
                dirs.push(remote);
            } else {
                files.push(PlannedFile {
                    remote,
                    path,
                    size: entry.size,
                });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    empty_directories.sort();
    if let Some(twice) = files.windows(2).find(|w| w[0].path == w[1].path) {
        bail!("The Miniserver lists {} twice.", twice[0].path);
    }
    if !files.iter().any(|f| program(&f.path).is_some()) {
        bail!(
            "The Miniserver lists no program file in {PROGRAMS}, so this would not be a backup. \
             Check that the user is an administrator."
        );
    }
    let unused_exclude = exclude
        .iter()
        .filter(|e| !left_out.iter().any(|l| covers(&l.path, e)))
        .cloned()
        .collect();
    let mut plan = Plan {
        files,
        left_out,
        empty_directories,
        unused_exclude,
    };
    plan.drop_second_copies();
    plan.left_out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(plan)
}

/// When, and of which Miniserver, a backup is made.
#[derive(Debug, Clone)]
pub(crate) struct About {
    pub created: DateTime<Local>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
}

impl About {
    /// A backup that starts now. An empty `serial` is not known.
    pub fn new(serial: &str) -> About {
        About {
            created: Local::now(),
            serial: known(serial),
            firmware: None,
        }
    }

    /// Ask for the firmware, and for the serial if it is not known.
    pub fn ask(&mut self, lox: &LoxClient) -> Result<()> {
        self.firmware = known(&lox.value("/jdev/cfg/version")?);
        if self.serial.is_none() {
            self.serial = mac_serial(&lox.value("/jdev/cfg/mac")?);
        }
        Ok(())
    }

    /// `miniserver-<serial>-<time>.zip`, with `host` when there is no serial.
    pub fn file_name(&self, host: &str) -> String {
        let id: String = (self.serial.as_deref().unwrap_or(host).chars())
            .map(|c| match c {
                c if c.is_ascii_alphanumeric() || c == '.' => c,
                _ => '-',
            })
            .collect();
        format!(
            "miniserver-{id}-{}.zip",
            self.created.format("%Y%m%d-%H%M%S")
        )
    }
}

fn known(value: &str) -> Option<String> {
    Some(value.trim().to_string()).filter(|v| !v.is_empty())
}

/// How far [`create`] is.
pub(crate) struct Progress<'a> {
    pub path: &'a str,
    pub files: usize,
    pub bytes: u64,
}

pub(crate) struct Created {
    pub manifest: Manifest,
    /// The size of the archive.
    pub bytes: u64,
    /// The finished archive, read back.
    pub verification: Verification,
}

/// Read the files of `plan` and write them to the archive `target`.
///
/// The archive is written next to `target` under a temporary name. It gets
/// its name once it is complete and was read back, and never replaces a file.
pub(crate) fn create(
    source: &mut dyn Source,
    plan: Plan,
    about: &About,
    target: &Path,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<Created> {
    refuse_existing(target)?;
    let partial = Partial::next_to(target)?;
    let cannot_write = || format!("Cannot write {}", partial.path.display());
    let file = private_file::create_new(&partial.path).with_context(cannot_write)?;
    let mut writer = zip::ZipWriter::new(file);
    let options = entry_options(about.created);

    let mut manifest = Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        created: about
            .created
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        loxli: env!("CARGO_PKG_VERSION").into(),
        serial: about.serial.clone(),
        firmware: about.firmware.clone(),
        files: Vec::new(),
        unreadable: Vec::new(),
        left_out: plan.left_out,
        empty_directories: plan.empty_directories,
    };
    let mut done = 0;
    for (n, file) in plan.files.iter().enumerate() {
        let mut got = 0;
        let fetched = fetch(source, file, &mut |bytes| {
            got += bytes as u64;
            on_progress(Progress {
                path: &file.path,
                files: n,
                bytes: done + got.min(file.size),
            });
        })?;
        done += file.size;
        match fetched {
            Fetched::Content { data, changed } => {
                writer
                    .start_file(entry_name(&file.path), options)
                    .with_context(cannot_write)?;
                writer.write_all(&data).with_context(cannot_write)?;
                manifest.files.push(FileRecord {
                    path: file.path.clone(),
                    size: data.len() as u64,
                    sha256: sha256(&data),
                    changed,
                });
            }
            Fetched::Refused(answer) => manifest.unreadable.push(Unreadable {
                path: file.path.clone(),
                size: file.size,
                answer,
            }),
        }
    }
    writer
        .start_file(MANIFEST, options)
        .with_context(cannot_write)?;
    writer
        .write_all(&serde_json::to_vec_pretty(&manifest)?)
        .with_context(cannot_write)?;
    let file = writer.finish().with_context(cannot_write)?;
    file.sync_all().with_context(cannot_write)?;
    let bytes = file.metadata().with_context(cannot_write)?.len();
    drop(file);

    let verification = Archive::open(&partial.path)?.verify();
    if let Some(damage) = verification.damaged.first() {
        bail!("The backup cannot be read back: {damage}. Check the disk it is written to.");
    }
    partial
        .keep_as(target)
        .with_context(|| format!("Cannot write {}", target.display()))?;
    Ok(Created {
        manifest,
        bytes,
        verification,
    })
}

fn entry_options(created: DateTime<Local>) -> SimpleFileOptions {
    // ZIP times are local
    let time = zip::DateTime::from_date_and_time(
        u16::try_from(created.year()).unwrap_or(1980),
        created.month() as u8,
        created.day() as u8,
        created.hour() as u8,
        created.minute() as u8,
        created.second() as u8,
    );
    SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(time.unwrap_or_default())
        .unix_permissions(0o600)
}

enum Fetched {
    Content { data: Vec<u8>, changed: bool },
    Refused(String),
}

/// Read one file. A log or a statistics file can grow, shrink or vanish after
/// it was listed: a file that is not as listed is read once more.
fn fetch(
    source: &mut dyn Source,
    file: &PlannedFile,
    on_bytes: &mut dyn FnMut(usize),
) -> Result<Fetched> {
    let as_listed = |data: &[u8]| data.len() as u64 == file.size;
    let first = match source.read(&file.remote, on_bytes)? {
        FileRead::Content(data) if as_listed(&data) => {
            return Ok(Fetched::Content {
                data,
                changed: false,
            });
        }
        first => first,
    };
    let second = source.read(&file.remote, on_bytes)?;
    Ok(match (first, second) {
        (FileRead::Content(first), FileRead::Content(data)) => {
            // The same twice, and longer than listed: it grew before the first
            // read. Shorter could also be a transfer that ends too early.
            let settled = first == data && data.len() as u64 > file.size;
            let changed = !as_listed(&data) && !settled;
            Fetched::Content { data, changed }
        }
        (FileRead::Refused(_), FileRead::Content(data)) => {
            let changed = !as_listed(&data);
            Fetched::Content { data, changed }
        }
        (FileRead::Content(data), FileRead::Refused(_)) => Fetched::Content {
            data,
            changed: true,
        },
        (FileRead::Refused(_), FileRead::Refused(answer)) => Fetched::Refused(answer),
    })
}

/// An error when `target` exists.
pub(crate) fn refuse_existing(target: &Path) -> Result<()> {
    if target.symlink_metadata().is_ok() {
        bail!(
            "{} already exists, and a backup never replaces a file. Choose another name with `--save-as`.",
            target.display()
        );
    }
    Ok(())
}

/// A file while it is written, under a temporary name. Removed when dropped.
struct Partial {
    path: PathBuf,
}

impl Partial {
    fn next_to(target: &Path) -> Result<Self> {
        let name = target
            .file_name()
            .with_context(|| format!("{} is not a file name", target.display()))?;
        let name = format!(".{}.{}.partial", name.to_string_lossy(), std::process::id());
        Ok(Partial {
            path: target.with_file_name(name),
        })
    }

    /// Give the file its name, unless another file took it in the meantime.
    fn keep_as(self, target: &Path) -> io::Result<()> {
        // Unlike a rename, a hard link never replaces a file. Not every file
        // system has them (FAT, some network shares).
        if fs::hard_link(&self.path, target).is_err() {
            if target.symlink_metadata().is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(&self.path, target)?;
        }
        Ok(())
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Open a local file for the messages users see.
fn open_local(path: &Path) -> Result<File> {
    File::open(path).with_context(|| format!("Cannot read {}", path.display()))
}

#[cfg(test)]
mod tests;
