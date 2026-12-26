//! The project's source with the draft's edits on top, and what it compiles to.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use loxone_config::logic::{self, Item, Module};
use loxone_config::lsp::analysis;
use loxone_config::{Lockfile, LoxoneDoc, Project};
use serde::{Deserialize, Serialize};

use super::source;
use crate::custom_changes::{self, CustomFiles};

/// Unsaved edits.
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Draft {
    /// By file name
    pub files: BTreeMap<String, Edit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Edit {
    /// The file as it was when the edit began
    pub before: String,
    pub after: String,
}

impl Draft {
    /// The kept draft. An unreadable one is an error: it holds unsaved work.
    pub fn load(path: &Path) -> Result<Draft> {
        match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b)
                .with_context(|| format!("Cannot read the draft {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Draft::default()),
            Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
        }
    }

    pub fn store(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            loxone_client::private_file::create_dir_all(dir)?;
        }
        loxone_client::private_file::write(path, &serde_json::to_vec_pretty(self)?)
            .with_context(|| format!("Cannot write {}", path.display()))
    }
}

/// A file is not what the edit began from.
#[derive(Debug)]
pub struct Changed {
    pub name: String,
    /// Its text, as drafted or on disk
    pub now: String,
}

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} changed somewhere else.", self.name)
    }
}

impl std::error::Error for Changed {}

/// The draft with a new text of a `.loxl` file or C program. `expected` is the
/// text the edit began from; the error is [`Changed`] when the file says
/// something else by now. Does not compile it. Hold `App.busy` from reading
/// the draft to storing it.
pub fn write_file(
    project_file: &Path,
    draft: &Draft,
    name: &str,
    expected: &str,
    text: &str,
) -> Result<Draft> {
    let mut ws = Workspace::open(project_file, draft)?;
    let Some(now) = ws.files.get_mut(name) else {
        bail!("The project has no file {name}.");
    };
    if now != expected && now != text {
        return Err(Changed {
            name: name.into(),
            now: now.clone(),
        }
        .into());
    }
    *now = text.into();
    Ok(ws.draft())
}

/// A name a draft may make a file of: a `.loxl` file in the project's folder.
fn new_file(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    (name.strip_suffix(".loxl")).is_some_and(|stem| !stem.is_empty() && stem.chars().all(plain))
}

pub struct Workspace {
    pub project: Project,
    /// The files on disk
    disk: BTreeMap<String, String>,
    /// With the edits: the `.loxl` files and the C programs
    pub files: BTreeMap<String, String>,
    /// What the app changed and the base does not have yet
    app: CustomFiles,
}

/// The latest results of [`Workspace::compile`], which takes seconds for a
/// big house: the program as it is, and with the draft.
static COMPILED: Mutex<Vec<(u64, Arc<Compiled>)>> = Mutex::new(Vec::new());
const KEPT: usize = 4;

/// The UUIDs that the drafts' new objects got, by the project's lockfile. A
/// new block keeps its UUID, and with it its page, while the draft changes
/// and when it is saved.
static MINTED: Mutex<BTreeMap<PathBuf, Lockfile>> = Mutex::new(BTreeMap::new());

/// One at a time: several pages ask for the same.
static COMPILING: Mutex<()> = Mutex::new(());

pub struct Compiled {
    pub base: LoxoneDoc,
    pub doc: LoxoneDoc,
    pub lock: Lockfile,
}

impl Workspace {
    pub fn open(project_file: &Path, draft: &Draft) -> Result<Workspace> {
        let project = Project::load(project_file)?;
        let disk: BTreeMap<String, String> = source::project_files(&project)?
            .into_iter()
            .chain(source::programs(&project)?)
            .map(|f| (f.name, f.text))
            .collect();
        let mut files = disk.clone();
        for (name, edit) in &draft.files {
            // a running save has written the edit already
            let now = disk.get(name);
            let new = now.is_none() && edit.before.is_empty() && new_file(name);
            if now != Some(&edit.before) && now != Some(&edit.after) && !new {
                bail!(
                    "{name} changed on disk since you edited it here. Discard your changes to continue."
                );
            }
            files.insert(name.clone(), edit.after.clone());
        }
        Ok(Workspace {
            project,
            disk,
            files,
            app: Vec::new(),
        })
    }

