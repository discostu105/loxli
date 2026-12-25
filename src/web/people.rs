//! The users and groups that the sets of the source name. They are made and
//! changed outside the source, so it has to follow when one gets another name
//! or is deleted.

use std::path::Path;

use anyhow::{Context, Result};
use loxone_config::LoxoneDoc;
use loxone_config::Project;
use loxone_config::access::PrincipalKind;
use loxone_config::logic::{AccessItem, Item, Module};

use super::settings::titles;
use super::workspace::{Draft, Workspace};
use crate::custom_changes::{self, CustomFiles};

/// A set of the source that names somebody who changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Followed {
    pub uuid: String,
    pub set: String,
    /// What the source has to say now, or that they are gone
    pub name: Option<String>,
}

/// Let sets follow the users and groups they name. Returns what it changed,
/// and marks the files it changed.
fn follow(
    files: &mut [(String, Module)],
    before: &LoxoneDoc,
    after: &LoxoneDoc,
) -> Vec<(usize, Followed)> {
    let [users, groups] = ["User", "UserGroup"].map(|t| (titles(before, t), titles(after, t)));
    let mut out = Vec::new();
    for (at, (_, m)) in files.iter_mut().enumerate() {
        for item in &mut m.items {
            let Item::Access(set) = item else { continue };
            let name = set.name.clone();
            set.body.retain_mut(|line| {
                let AccessItem::Grant(g) = line else {
                    return true;
                };
                let (was, is) = match g.kind {
                    PrincipalKind::User => &users,
                    PrincipalKind::Group => &groups,
                };
                let mut called = was.iter().filter(|(_, title)| **title == g.principal);
                // two with one name: the compiler asks for other names
                let (Some((uuid, _)), None) = (called.next(), called.next()) else {
                    return true;
                };
                let new = is.get(uuid);
                if new == Some(&g.principal) {
                    return true;
                }
                out.push((
                    at,
                    Followed {
                        uuid: uuid.clone(),
                        set: name.clone(),
                        name: new.cloned(),
                    },
                ));
                if let Some(new) = new {
                    g.principal.clone_from(new);
                }
                new.is_some()
            });
        }
    }
    out
}

/// The project's program, and the same with what the app changed.
fn programs(project: &Project, app: &CustomFiles) -> Result<(LoxoneDoc, LoxoneDoc)> {
    let bytes = std::fs::read(&project.base)
        .with_context(|| format!("Cannot read the base {}", project.base.display()))?;
    let before = LoxoneDoc::parse(&bytes)?;
    let mut after = before.clone();
    custom_changes::fold_app_owned(&mut after, app);
    Ok((before, after))
}

/// The sets of the source that name somebody.
pub fn sets_with(
    project_file: &Path,
    draft: &Draft,
    kind: PrincipalKind,
    title: &str,
) -> Result<Vec<String>> {
    let ws = Workspace::open(project_file, draft)?;
    let mut out = Vec::new();
    for (_, m) in ws.fragments()? {
        for item in m.items {
            let Item::Access(set) = item else { continue };
            let names = |line: &AccessItem| matches!(line, AccessItem::Grant(g) if g.kind == kind && g.principal == title);
            if set.body.iter().any(names) {
                out.push(set.name);
            }
        }
    }
    Ok(out)
}

/// What the source has to change when it takes over what the app changed.
pub fn to_follow(project_file: &Path, app: &CustomFiles) -> Result<Vec<Followed>> {
    let ws = Workspace::open(project_file, &Draft::default())?;
    let (before, after) = programs(&ws.project, app)?;
    let found = follow(&mut ws.fragments()?, &before, &after);
    Ok(found.into_iter().map(|(_, f)| f).collect())
}

/// The draft, with the names that the program has after it takes over what the
/// app changed.
pub fn followed(project_file: &Path, draft: &Draft, app: &CustomFiles) -> Result<Draft> {
    let mut ws = Workspace::open(project_file, draft)?;
    let (before, after) = programs(&ws.project, app)?;
    let mut files = ws.fragments()?;
    let found = follow(&mut files, &before, &after);
    for (at, _) in found {
        let (name, m) = &files[at];
        ws.files.insert(name.clone(), m.to_text());
    }
    Ok(ws.draft())
}
