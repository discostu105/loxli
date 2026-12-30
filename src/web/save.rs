//! Saving a draft: write the source, push it to the Miniserver, commit it.
//! Undo is a save too, of the files as they were.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use loxone_config::Project;
use serde::Serialize;

use super::moods;
use super::source;
use super::workspace::{Draft, Edit, Workspace};
use crate::app_catalogue::StaleEntry;
use crate::config_push::{APP_CHANGES_FILE, Miniserver, PushOptions, push_saying};
use crate::custom_changes::CustomFiles;
pub use crate::project_git::{commit, git, publish};
use crate::push_users::{LockedOut, UserChangesPending};
use loxone_config::catalogue;

/// Marks the commits of the web UI.
const TRAILER: &str = "Lox-Web: save";
const UNDOES: &str = "Lox-Web-Undoes";

#[derive(Debug, Clone, Serialize)]
pub struct Saved {
    pub commit: Option<String>,
    /// What did not work after the Miniserver had the change
    pub warning: Option<String>,
}

/// A save in the project's git history.
#[derive(Debug, Serialize)]
pub struct Save {
    pub commit: String,
    pub ts: i64,
    pub subject: String,
    /// Nothing changed the same files since
    pub can_undo: bool,
    pub undone: bool,
    /// The source files it changed
    pub files: Vec<String>,
}

/// Files with changes that are not committed.
pub fn uncommitted(root: &Path, below: &str) -> Result<Vec<String>> {
    let status = git(
        root,
        &["status", "--porcelain", "--untracked-files=no", "--", below],
    )?;
    Ok(status
        .lines()
        .filter_map(|l| l.get(3..))
        .map(str::to_string)
        .collect())
}

/// Nobody else may be at work on the project's files.
pub fn check_clean(root: &Path) -> Result<()> {
    git(root, &["rev-parse", "--git-dir"])
        .map_err(|_| anyhow!("The project is not a git repository. Run `git init` in {} and commit your files, so changes can be undone.", root.display()))?;
    let dirty = uncommitted(root, ".")?;
    if !dirty.is_empty() {
        bail!(
            "Somebody is working on the project's files in {}: {}. Commit or discard that first.",
            root.display(),
            dirty.join(", ")
        );
    }
    Ok(())
}

/// Push the draft to the Miniserver and commit it. On an error the source is
/// as it was before. `app` is what the app changed and the push takes over.
pub fn save(
    ms: &dyn Miniserver,
    project_file: &Path,
    draft: &Draft,
    app: &CustomFiles,
    subject: &str,
    undoes: Option<&str>,
    say: &dyn Fn(&str),
) -> Result<Saved> {
    let ws = Workspace::open(project_file, draft)?.with_app(app.clone());
    let root = ws.project.root.clone();
    check_clean(&root)?;
    // a mistake shows before anything is written
    say("Checking the change");
    let compiled = ws.compile()?;
    let lock = ws.lock_to_save(&compiled)?;

    let uploaded = std::cell::Cell::new(false);
    let warned = std::cell::RefCell::new(None);
    let pushed = write(&ws, draft, |e| &e.after).and_then(|()| {
        let opts = PushOptions {
            project: root.clone(),
            force: true,
            reboot: false,
            patched_from: None,
            allow_removals: false,
            accept_version: None,
            backup_dir: None,
            discard_custom_changes: false,
            allow_app_changes: false,
            lock: Some(lock),
        };
        push_saying(ms, &opts, &|msg| {
            if msg.starts_with("Uploading") {
                uploaded.set(true);
            }
            if let Some(w) = msg.strip_prefix("Warning: cannot record") {
                *warned.borrow_mut() = Some(format!("Cannot record{w}"));
            }
            if let Some(step) = step(msg) {
                say(step);
            }
        })
    });
    let report = match pushed {
        Ok(report) => report,
        Err(e) => {
            write(&ws, draft, |e| &e.before).context("Cannot put the source back")?;
            return Err(if uploaded.get() {
                e.context("The upload had started, so the Miniserver may already run the change")
            } else {
                // its own words are about the command line
                match e.downcast_ref::<UserChangesPending>() {
                    Some(u) => anyhow!(
                        "A save would delete changes to these users: {}. Check again and take them over. A new user needs a password first.",
                        u.names().join(", ")
                    ),
                    None => match e.downcast::<LockedOut>() {
                        Ok(locked) => super::groups::locked_out(locked),
                        Err(e) => e,
                    },
                }
            });
        }
    };

    // The Miniserver runs the change: from here on nothing may undo it.
    say("Recording the change");
    let committed = commit_save(&ws, project_file, draft, subject, undoes);
    let commit = (committed.is_ok())
        .then(|| git(&root, &["rev-parse", "HEAD"]).ok())
        .flatten()
        .map(|c| c.trim().to_string());
    let warning = committed
        .and_then(|()| publish(&root))
        .err()
        .map(|e| format!("{e:#}"))
        .or(warned.into_inner());
    let unplaced = catalogue::unplaced(&compiled.base, &compiled.doc);
    let warning = [not_in_app(&report.app_catalogue_stale, &unplaced), warning]
        .into_iter()
        .flatten()
        .reduce(|a, b| format!("{a} {b}"));
    Ok(Saved { commit, warning })
}