    /// Compile as if the base had what the app changed.
    pub fn with_app(self, app: CustomFiles) -> Workspace {
        Workspace { app, ..self }
    }

    /// The project with the files of another time, such as an earlier save.
    pub fn of(project_file: &Path, files: BTreeMap<String, String>) -> Result<Workspace> {
        Ok(Workspace {
            project: Project::load(project_file)?,
            disk: files.clone(),
            files,
            app: Vec::new(),
        })
    }

    /// What differs from the disk.
    pub fn draft(&self) -> Draft {
        Draft {
            files: self
                .files
                .iter()
                .filter(|(name, text)| self.disk.get(*name) != Some(text))
                .map(|(name, text)| {
                    let edit = Edit {
                        before: self.disk.get(name).cloned().unwrap_or_default(),
                        after: text.clone(),
                    };
                    (name.clone(), edit)
                })
                .collect(),
        }
    }

    /// Take away new files that say nothing any more.
    pub fn drop_empty(&mut self) {
        let empty = |text: &str| {
            Module::parse_fragment(text)
                .is_ok_and(|m| (m.items.iter()).all(|i| matches!(i, Item::Page(_) | Item::Gap)))
        };
        let disk = &self.disk;
        self.files.retain(|name, text| {
            disk.contains_key(name) || source::is_program(name) || !empty(text)
        });
    }

    pub fn path(&self, name: &str) -> PathBuf {
        source::module_dir(&self.project).join(name)
    }

    /// Each file parsed, without resolving names across files.
    pub fn fragments(&self) -> Result<Vec<(String, Module)>> {
        self.files
            .iter()
            .filter(|(name, _)| !source::is_program(name))
            .map(|(name, text)| {
                let m = Module::parse_fragment(text).with_context(|| name.clone())?;
                Ok((name.clone(), m))
            })
            .collect()
    }

    /// The files that the source on disk loads. A comment that says
    /// `file("…")` loads nothing.
    fn named(&self) -> BTreeSet<PathBuf> {
        let named = RefCell::new(BTreeSet::new());
        for (name, text) in self.disk.iter() {
            if source::is_program(name) {
                continue;
            }
            let path = self.path(name);
            if let Ok(mut m) = Module::parse_fragment(text) {
                let dir = path.parent().unwrap_or(Path::new(""));
                let _ = m.load_files_with(dir, &|p| {
                    named.borrow_mut().insert(lexical(p));
                    Ok(String::new())
                });
            }
        }
        named.into_inner()
    }

