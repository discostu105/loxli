//! Reading a backup back: verify, list, extract.
//!
//! The file may come from anywhere, so its paths and sizes are not trusted.

use super::{
    FILES, FORMAT, FORMAT_VERSION, FileRecord, MANIFEST, Manifest, SETTINGS, covers, entry_name,
    open_local, program, remote_path, sha256,
};
use anyhow::{Context, Result, bail};
use loxone_client::private_file;
use loxone_config::{XmlDocument, archive};
use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};

/// More than the manifest of a full Miniserver by far.
const MAX_MANIFEST: u64 = 64 << 20;

pub(crate) struct Archive {
    zip: zip::ZipArchive<BufReader<File>>,
    pub manifest: Manifest,
    file: PathBuf,
}

/// What [`Archive::verify`] found.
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
        let mut json = Vec::new();
        zip.by_name(MANIFEST)
            .with_context(not_a_backup)?
            .take(MAX_MANIFEST)
            .read_to_end(&mut json)
            .with_context(not_a_backup)?;
        // The version first: a newer manifest may have other fields.
        let head: serde_json::Value = serde_json::from_slice(&json).with_context(not_a_backup)?;
        if head["format"] != FORMAT {
            bail!("{}", not_a_backup());
        }
        if head["format_version"].as_u64() > Some(FORMAT_VERSION.into()) {
            bail!("{shown} was made by a newer loxli. Update loxli to read it.");
        }
        let manifest = serde_json::from_value(head).with_context(not_a_backup)?;
        Ok(Archive {
            zip,
            manifest,
            file: path.to_path_buf(),
        })
    }

    /// The content of a file, if it is the one the manifest describes.
    /// Otherwise what is wrong with it.
    fn content(&mut self, record: &FileRecord) -> Result<Vec<u8>, String> {
        let path = &record.path;
        let entry = self
            .zip
            .by_name(&entry_name(path))
            .map_err(|_| format!("{path} is missing"))?;
        let mut data = Vec::new();
        // No more than announced, whatever the ZIP unpacks to.
        entry
            .take(record.size.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|e| format!("{path} cannot be read ({e})"))?;
        if data.len() as u64 != record.size || sha256(&data) != record.sha256 {
            return Err(format!("{path} is not the file the manifest describes"));
        }
        Ok(data)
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
            if !is_plain_path(&record.path) {
                v.damaged
                    .push(format!("'{}' is not a path on a Miniserver", record.path));
            }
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
            let data = match self.content(record) {
                Ok(data) => data,
                Err(damage) => {
                    v.damaged.push(damage);
                    continue;
                }
            };
            v.files += 1;
            v.bytes += record.size;
            if program(&record.path).is_some() {
                match (opens(&data), newest == Some(&record.path)) {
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
                v.notes
                    .push(format!("{} changed while it was read", record.path));
            }
        }

        let needed = |path: &str| newest.is_some_and(|n| n == path) || path == SETTINGS;
        for file in &manifest.unreadable {
            let line = format!(
                "{} could not be read from the Miniserver ({})",
                file.path, file.answer
            );
            if needed(&file.path) {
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
            match self.why_missing(&path) {
                Some(why) => bail!("The backup does not have {path}: {why}."),
                None => bail!(
                    "The backup does not have {path}. `loxli backup ls {}` shows what it has.",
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
            (None, Some(l)) => Some(format!("{} was left out ({})", l.path, l.reason.text())),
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

    /// Write the files, readable by the owner only. A damaged file is not
    /// written and does not keep the others back.
    pub fn extract(&mut self, targets: &[Target]) -> Result<Extracted> {
        let mut done = Extracted {
            files: 0,
            bytes: 0,
            damaged: Vec::new(),
        };
        for target in targets {
            let data = match self.content(&target.record) {
                Ok(data) => data,
                Err(damage) => {
                    done.damaged.push(damage);
                    continue;
                }
            };
            let cannot_write = || format!("Cannot write {}", target.to.display());
            if let Some(dir) = target.to.parent() {
                private_file::create_dir_all(dir).with_context(cannot_write)?;
            }
            private_file::create_new(&target.to)
                .and_then(|mut file| file.write_all(&data))
                .with_context(cannot_write)?;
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
/// system the archive may be extracted on.
fn is_plain_path(path: &str) -> bool {
    path.strip_prefix('/').is_some_and(|rest| {
        rest.split('/').all(|part| {
            !matches!(part, "" | "." | "..") && !part.contains('\\') && !part.contains('\0')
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
