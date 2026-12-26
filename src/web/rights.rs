//! Who sees a block in the app, and from where.

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result, bail};
use loxone_config::LoxoneDoc;
use loxone_config::access::{AccessModel, Permission, PrincipalKind, UiLevel};
use loxone_config::logic::{AccessGrant, RightKind};
use loxone_config::xml::Element;
use serde::{Deserialize, Serialize};

use super::changes::{Group, Said};
use super::guard::{self, Meant};
use super::parts::Parts;
use super::settings::{assigned, element};
use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;

/// What comes before the block in the title of such a change. Its lines name
/// people.
pub const WHO_SEES: &str = "Who sees ";

/// From where somebody may see and use a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Everywhere,
    /// In the network of the house
    Home,
    /// Outside of it
    Away,
    Never,
}

impl Level {
    fn of(l: UiLevel) -> Level {
        match l {
            UiLevel::Both => Level::Everywhere,
            UiLevel::Internal => Level::Home,
            UiLevel::External => Level::Away,
            UiLevel::Denied => Level::Never,
        }
    }

    fn ui(self) -> UiLevel {
        match self {
            Level::Everywhere => UiLevel::Both,
            Level::Home => UiLevel::Internal,
            Level::Away => UiLevel::External,
            Level::Never => UiLevel::Denied,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Level::Everywhere => "everywhere",
            Level::Home => "only at home",
            Level::Away => "only away from home",
            Level::Never => "never",
        }
    }
}

/// A user or a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub kind: Kind,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    User,
    Group,
}