    /// Reads the files of `file("…")` values. A draft can only name files in
    /// the folder of the source, so nobody reads other files of the computer
    /// in the browser. What the source on disk names is fine.
    pub fn reader(&self) -> analysis::Reader {
        let dir = lexical(&source::module_dir(&self.project));
        let named = self.named();
        Arc::new(move |p| {
            let p = lexical(p);
            let inside = |p: &Path, dir: &Path| {
                p.strip_prefix(dir).is_ok_and(|rest| {
                    rest.components()
                        .all(|c| !c.as_os_str().to_string_lossy().starts_with('.'))
                })
            };
            let refused = || {
                std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "not in the folder of the source",
                )
            };
            if named.contains(&p) {
                return logic::read_program(&p);
            }
            if !inside(&p, &dir) {
                return Err(refused());
            }
            // nor through a link that leads out of it
            let real = p.canonicalize()?;
            if !inside(&real, &dir.canonicalize()?) {
                return Err(refused());
            }
            logic::read_program(&real)
        })
    }

    pub fn module(&self) -> Result<Module> {
        let edited: BTreeMap<PathBuf, &String> = self
            .files
            .iter()
            .map(|(name, text)| (lexical(&self.path(name)), text))
            .collect();
        let read = self.reader();
        let mut fragments = Vec::new();
        for (name, mut m) in self.fragments()? {
            let path = self.path(&name);
            m.load_files_with(path.parent().unwrap_or(Path::new("")), &|p| match edited
                .get(&lexical(p))
            {
                Some(text) => Ok((*text).clone()),
                None => read(p),
            })
            .with_context(|| name)?;
            fragments.push(m);
        }
        Ok(Module::from_fragments(fragments))
    }

    /// Compile against the project's base. Writes nothing.
    pub fn compile(&self) -> Result<Arc<Compiled>> {
        self.compile_with(self.lock()?)
    }

    /// Compile a later version of what `c` is. What is new in both keeps its
    /// UUID, so that they can be compared.
    pub fn compile_after(&self, c: &Compiled) -> Result<Arc<Compiled>> {
        let saved = self.lock()?;
        let module = self.module()?;
        let mut lock = c.lock.clone();
        lock.rules.retain(|slug, _| {
            saved.rules.contains_key(slug) || module.rule_decls().any(|r| r.slug == *slug)
        });
        // what was never saved and is gone again needs no `removed`
        self.compile_with(lock).or_else(|_| self.compile())
    }

    /// Compile with the lockfile of another time, on top of `on` or else the
    /// project's base. Keeps nothing: it is asked once, and must not push out
    /// what the pages ask for all the time.
    pub fn compile_as(&self, mut lock: Lockfile, on: Option<LoxoneDoc>) -> Result<Compiled> {
        let p = &self.project;
        let base = match on {
            Some(doc) => doc,
            None => {
                let bytes = std::fs::read(&p.base)
                    .with_context(|| format!("Cannot read the base {}", p.base.display()))?;
                LoxoneDoc::parse(&bytes)?
            }
        };
        let module = self.module()?;
        let doc = crate::config_push::compile_module(p, &module, &base, &mut lock, false, None)?;
        Ok(Compiled { base, doc, lock })
    }

    fn lock(&self) -> Result<Lockfile> {
        let p = &self.project.lock;
        if p.exists() {
            Ok(Lockfile::load(p)?)
        } else {
            Ok(Lockfile::new())
        }
    }

    /// The lockfile that a save of this starts from, so that new objects get
    /// the UUIDs that `c` has.
    pub fn lock_to_save(&self, c: &Compiled) -> Result<Lockfile> {
        let lock = self.lock()?;
        let same = |new: &Lockfile| {
            (new.objects.iter())
                .filter(|(slug, _)| !lock.objects.contains_key(*slug))
                .all(|(slug, o)| (c.lock.objects.get(slug)).is_some_and(|x| x.uuid == o.uuid))
        };
        let new = self.minted(&lock, &self.module()?).filter(same);
        Ok(new.unwrap_or(lock))
    }

    /// `lock` with the UUIDs that new objects of the source got before, if
    /// there are any.
    fn minted(&self, lock: &Lockfile, module: &Module) -> Option<Lockfile> {
        let all = MINTED.lock().unwrap();
        let known = all.get(&self.project.lock)?;
        let expanded = module.expand().ok()?;
        let renamed = |slug: &str| {
            (module.items.iter()).any(|i| matches!(i, Item::Moved(m) if m.to == slug && lock.objects.contains_key(&m.from)))
        };
        let mut out = lock.clone();
        for b in expanded.blocks() {
            if !lock.objects.contains_key(&b.slug)
                && !renamed(&b.slug)
                && let Some(o) = known.objects.get(&b.slug)
                && o.block_type == b.block_type
                && !lock.removed.contains_key(&o.uuid)
            {
                out.objects.insert(b.slug.clone(), o.clone());
                if let Some(moods) = known.moods.get(&o.uuid) {
                    out.moods.insert(o.uuid.clone(), moods.clone());
                }
            }
        }
        for i in &module.items {
            if let Item::Page(p) = i
                && !lock.pages.contains_key(&p.title)
                && let Some(uuid) = known.pages.get(&p.title)
            {
                out.pages.insert(p.title.clone(), uuid.clone());
            }
        }
        (out != *lock).then_some(out)
    }

    /// Remember what `lock` has and the saved lockfile does not.
    fn remember(&self, lock: &Lockfile) -> Result<()> {
        let saved = self.lock()?;
        // one with another name now is not new
        let old: BTreeSet<&str> = (saved.objects.values().map(|o| o.uuid.as_str())).collect();
        let mut all = MINTED.lock().unwrap();
        let known = all.entry(self.project.lock.clone()).or_default();
        for (slug, o) in &lock.objects {
            if !o.expr_owned && !old.contains(o.uuid.as_str()) {
                known.objects.insert(slug.clone(), o.clone());
                if let Some(moods) = lock.moods.get(&o.uuid) {
                    known.moods.insert(o.uuid.clone(), moods.clone());
                }
            }
        }
        for (title, uuid) in &lock.pages {
            if !saved.pages.contains_key(title) {
                known.pages.insert(title.clone(), uuid.clone());
            }
        }
        Ok(())
    }

    fn compile_with(&self, lock: Lockfile) -> Result<Arc<Compiled>> {
        let p = &self.project;
        let module = self.module()?;
        let bytes = std::fs::read(&p.base)
            .with_context(|| format!("Cannot read the base {}", p.base.display()))?;
        // Debug covers the files a module loads, too.
        let mut key = std::hash::DefaultHasher::new();
        (format!("{p:?}{module:?}{lock:?}"), &bytes, &self.app).hash(&mut key);
        let key = key.finish();
        // the one used last comes first, so that the program as it is stays
        let known = |all: &mut Vec<(u64, Arc<Compiled>)>| {
            let at = all.iter().position(|(k, _)| *k == key)?;
            all[..=at].rotate_right(1);
            Some(all[0].1.clone())
        };
        if let Some(c) = known(&mut COMPILED.lock().unwrap()) {
            return Ok(c);
        }
        let _one = COMPILING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = known(&mut COMPILED.lock().unwrap()) {
            return Ok(c);
        }
        let mut base = LoxoneDoc::parse(&bytes)?;
        custom_changes::fold_app_owned(&mut base, &self.app);
        let compile = |mut lock: Lockfile| {
            crate::config_push::compile_module(p, &module, &base, &mut lock, false, None)
                .map(|doc| (doc, lock))
        };
        let (doc, lock) = match self.minted(&lock, &module) {
            Some(minted) => compile(minted).or_else(|_| compile(lock))?,
            None => compile(lock)?,
        };
        self.remember(&lock)?;
        let c = Arc::new(Compiled { base, doc, lock });
        let mut all = COMPILED.lock().unwrap();
        all.insert(0, (key, c.clone()));
        all.truncate(KEPT);
        Ok(c)
    }
}