/// Which controls the app still lacks after a save, and why. One without a room
/// or category is only named when the save is about it (`unplaced`).
fn not_in_app(stale: &[StaleEntry], unplaced: &[catalogue::Change]) -> Option<String> {
    let lines: Vec<String> = (stale.iter())
        .filter_map(|e| {
            if e.change.starts_with("not added: ") {
                return Some(format!(
                    "The app does not show “{}” until Loxone Config saves the project.",
                    e.app_name
                ));
            }
            let needs = e.change.strip_prefix("not in the app: it needs ")?;
            (unplaced.iter().any(|c| c.uuid == e.uuid))
                .then(|| format!("The app does not show “{}”: it needs {needs}.", e.app_name))
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

/// A push's progress, in words for everyone.
fn step(msg: &str) -> Option<&'static str> {
    Some(match msg {
        m if m.starts_with("Downloading the live") => "Asking the Miniserver what it runs",
        m if m.starts_with("Uploading") => "Uploading",
        m if m.starts_with("Restarting") => "Restarting the program",
        m if m.starts_with("Downloading the config again") => "Making sure it worked",
        // the hub leaves a restarted Miniserver alone for a while
        m if m.starts_with("Verified. Reading") => {
            "Your change is active. Waiting for the Miniserver"
        }
        _ => return None,
    })
}

fn write(ws: &Workspace, draft: &Draft, text: impl Fn(&Edit) -> &String) -> Result<()> {
    for (name, edit) in &draft.files {
        let path = ws.path(name);
        std::fs::write(&path, text(edit))
            .with_context(|| format!("Cannot write {}", path.display()))?;
    }
    Ok(())
}

fn commit_save(
    ws: &Workspace,
    project_file: &Path,
    draft: &Draft,
    subject: &str,
    undoes: Option<&str>,
) -> Result<()> {
    let root = &ws.project.root;
    let new: Vec<PathBuf> = draft
        .files
        .keys()
        .map(|n| ws.path(n))
        .chain([
            ws.project.lock.clone(),
            project_file.to_path_buf(),
            root.join(APP_CHANGES_FILE),
        ])
        .collect();
    let mut message = format!("{subject}\n\n{TRAILER}\n");
    if let Some(hash) = undoes {
        message.push_str(&format!("{UNDOES}: {hash}\n"));
    }
    commit(root, &new, &message).context("The Miniserver runs the change, but it is not committed")
}

/// The saves in the project's git history, newest first: at most `limit`.
pub fn list(project: &Project, limit: usize) -> Result<Vec<Save>> {
    let root = &project.root;
    if git(root, &["rev-parse", "--verify", "HEAD"]).is_err() {
        return Ok(Vec::new());
    }
    // every commit, to know which files changed after a save
    let format =
        format!("--format=%x1e%H%x1f%ct%x1f%s%x1f%(trailers:key={UNDOES},valueonly)%x1f%B%x1f");
    let log = git(
        root,
        &["log", &format, "--name-only", "--relative", "--", "."],
    )?;
    let dir = source::module_dir(project);
    let mut out: Vec<Save> = Vec::new();
    let mut undone = HashSet::new();
    let mut later = HashSet::new();
    for entry in log.split('\u{1e}').skip(1) {
        if out.len() == limit {
            break;
        }
        let f: Vec<&str> = entry.split('\u{1f}').collect();
        let [commit, ts, subject, undoes, body, paths] = f[..] else {
            continue;
        };
        let files: Vec<String> = (paths.lines())
            .filter_map(|path| source_name(root, &dir, path))
            .collect();
        if body.lines().any(|l| l == TRAILER) {
            let undoes = undoes.trim();
            if !undoes.is_empty() {
                undone.insert(undoes.to_string());
            }
            let undone = undone.contains(commit);
            // a file that changed later is not as this save left it
            let untouched = !files.iter().any(|f| later.contains(f));
            out.push(Save {
                can_undo: !undone && untouched && undo(project, commit).is_ok(),
                commit: commit.to_string(),
                ts: ts.parse().unwrap_or(0),
                subject: subject.to_string(),
                undone,
                files: files.clone(),
            });
        }
        later.extend(files);
    }
    Ok(out)
}

/// A path of the repository as a file of the source, if it is one.
fn source_name(root: &Path, dir: &Path, path: &str) -> Option<String> {
    let full = root.join(path);
    let name = full.strip_prefix(dir).ok()?;
    let name = name.to_string_lossy().replace('\\', "/");
    (source::is_program(&name) || name.ends_with(".loxl")).then_some(name)
}

fn is_commit(commit: &str) -> bool {
    commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit())
}

/// The paths a commit changed, below the project.
fn changed_paths(root: &Path, commit: &str) -> Result<String> {
    git(
        root,
        &[
            "diff-tree",
            "-r",
            "--no-commit-id",
            "--name-only",
            "--relative",
            commit,
        ],
    )
}

/// The source files a save changed, as they were before and after it.
pub fn edits(project: &Project, commit: &str) -> Result<Draft> {
    if !is_commit(commit) {
        bail!("not a save");
    }
    let root = &project.root;
    let dir = source::module_dir(project);
    let mut draft = Draft::default();
    for path in changed_paths(root, commit)?.lines() {
        let Some(name) = source_name(root, &dir, path) else {
            continue;
        };
        // a file that the commit made or deleted has one side only
        let at = |rev: &str| git(root, &["show", &format!("{rev}:./{path}")]).unwrap_or_default();
        let (before, after) = (at(&format!("{commit}^")), at(commit));
        draft.files.insert(name, Edit { before, after });
    }
    Ok(draft)
}

/// The source and the lockfile of a commit. `blobs` keeps what it read, for
/// the next commit: most files are the same.
pub fn at(
    project: &Project,
    commit: &str,
    blobs: &mut HashMap<String, String>,
) -> Result<(BTreeMap<String, String>, Option<String>)> {
    let root = &project.root;
    let dir = source::module_dir(project);
    let tree = git(root, &["ls-tree", "-r", "-z", commit, "--", "."])?;
    let mut files = BTreeMap::new();
    let mut lock = None;
    for entry in tree.split('\0') {
        // <mode> blob <hash>\t<path>
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        let Some(hash) = meta.split(' ').nth(2) else {
            continue;
        };
        let name = source_name(root, &dir, path);
        if name.is_none() && root.join(path) != project.lock {
            continue;
        }
        if !blobs.contains_key(hash) {
            blobs.insert(hash.into(), git(root, &["cat-file", "blob", hash])?);
        }
        let text = blobs[hash].clone();
        match name {
            Some(name) => drop(files.insert(name, text)),
            None => lock = Some(text),
        }
    }
    Ok((files, lock))
}

/// The edits that take a save back.
pub fn undo(project: &Project, commit: &str) -> Result<Draft> {
    if !is_commit(commit) {
        bail!("not a save");
    }
    let root = &project.root;
    let dir = source::module_dir(project);
    let mut draft = Draft::default();
    for path in changed_paths(root, commit)?.lines() {
        let Some(name) = source_name(root, &dir, path) else {
            continue;
        };
        let (full, program) = (root.join(path), source::is_program(&name));
        let after = git(root, &["show", &format!("{commit}:./{path}")])?;
        let before = git(root, &["show", &format!("{commit}^:./{path}")])?;
        if std::fs::read_to_string(&full).ok().as_ref() != Some(&after) {
            bail!("{path} changed since. Undo the later change first.");
        }
        draft.files.insert(
            name,
            Edit {
                after: if program {
                    before
                } else {
                    moods::undo_renames(&before, &after)?
                },
                before: after,
            },
        );
    }
    if draft.files.is_empty() {
        bail!("This save changed no source");
    }
    Ok(draft)
}

/// The subject of a save's commit.
pub fn subject(project: &Project, commit: &str) -> Result<String> {
    Ok(git(&project.root, &["log", "-1", "--format=%s", commit])?
        .trim()
        .to_string())
}
