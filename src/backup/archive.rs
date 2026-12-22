//! Reading a backup back: verify, list, extract.
//!
//! The file may come from anywhere, so its paths, sizes and texts are not
//! trusted. What this module puts into messages is safe to print.

use super::{
    FILES, FORMAT, FORMAT_VERSION, FileRecord, MANIFEST, Manifest, Partial, SETTINGS, covers,
    entry_name, open_local, program, remote_path,
};
use crate::util::clean;
use anyhow::{Context, Result, anyhow, bail};
use loxone_client::private_file;
use loxone_config::{XmlDocument, archive};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};

/// The most a backup may unpack to. It holds at most an SD card, and 32 GB is
/// the largest SDHC card. All files of a Gen 2 are about 0.3 GB.
const MAX_BYTES: u64 = 32 << 30;
/// The most one file may have: the largest file of FAT32, the file system of
/// SDHC cards.
pub(super) const MAX_FILE: u64 = 4 << 30;
/// The manifest is read into memory. This is enough for 200 000 files, and a
/// Gen 2 has about 1500.
const MAX_MANIFEST: u64 = 32 << 20;
/// A program file is read into memory to open it. Real ones have about 0.3 MB.
const MAX_PROGRAM: u64 = 64 << 20;

pub(crate) struct Archive {
    zip: zip::ZipArchive<BufReader<File>>,
    pub manifest: Manifest,
    file: PathBuf,
}

/// The fields of a manifest that say whether the others can be read.
#[derive(Deserialize)]
struct Head {
    format: String,
    format_version: u32,
}

/// What [`Archive::verify`] found. The lines are safe to print.
#[derive(Debug, Default)]
pub(crate) struct Verification {
    /// Files that are as the manifest says, and their size.
    pub files: usize,
    pub bytes: u64,
    /// The newest program file, when it opens.
    pub program: Option<String>,
    /// The archive is not what was written.
    pub damaged: Vec<String>,
    /// The archive is intact and lacks something a backup needs.
    pub incomplete: Vec<String>,
    /// Worth knowing, and no reason to discard the backup.
    pub notes: Vec<String>,
}

impl Verification {
    pub fn problems(&self) -> impl Iterator<Item = &String> {
        self.damaged.iter().chain(&self.incomplete)
    }

    pub fn ok(&self) -> bool {
        self.problems().next().is_none()
    }
}

/// A file to extract, and where to.
pub(crate) struct Target {
    record: FileRecord,
    pub to: PathBuf,
}

impl Target {
    pub fn path(&self) -> &str {
        &self.record.path
    }

    pub fn size(&self) -> u64 {
        self.record.size
    }
}