/// A path without `.` and `..`.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => drop(out.pop()),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(dir: &Path) -> PathBuf {
        std::fs::create_dir(dir.join("pages")).unwrap();
        std::fs::write(dir.join("pages/a.loxl"), "a = Not()\n").unwrap();
        std::fs::write(dir.join("pages/a.c"), "int a;\n").unwrap();
        let toml = dir.join("lox.toml");
        std::fs::write(&toml, "base = \"b.Loxone\"\nmodule = \"pages\"\n").unwrap();
        toml
    }

    #[test]
    fn an_edit_begins_from_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let p = project(dir.path());
        let none = Draft::default();
        // source that does not compile is kept, too
        let one = write_file(&p, &none, "a.loxl", "a = Not()\n", "a = \n").unwrap();
        let two = write_file(&p, &one, "a.c", "int a;\n", "int b;\n").unwrap();
        assert_eq!(two.files["a.loxl"].after, "a = \n");
        assert_eq!(two.files["a.c"].before, "int a;\n");

        let e = write_file(&p, &two, "a.c", "int a;\n", "int c;\n").unwrap_err();
        assert_eq!(e.downcast_ref::<Changed>().unwrap().now, "int b;\n");
        // the same edit twice, as after a lost answer
        assert_eq!(
            write_file(&p, &two, "a.c", "int a;\n", "int b;\n").unwrap(),
            two
        );
        // back to what is on disk
        let back = write_file(&p, &two, "a.loxl", "a = \n", "a = Not()\n").unwrap();
        assert_eq!(back.files.keys().collect::<Vec<_>>(), ["a.c"]);
    }

    #[test]
    fn only_files_of_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let p = project(dir.path());
        for name in ["../lox.toml", "b.loxl", "/etc/passwd", "./a.loxl"] {
            let e = write_file(&p, &Draft::default(), name, "", "x").unwrap_err();
            assert!(e.to_string().contains("has no file"), "{name}: {e}");
        }
    }

    #[test]
    fn paths_without_dots() {
        assert_eq!(lexical(Path::new("/p/a/../b/./c.c")), Path::new("/p/b/c.c"));
    }
}
