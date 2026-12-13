//! What each save changed, in the words of the Changes page. A save records
//! it. A save without a record is read from the git history once, in the
//! background.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use loxone_config::{Lockfile, Project};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::changes::Changes;
use super::save::{self, Save};
use super::workspace::{Compiled, Workspace};
use super::{App, moods};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    commit: String,
    /// `None`: loxli could not tell
    changes: Option<Value>,
    /// The controls and blocks it is about
    about: Vec<String>,
}

pub struct History {
    file: PathBuf,
    known: Mutex<HashMap<String, Record>>,
    /// Saves without a record are being read
    looking: AtomicBool,
}

impl History {
    pub fn open(file: PathBuf) -> History {
        let known = std::fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Record>(l).ok())
            .map(|r| (r.commit.clone(), r))
            .collect();
        History {
            file,
            known: Mutex::new(known),
            looking: AtomicBool::new(false),
        }
    }

    /// Keep what a save changed. `None`: loxli could not tell. That holds
    /// until the next start, when the reason may be gone.
    pub fn record(&self, commit: &str, changes: Option<&Changes>) {
        let record = Record {
            commit: commit.into(),
            changes: changes.map(|c| json!(c)),
            about: changes.map(about).unwrap_or_default(),
        };
        let mut known = self.known.lock().unwrap();
        known.insert(commit.into(), record);
        let lines: String = (known.values())
            .filter(|r| r.changes.is_some())
            .filter_map(|r| serde_json::to_string(r).ok())
            .map(|l| l + "\n")
            .collect();
        let stored = (self.file.parent())
            .map_or(Ok(()), loxone_client::private_file::create_dir_all)
            .and_then(|()| loxone_client::private_file::write(&self.file, lines.as_bytes()));
        if let Err(e) = stored {
            super::telemetry::log_warn!("loxli web: cannot write {}: {e}", self.file.display());
        }
    }

    fn knows(&self, commit: &str) -> bool {
        self.known.lock().unwrap().contains_key(commit)
    }

    /// The saves with what they changed. With `control`, only the saves that
    /// changed it, and only what they changed about it.
    pub fn view(&self, saves: Vec<Save>, control: Option<&str>) -> Vec<Value> {
        let known = self.known.lock().unwrap();
        let looking = self.looking.load(Ordering::Relaxed);
        (saves.into_iter())
            .filter_map(|s| {
                let record = known.get(&s.commit);
                let changes = match (record, control) {
                    (Some(r), Some(c)) if !r.about.iter().any(|a| a == c) => return None,
                    (Some(r), Some(c)) => r.changes.as_ref().map(|all| only(all, c)),
                    (r, None) => r.and_then(|r| r.changes.clone()),
                    // it may be about the control: it stays while it is read
                    (None, Some(_)) if looking => None,
                    (None, Some(_)) => return None,
                };
                let mut v = json!(s);
                v["changes"] = json!(changes);
                v["about"] = json!(record.map(|r| &r.about));
                // the page asks again
                v["pending"] = json!(record.is_none() && looking);
                Some(v)
            })
            .collect()
    }
}

/// The controls and blocks that changes are about.
fn about(c: &Changes) -> Vec<String> {
    let mut all: Vec<String> = (c.lights.iter().map(|l| l.uuid.clone()))
        .chain(
            c.groups
                .iter()
                .flat_map(|g| g.at.iter().chain(&g.about))
                .cloned(),
        )
        .chain(c.other_at.iter().flatten().cloned())
        .collect();
    all.sort();
    all.dedup();
    all
}

/// What changes say about one control.
fn only(changes: &Value, control: &str) -> Value {
    let list = |key: &str| changes[key].as_array().cloned().unwrap_or_default();
    let lights: Vec<Value> = (list("lights").into_iter())
        .filter(|l| l["uuid"] == control)
        .collect();
    let groups: Vec<Value> = (list("groups").into_iter())
        .filter(|g| {
            g["at"] == control
                || (g["about"].as_array()).is_some_and(|a| a.iter().any(|u| u == control))
        })
        .collect();
    let (other, other_at): (Vec<Value>, Vec<Value>) = (list("other").into_iter())
        .zip(list("other_at"))
        .filter(|(_, at)| at == control)
        .unzip();
    json!({"lights": lights, "groups": groups, "other": other, "other_at": other_at})
}

/// The source of a commit as a project, and its lockfile.
fn at(
    project_file: &Path,
    project: &Project,
    commit: &str,
    blobs: &mut HashMap<String, String>,
) -> Result<(Workspace, Option<Lockfile>)> {
    let (files, lock) = save::at(project, commit, blobs)?;
    let lock = lock
        .map(|text| serde_json::from_str::<Lockfile>(&text).context("the lockfile"))
        .transpose()?;
    Ok((Workspace::of(project_file, files)?, lock))
}

/// What a save changed, from the source before and after it. The program of
/// that time is gone, so the save is made again: the source before it is
/// compiled into the program of today, and the source after it on top of that.
fn derive(
    project_file: &Path,
    commit: &str,
    names: &HashMap<String, String>,
    blobs: &mut HashMap<String, String>,
) -> Result<Changes> {
    let project = Project::load(project_file)?;
    let (before, lock) = at(project_file, &project, &format!("{commit}^"), blobs)?;
    let before = before.compile_as(lock.unwrap_or_else(Lockfile::new), None)?;
    let (after, _) = at(project_file, &project, commit, blobs)?;
    let after = after.compile_as(before.lock, Some(before.doc.clone()))?;
    let both = Compiled {
        base: before.doc,
        doc: after.doc,
        lock: after.lock,
    };
    moods::changes(&both, names)
}

/// As many saves as one look reads. The pages ask again while it reads.
const BATCH: usize = 50;

/// Read what the saves without a record changed, in the background.
pub fn catch_up(app: &Arc<App>, saves: &[Save]) {
    let Some(project) = app.project.clone() else {
        return;
    };
    let missing: Vec<String> = (saves.iter())
        .filter(|s| !app.history.knows(&s.commit))
        .map(|s| s.commit.clone())
        .take(BATCH)
        .collect();
    if missing.is_empty() || app.history.looking.swap(true, Ordering::Relaxed) {
        return;
    }
    let names = super::names(app);
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let mut blobs = HashMap::new();
        // a save moves the program under the compiler: wait for the next look
        let saving = || app.saving.lock().unwrap().running;
        for commit in missing {
            if saving() {
                break;
            }
            let found = derive(&project, &commit, &names, &mut blobs);
            if saving() {
                break;
            }
            app.history.record(&commit, found.ok().as_ref());
        }
        app.history.looking.store(false, Ordering::Relaxed);
    });
}