/// Files written, and what was wrong with the others.
pub(crate) struct Extracted {
    pub files: usize,
    pub bytes: u64,
    pub damaged: Vec<String>,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        let shown = path.display();
        let mut zip =
            zip::ZipArchive::new(BufReader::new(open_local(path)?)).with_context(|| {
                format!("{shown} does not open. It is damaged, cut off, or not a ZIP file")
            })?;
        let not_a_backup =
            || format!("{shown} is not a backup of `loxli backup create`: no readable {MANIFEST}");
        // The JSON error quotes what it did not expect.
        let not_a_manifest =
            |e: serde_json::Error| anyhow!("{}: {}", not_a_backup(), clean(&e.to_string()));
        let mut json = Vec::new();
        zip.by_name(MANIFEST)
            .with_context(not_a_backup)?
            .take(MAX_MANIFEST)
            .read_to_end(&mut json)
            .with_context(not_a_backup)?;
        // The version first: a newer manifest may have other fields.
        let head: Head = serde_json::from_slice(&json).map_err(not_a_manifest)?;
        if head.format != FORMAT {
            bail!("{}", not_a_backup());
        }
        if head.format_version > FORMAT_VERSION {
            bail!("{shown} was made by a newer loxli. Update loxli to read it.");
        }
        let mut manifest: Manifest = serde_json::from_slice(&json).map_err(not_a_manifest)?;
        let total = manifest
            .files
            .iter()
            .try_fold(0u64, |sum, f| sum.checked_add(f.size));
        if manifest.files.iter().any(|f| f.size > MAX_FILE)
            || total.is_none_or(|bytes| bytes > MAX_BYTES)
        {
            bail!(
                "{shown} claims to hold more than fits on a Miniserver's SD card. \
                 It is damaged or was tampered with."
            );
        }
        let texts = [&mut manifest.created, &mut manifest.loxli]
            .into_iter()
            .chain(&mut manifest.serial)
            .chain(&mut manifest.firmware)
            .chain(manifest.unreadable.iter_mut().map(|f| &mut f.answer));
        for text in texts {
            *text = clean(text);
        }
        Ok(Archive {
            zip,
            manifest,
            file: path.to_path_buf(),
        })
    }

    /// Copy a file to `out` and compare it with the manifest. The inner error
    /// says what is wrong with the file. `out` may have a part of it then, but
    /// never more than the size in the manifest.
    pub(super) fn copy(
        &mut self,
        record: &FileRecord,
        out: &mut dyn Write,
    ) -> io::Result<Result<(), String>> {
        let path = clean(&record.path);
        let Ok(mut entry) = self.zip.by_name(&entry_name(&record.path)) else {
            return Ok(Err(format!("{path} is missing")));
        };
        let mut hasher = Sha256::new();
        let mut size = 0;
        let mut buf = vec![0; 64 * 1024];
        loop {
            let n = match entry.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Ok(Err(format!("{path} cannot be read ({e})"))),
            };
            size += n as u64;
            if size > record.size {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
        }
        if size != record.size || hex::encode(hasher.finalize()) != record.sha256 {
            return Ok(Err(format!(
                "{path} is not the file the manifest describes"
            )));
        }
        Ok(Ok(()))
    }

    /// Check a file. A program file must also open; `Some` says whether it does.
    fn check(&mut self, record: &FileRecord) -> Result<Option<Result<()>>, String> {
        let failed = |e: io::Error| format!("{} cannot be read ({e})", record.path);
        if program(&record.path).is_none() {
            return self
                .copy(record, &mut io::sink())
                .map_err(failed)?
                .map(|()| None);
        }
        if record.size > MAX_PROGRAM {
            self.copy(record, &mut io::sink()).map_err(failed)??;
            return Ok(Some(Err(anyhow!("it is larger than any program"))));
        }
        let mut data = Vec::new();
        self.copy(record, &mut data).map_err(failed)??;
        Ok(Some(opens(&data)))
    }

    /// Check every file against the manifest, and that the backup has what it
    /// needs: a newest program that opens, and the Miniserver's settings.
    pub fn verify(&mut self) -> Verification {
        let mut v = Verification::default();
        let manifest = self.manifest.clone();

        let mut known = HashSet::from([MANIFEST.to_string()]);
        for record in &manifest.files {
            if !known.insert(entry_name(&record.path)) {
                v.damaged
                    .push(format!("{} is in the manifest twice", record.path));
            }
        }
        let paths = manifest
            .files
            .iter()
            .map(|f| &f.path)
            .chain(manifest.unreadable.iter().map(|f| &f.path))
            .chain(manifest.left_out.iter().map(|l| &l.path))
            .chain(&manifest.empty_directories);
        for path in paths.filter(|p| !is_plain_path(p)) {
            v.damaged.push(format!(
                "'{}' is not a path on a Miniserver",
                path.escape_debug()
            ));
        }
        for name in self.zip.file_names() {
            let name = name.unwrap_or("a file whose name cannot be read".into());
            if !known.contains(name.as_ref()) {
                v.damaged.push(format!("{name} is not in the manifest"));
            }
        }

        let newest = manifest
            .files
            .iter()
            .map(|f| &f.path)
            .chain(manifest.unreadable.iter().map(|f| &f.path))
            .chain(manifest.left_out.iter().map(|f| &f.path))
            .filter_map(|path| Some((program(path)?.timestamp, path)))
            .max()
            .map(|(_, path)| path);
        if newest.is_none() {
            v.incomplete.push("It has no program file".into());
        }
        for record in &manifest.files {
            let opened = match self.check(record) {
                Ok(opened) => opened,
                Err(damage) => {
                    v.damaged.push(damage);
                    continue;
                }
            };
            v.files += 1;
            v.bytes += record.size;
            if let Some(opened) = opened {
                match (opened, newest == Some(&record.path)) {
                    (Ok(()), true) => v.program = Some(record.path.clone()),
                    (Ok(()), false) => {}
                    (Err(e), true) => v.incomplete.push(format!(
                        "{}, the newest program file, does not open: {e:#}",
                        record.path
                    )),
                    (Err(e), false) => v.notes.push(format!(
                        "{}, an older program file, does not open: {e:#}",
                        record.path
                    )),
                }
            }
            if record.changed {
                let line = format!("{} changed while it was read", record.path);
                // It may be cut off. For the program, opening it tells.
                if record.path == SETTINGS {
                    v.incomplete.push(line);
                } else {
                    v.notes.push(line);
                }
            }
        }

        let needed = |path: &str| newest.is_some_and(|n| n == path) || path == SETTINGS;
        for file in &manifest.unreadable {
            let line = format!(
                "{} could not be read from the Miniserver ({})",
                file.path, file.answer
            );
            // 550 is a file that is gone, such as a log deleted since the
            // listing. With any other answer it is still there.
            if needed(&file.path) || !file.answer.starts_with("550") {
                v.incomplete.push(line);
            } else {
                v.notes.push(line);
            }
        }
        for path in newest.map(String::as_str).into_iter().chain([SETTINGS]) {
            if manifest.left_out.iter().any(|l| covers(&l.path, path)) {
                v.incomplete.push(format!("{path} was left out"));
            }
        }
        let has_settings = manifest.files.iter().any(|f| f.path == SETTINGS)
            || self.why_missing(SETTINGS).is_some();
        if !has_settings {
            v.notes
                .push(format!("The Miniserver had no {SETTINGS} to back up"));
        }
        let lines = v.damaged.iter_mut().chain(&mut v.incomplete);
        for line in lines.chain(&mut v.notes) {
            *line = clean(line);
        }
        v
    }

    /// The files under `path`, or all of them. An error when there are none.
    pub fn select(&self, path: Option<&str>) -> Result<Vec<&FileRecord>> {
        let Some(typed) = path.filter(|p| *p != "/") else {
            return Ok(self.manifest.files.iter().collect());
        };
        let path = remote_path(typed)?;
        let files: Vec<_> = self
            .manifest
            .files
            .iter()
            .filter(|f| covers(&path, &f.path))
            .collect();
        if files.is_empty() {
            let shown = clean(&path);
            match self.why_missing(&path) {
                Some(why) => bail!("The backup does not have {shown}: {why}."),
                None => bail!(
                    "The backup does not have {shown}. `loxli backup ls {}` shows what it has.",
                    self.file.display()
                ),
            }
        }
        Ok(files)
    }

    /// Why `path` of the Miniserver is not in the backup, if that is known.
    fn why_missing(&self, path: &str) -> Option<String> {
        let refused = self.manifest.unreadable.iter().find(|f| f.path == path);
        let left_out = |l: &&super::LeftOut| covers(&l.path, path);
        match (refused, self.manifest.left_out.iter().find(left_out)) {
            (Some(f), _) => Some(format!("the Miniserver answered {}", f.answer)),
            (None, Some(l)) => Some(format!(
                "{} was left out ({})",
                clean(&l.path),
                l.reason.text()
            )),
            (None, None) => (self.manifest.empty_directories.iter().any(|d| d == path))
                .then(|| "it was empty on the Miniserver".into()),
        }
    }

    /// Where the files under `path` go in the directory `root`. Refuses the
    /// whole archive when a path leads out of `root`, or a file is there.
    pub fn targets(&self, path: Option<&str>, root: &Path) -> Result<Vec<Target>> {
        let mut targets = Vec::new();
        for record in self.select(path)? {
            let to = local_path(root, &record.path)?;
            if to.symlink_metadata().is_ok() {
                bail!(
                    "{} already exists. Nothing was extracted; choose another directory with `--to`.",
                    to.display()
                );
            }
            targets.push(Target {
                record: record.clone(),
                to,
            });
        }
        Ok(targets)
    }

    /// Write the files, readable by the owner only. Each has a temporary name
    /// until it was checked. A damaged file is removed and does not keep the
    /// others back.
    pub fn extract(&mut self, targets: &[Target]) -> Result<Extracted> {
        let mut done = Extracted {
            files: 0,
            bytes: 0,
            damaged: Vec::new(),
        };
        for target in targets {
            let cannot_write = || format!("Cannot write {}", target.to.display());
            if let Some(dir) = target.to.parent() {
                private_file::create_dir_all(dir).with_context(cannot_write)?;
            }
            let partial = Partial::next_to(&target.to)?;
            let copied = private_file::create_new(&partial.path)
                .and_then(|mut file| self.copy(&target.record, &mut file))
                .with_context(cannot_write)?;
            if let Err(damage) = copied {
                done.damaged.push(damage);
                continue;
            }
            partial.keep_as(&target.to).with_context(cannot_write)?;
            done.files += 1;
            done.bytes += target.record.size;
        }
        Ok(done)
    }
}