impl Kind {
    fn principal(self) -> PrincipalKind {
        match self {
            Kind::User => PrincipalKind::User,
            Kind::Group => PrincipalKind::Group,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Right {
    #[serde(flatten)]
    pub who: Person,
    pub level: Level,
}

/// Rights that a block has from its room or category.
#[derive(Debug, Serialize)]
pub struct Inherited {
    pub uuid: String,
    /// `room` or `category`
    pub kind: &'static str,
    pub name: String,
    pub rights: Vec<Right>,
}

#[derive(Debug, Serialize)]
pub struct Rights {
    /// Those of the block itself
    pub own: Vec<Right>,
    pub inherited: Vec<Inherited>,
    /// Everybody there is to choose
    pub people: Vec<Person>,
    /// Groups that see everything
    pub all: Vec<String>,
    pub editable: bool,
}

/// What holds the rights: a room and a category have a group for them.
fn holder<'a>(el: &'a Element, uuid: &'a str) -> &'a str {
    match el.attr("Type") {
        Some("Place" | "Category") => el.attr("RGR").unwrap_or(uuid),
        _ => uuid,
    }
}

/// Users and groups: which, its name, its rights.
fn everybody(m: &AccessModel) -> impl Iterator<Item = (Person, &[Permission])> {
    let person = |kind, name: &Option<String>| Person {
        kind,
        name: name.clone().unwrap_or_default(),
    };
    let groups = (m.groups.iter())
        .filter(|g| !matches!(g.kind.as_deref(), Some("3" | "4")))
        .map(move |g| (person(Kind::Group, &g.title), g.permissions.as_slice()));
    let users =
        (m.users.iter()).map(move |u| (person(Kind::User, &u.title), u.permissions.as_slice()));
    groups.chain(users)
}

/// The rights on an object.
fn on(m: &AccessModel, target: &str) -> Vec<Right> {
    everybody(m)
        .filter_map(|(who, rights)| {
            let level = rights.iter().find(|p| p.target == target)?.level()?;
            Some(Right {
                who,
                level: Level::of(level),
            })
        })
        .collect()
}

pub fn view(doc: &LoxoneDoc, el: &Element, uuid: &str, parts: Option<&Parts>) -> Rights {
    let m = AccessModel::read(doc);
    let (room, category) = assigned(el);
    let inherited = [("room", room), ("category", category)]
        .into_iter()
        .filter_map(|(kind, at)| {
            let (_, el) = element(doc, at?)?;
            Some(Inherited {
                uuid: at?.into(),
                kind,
                name: el.attr_decoded("Title")?.into_owned(),
                rights: on(&m, holder(el, at?)),
            })
        })
        .collect();
    let mut people: Vec<Person> = everybody(&m).map(|(p, _)| p).collect();
    // a name that two have does not say which
    let every = people.clone();
    people.retain(|p| !p.name.is_empty() && every.iter().filter(|x| *x == p).count() == 1);
    people.sort_by_key(|p| (p.kind == Kind::User, p.name.to_lowercase()));
    Rights {
        own: on(&m, holder(el, uuid)),
        inherited,
        people,
        all: (m.groups.iter())
            .filter(|g| g.kind.as_deref() == Some("4"))
            .filter_map(|g| g.title.clone())
            .collect(),
        editable: parts.is_some_and(|p| p.reachable(uuid) && !p.rights_shared(uuid)),
    }
}

/// Say who sees a block. `rights` are all it has.
pub fn edit(ws: &mut Workspace, c: &Compiled, uuid: &str, rights: &[Right]) -> Result<()> {
    let (typ, el) = element(&c.doc, uuid).context("The Miniserver does not have this")?;
    if !RightKind::Permissions.takes(&typ) {
        bail!("The app does not show this");
    }
    let logic = Logic::parse(&c.doc.to_bytes())?;
    let mut parts = Parts::new(ws, c, &logic)?;
    if !parts.reachable(uuid) {
        bail!("loxli cannot change this here. Change it in the source.");
    }
    if parts.rights_shared(uuid) {
        bail!("Its template says who sees it. Change it in the source.");
    }
    let now = view(&c.doc, el, uuid, Some(&parts));
    for (i, r) in rights.iter().enumerate() {
        if !now.people.contains(&r.who) {
            bail!("There is no single {}", r.who.name);
        }
        if rights[..i].iter().any(|x| x.who == r.who) {
            bail!("{} is there twice", r.who.name);
        }
    }
    let same = |a: &[Right], b: &[Right]| a.len() == b.len() && a.iter().all(|r| b.contains(r));
    if same(&now.own, rights) {
        return Ok(());
    }
    let grants = (rights.iter())
        .map(|r| AccessGrant {
            kind: r.who.kind.principal(),
            principal: r.who.name.clone(),
            schedule: None,
            level: r.level.ui(),
            comment: None,
        })
        .collect();
    parts.permit(uuid, grants)?;
    parts.store(ws);
    let after = ws.compile_after(c).context("This does not work")?;
    let target = holder(el, uuid).to_string();
    let allowed = Meant {
        access: [target.clone()].into(),
        ..Meant::default()
    };
    guard::only(&c.doc, &after.doc, &allowed)?;
    if !same(&on(&AccessModel::read(&after.doc), &target), rights) {
        bail!("loxli cannot set this here. Change it in the source.");
    }
    Ok(())
}

/// What a draft changes about who sees what.
pub fn changes(c: &Compiled, names: &HashMap<String, String>, covered: &mut Said) -> Vec<Group> {
    let (mut a, mut b) = (AccessModel::read(&c.base), AccessModel::read(&c.doc));
    if a == b {
        return Vec::new();
    }
    // a new name is no new right
    for g in &mut a.groups {
        if let Some(now) = b.group(&g.uuid) {
            g.title = now.title.clone();
        }
    }
    // what a group may do on the Miniserver is up to `groups`
    for m in [&mut a, &mut b] {
        let own: Vec<_> = m.groups.iter().map(|g| m.beyond_bits(g)).collect();
        for (g, own) in m.groups.iter_mut().zip(own) {
            g.permissions = own;
        }
    }
    // by what they are on
    type Seen = BTreeMap<String, Vec<Right>>;
    let seen = |m: &AccessModel| -> Seen {
        let mut out = Seen::new();
        for (who, rights) in everybody(m) {
            for p in rights {
                if let Some(level) = p.level() {
                    out.entry(p.target.clone()).or_default().push(Right {
                        who: who.clone(),
                        level: Level::of(level),
                    });
                }
            }
        }
        out
    };
    let (a, b) = (seen(&a), seen(&b));
    let mut out = Vec::new();
    for o in c.doc.objects() {
        let Some(el) = c.doc.element_at(&o.path) else {
            continue;
        };
        if o.block_type == "RightGroup" {
            continue;
        }
        let at = holder(el, &o.uuid);
        let none = Vec::new();
        let (was, is) = (a.get(at).unwrap_or(&none), b.get(at).unwrap_or(&none));
        let level =
            |all: &[Right], who: &Person| all.iter().find(|r| r.who == *who).map(|r| r.level);
        let mut lines = Vec::new();
        for r in is {
            match level(was, &r.who) {
                Some(l) if l == r.level => {}
                Some(l) => lines.push(format!(
                    "{} sees it: {} → {}",
                    r.who.name,
                    l.words(),
                    r.level.words()
                )),
                None => lines.push(format!("{} sees it: {}", r.who.name, r.level.words())),
            }
        }
        for r in was.iter().filter(|r| level(is, &r.who).is_none()) {
            lines.push(format!("{}: no right of its own any more", r.who.name));
        }
        if lines.is_empty() {
            continue;
        }
        let title = (names.get(&o.uuid).or(o.title.as_ref()))
            .cloned()
            .unwrap_or_default();
        out.push(Group {
            subject: format!("{WHO_SEES}{title}"),
            title: format!("{WHO_SEES}{title}"),
            to: Some(format!("/config/{}", o.uuid)),
            at: Some(o.uuid.clone()),
            lines,
            about: Vec::new(),
        });
    }
    // the diff has these by who has them
    let ids = |m: &AccessModel| -> Vec<String> {
        (m.users.iter().map(|u| u.uuid.clone()))
            .chain(m.groups.iter().map(|g| g.uuid.clone()))
            .collect()
    };
    for id in ids(&AccessModel::read(&c.doc)) {
        covered.params.push((id, "UI rights".into()));
    }
    out
}