/// Whether the program file `data` holds a readable program.
fn opens(data: &[u8]) -> Result<()> {
    XmlDocument::parse(&archive::program_xml(data)?)?;
    Ok(())
}

/// Whether `path` is absolute and each part of it a plain name, on every
/// system the archive may be extracted on. A control character is no part of a
/// name: it could drive the terminal the name is printed on.
fn is_plain_path(path: &str) -> bool {
    path.strip_prefix('/').is_some_and(|rest| {
        rest.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && !part.contains(|c: char| c == '\\' || c.is_control())
        })
    })
}

/// `path` of the Miniserver in the local directory `root`.
fn local_path(root: &Path, path: &str) -> Result<PathBuf> {
    let refuse = || {
        format!(
            "The backup has the path '{}', which does not stay in the directory it is extracted to. \
             Nothing was extracted.",
            path.escape_debug()
        )
    };
    if !is_plain_path(path) {
        bail!("{}", refuse());
    }
    let mut to = root.to_path_buf();
    for part in path[1..].split('/') {
        // On Windows `C:x` names a drive and `x:y` a stream of the file x.
        let one = Path::new(part)
            .components()
            .eq([Component::Normal(part.as_ref())]);
        if !one || (cfg!(windows) && part.contains(':')) {
            bail!("{}", refuse());
        }
        to.push(part);
    }
    Ok(to)
}

/// The directory a backup is extracted to by default: its name without `.zip`.
pub(crate) fn default_directory(archive: &Path) -> PathBuf {
    match (archive.file_stem(), archive.extension()) {
        (Some(stem), Some(_)) => stem.into(),
        _ => FILES.into(),
    }
}
