//! Write what the app changed in a block into source, for
//! [`super::merge_rules`]: its title, parameters, settings, room, category and
//! switching times.
//!
//! Three ways, as for a rule: what the base had, what runs, and what the
//! source says. A value only the app changed goes into the statement that says
//! it. One the source changed as well, or takes from a constant, stops the
//! merge. What cannot be written here stays a change of what the source owns;
//! the merge names it and stops. A last check of the merge compiles the source
//! and compares it with what runs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::ast::{
    ArgItem, Attr, AttrDecl, Binding, BindingKind, BlockDecl, Item, Module, RULE_BLOCK_TYPE,
    ScheduleItem, SetDecl, Value, duration_value,
};
use super::rule_merge::new_connector;
use super::schedule;
use crate::diff::{DocDiff, ParamChange, PlacementChange, Rename};
use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::lock::Lockfile;
use crate::xml::Element;

/// The key prefix of a timer's switching times in a [`DocDiff`].
pub(super) const TIMES: &str = "schedule ";

/// What went into the source.
#[derive(Default)]
pub(super) struct Written {
    /// Per declaration, its slug and what changed
    pub lines: Vec<(String, Vec<String>)>,
    /// The objects and the change they no longer own: `None` is all of a
    /// block, `Some` one key of an extern
    done: BTreeSet<(String, Option<String>)>,
}

impl Written {
    /// Whether the source now says the change `key` of the object `uuid`.
    pub(super) fn covers(&self, uuid: &str, key: &str) -> bool {
        let key = if key.starts_with(TIMES) { TIMES } else { key };
        self.done.contains(&(uuid.to_string(), None))
            || (self.done).contains(&(uuid.to_string(), Some(key.to_string())))
    }

    fn note(&mut self, slug: &str, line: String) {
        match self.lines.iter_mut().find(|(s, _)| s == slug) {
            Some((_, lines)) => lines.push(line),
            None => self.lines.push((slug.to_string(), vec![line])),
        }
    }
}

/// The files of a module: path, text, items.
pub(super) type Fragments = Vec<(PathBuf, String, Module)>;

/// The timers whose switching times the source writes, by UUID.
pub(super) fn claimed_timers(module: &Module, lock: &Lockfile) -> BTreeSet<String> {
    let expanded = module.expand();
    let module = expanded.as_ref().unwrap_or(module);
    (module.schedule_claims())
        .filter_map(|c| uuid_of(lock, &c.slug))
        .collect()
}

/// The device numbers the source says ([`crate::settings::IDENTITY`]), each
/// with the UUID of its device.
pub(super) fn said_numbers(module: &Module, lock: &Lockfile) -> BTreeSet<(String, String)> {
    let expanded = module.expand();
    let module = expanded.as_ref().unwrap_or(module);
    let sets = module.sets().map(|s| (&s.target.slug, &s.target.port));
    let args = (module.blocks()).flat_map(|b| b.params().map(move |(port, _)| (&b.slug, port)));
    let ports = crate::settings::IDENTITY.map(|(_, name)| name);
    (sets.map(|(slug, port)| (slug, port.as_str())).chain(args))
        .filter(|(_, port)| ports.contains(port))
        .filter_map(|(slug, port)| Some((uuid_of(lock, slug)?, port.to_string())))
        .collect()
}

fn uuid_of(lock: &Lockfile, slug: &str) -> Option<String> {
    (lock.objects.get(slug).map(|o| &o.uuid))
        .or_else(|| lock.externals.get(slug).map(|e| &e.uuid))
        .cloned()
}

/// Put the changes of the app into `fragments`.
pub(super) fn write_settings(
    fragments: &mut Fragments,
    base: &LoxoneDoc,
    live: &LoxoneDoc,
    lock: &Lockfile,
    changes: &DocDiff,
) -> Result<Written> {
    let mut out = Written::default();
    let slugs: BTreeMap<&str, &str> = (lock.objects.iter())
        .map(|(s, o)| (o.uuid.as_str(), s.as_str()))
        .chain(
            lock.externals
                .iter()
                .map(|(s, e)| (e.uuid.as_str(), s.as_str())),
        )
        .collect();
    let cx = Cx {
        base,
        live,
        lock,
        slugs,
        whole: Module::from_fragments(fragments.iter().map(|(_, _, m)| m.clone())),
    };
    cx.blocks(fragments, changes, &mut out)?;
    for p in &changes.param_changes {
        if !p.port_key.starts_with(TIMES) {
            cx.assignment(fragments, p, &mut out)?;
        }
        if crate::settings::is_identity(&p.block_type, &p.port_key) {
            cx.identity(fragments, p, &mut out)?;
        }
    }
    for p in &changes.placements {
        cx.placement(fragments, p, &mut out)?;
    }
    for r in &changes.renamed {
        cx.title_claim(fragments, r, &mut out)?;
    }
    let timers: BTreeSet<&str> = (changes.param_changes.iter())
        .filter(|p| p.port_key.starts_with(TIMES))
        .map(|p| p.object_uuid.as_str())
        .collect();
    for uuid in timers {
        cx.times(fragments, uuid, &mut out)?;
    }
    Ok(out)
}

struct Cx<'a> {
    base: &'a LoxoneDoc,
    live: &'a LoxoneDoc,
    lock: &'a Lockfile,
    slugs: BTreeMap<&'a str, &'a str>,
    whole: Module,
}

/// Both sides changed the same.
fn conflict(what: &str) -> Error {
    Error::Compile(format!(
        "{what} changed both in the app and in source since the base. Push or revert the source \
         change first, or change it in the app to match"
    ))
}

fn element<'a>(doc: &'a LoxoneDoc, uuid: &str) -> Option<&'a Element> {
    let o = doc.objects().into_iter().find(|o| o.uuid == uuid)?;
    doc.element_at(&o.path)
}

/// The value of a parameter that is one, and no reference.
fn constant<'a>(d: &'a BlockDecl, port: &str) -> Option<&'a Value> {
    d.params()
        .find(|(p, v)| *p == port && !matches!(v, Value::Ref(_) | Value::Port(_)))
        .map(|(_, v)| v)
}

/// `v` as the program holds it: a device's number has no colons there.
fn stored(p: &ParamChange, v: &Value) -> Option<String> {
    if super::taxonomy::decodes(&p.block_type, &p.port_key) {
        return super::taxonomy::encode(&p.port_key, v).ok();
    }
    let text = v.literal()?.into_owned();
    if crate::settings::is_identity(&p.block_type, &p.port_key) {
        return crate::settings::encode_identity(&p.port_key, &text).ok();
    }
    Some(text)
}

fn shown(v: Option<&Value>) -> String {
    v.map_or("none".into(), Value::to_string)
}

impl Cx<'_> {
    /// The declarations of the blocks the app changed.
    fn blocks(&self, fragments: &mut Fragments, d: &DocDiff, out: &mut Written) -> Result<()> {
        let managed: BTreeMap<&str, &str> = (self.lock.objects.iter())
            .map(|(s, o)| (o.uuid.as_str(), s.as_str()))
            .collect();
        let changed: BTreeSet<String> = (d.param_changes.iter())
            .filter(|p| p.port_key != crate::diff::SERIAL && !p.port_key.starts_with(TIMES))
            .filter(|p| !new_connector(self.lock, &p.object_uuid, &p.block_type, &p.port_key))
            .map(|p| (&p.object_uuid, &p.block_type))
            .chain(d.renamed.iter().map(|r| (&r.uuid, &r.block_type)))
            .filter(|(u, t)| *t != RULE_BLOCK_TYPE && managed.contains_key(u.as_str()))
            .map(|(u, _)| u.clone())
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        let was = super::decompile::declared(self.base, &changed);
        let is = super::decompile::declared(self.live, &changed);
        let items = fragments.iter_mut().flat_map(|(_, _, m)| &mut m.items);
        for item in items {
            let Item::Block(decl) = item else { continue };
            let Some(uuid) = self.lock.objects.get(&decl.slug).map(|o| &o.uuid) else {
                continue;
            };
            let (Some(was), Some(is)) = (was.get(uuid), is.get(uuid)) else {
                continue;
            };
            let titles = d.renamed.iter().find(|r| r.uuid == *uuid);
            self.block(decl, was, is, titles, out)?;
            out.done.insert((uuid.clone(), None));
        }
        Ok(())
    }

    /// Whether `port` came with a newer block version ([`new_connector`]).
    fn brought(&self, decl: &BlockDecl, port: &str) -> bool {
        let ty = &decl.block_type;
        let object = self.lock.objects.get(&decl.slug);
        crate::connectors::builtin(ty).is_some_and(|specs| {
            (specs.iter()).any(|s| {
                crate::port_names::name_of(ty, s.key) == port
                    && object.is_some_and(|o| new_connector(self.lock, &o.uuid, ty, s.key))
            })
        })
    }

    fn block(
        &self,
        decl: &mut BlockDecl,
        was: &BlockDecl,
        is: &BlockDecl,
        titles: Option<&Rename>,
        out: &mut Written,
    ) -> Result<()> {
        let slug = decl.slug.clone();
        if let Some(Rename { from, to, .. }) = titles {
            let to = to.clone().unwrap_or_default();
            let says = decl.title.as_ref().unwrap_or(&slug);
            if *says != to {
                if Some(says) != from.as_ref() {
                    return Err(conflict(&format!("the title of `{slug}`")));
                }
                out.note(&slug, format!("title {says:?} → {to:?}"));
                decl.title = (to != slug).then_some(to);
            }
        }
        let ports: Vec<&str> =
            (is.params().chain(was.params()))
                .map(|(p, _)| p)
                .fold(Vec::new(), |mut all, p| {
                    if !all.contains(&p) {
                        all.push(p);
                    }
                    all
                });
        for port in ports {
            let (old, new) = (constant(was, port), constant(is, port));
            if old == new || self.brought(decl, port) {
                continue;
            }
            let at = decl
                .args
                .iter()
                .position(|a| matches!(a, ArgItem::Binding(b) if b.port == port));
            let says = at.map(|i| match &decl.args[i] {
                ArgItem::Binding(b) => &b.kind,
                ArgItem::Comment(_) => unreachable!("position found a binding"),
            });
            match says {
                Some(BindingKind::Param(v @ Value::Ref(_))) => {
                    return Err(Error::Compile(format!(
                        "the app changed `{port}` of `{slug}` from {} to {}, and the source takes \
                         it from the constant `{v}`. Change the source by hand",
                        shown(old),
                        shown(new)
                    )));
                }
                Some(BindingKind::Param(v)) if new.is_some_and(|n| n.literal() == v.literal()) => {
                    continue;
                }
                Some(BindingKind::Param(v)) if old.is_none_or(|o| o.literal() != v.literal()) => {
                    return Err(conflict(&format!("`{port}` of `{slug}`")));
                }
                Some(BindingKind::Param(_)) | None => {}
                // the constant below a wire: a compile keeps it as it is
                Some(_) => continue,
            }
            out.note(&slug, format!("{port}: {} → {}", shown(old), shown(new)));
            match (at, new) {
                (Some(i), Some(new)) => {
                    if let ArgItem::Binding(b) = &mut decl.args[i] {
                        b.kind = BindingKind::Param(new.clone());
                    }
                }
                (Some(i), None) => drop(decl.args.remove(i)),
                (None, Some(new)) => decl.args.push(ArgItem::Binding(Binding {
                    port: port.to_string(),
                    kind: BindingKind::Param(new.clone()),
                    comment: None,
                })),
                (None, None) => {}
            }
        }
        Ok(())
    }

    /// `<extern>.Port = value`.
    fn assignment(
        &self,
        fragments: &mut Fragments,
        p: &ParamChange,
        out: &mut Written,
    ) -> Result<()> {
        let Some(slug) = self.slugs.get(p.object_uuid.as_str()) else {
            return Ok(());
        };
        let port = crate::port_names::name_of(&p.block_type, &p.port_key);
        let Some(set) = sets(fragments).find(|s| s.target.slug == *slug && s.target.port == port)
        else {
            return Ok(());
        };
        let Some(to) = &p.to else { return Ok(()) };
        let new = (super::taxonomy::decodes(&p.block_type, &p.port_key))
            .then(|| super::taxonomy::decode(&p.port_key, to))
            .flatten()
            .or_else(|| duration_value(&p.block_type, &p.port_key, to))
            .unwrap_or_else(|| Value::from_literal(to));
        let says = stored(p, &set.value);
        if stored(p, &new).as_deref() != says.as_deref() {
            if says != p.from {
                return Err(conflict(&format!("`{slug}.{port}`")));
            }
            out.note(slug, format!("{port}: {} → {new}", set.value));
            set.value = new;
            set.bulk = None;
        }
        out.done
            .insert((p.object_uuid.clone(), Some(p.port_key.clone())));
        Ok(())
    }

    /// The number of a device in its declaration
    /// ([`crate::settings::IDENTITY`]).
    fn identity(
        &self,
        fragments: &mut Fragments,
        p: &ParamChange,
        out: &mut Written,
    ) -> Result<()> {
        let (Some(slug), Some(to)) = (self.slugs.get(p.object_uuid.as_str()), &p.to) else {
            return Ok(());
        };
        let decl = fragments
            .iter_mut()
            .flat_map(|(_, _, m)| &mut m.items)
            .find_map(|i| match i {
                Item::Block(b) if b.slug == *slug => Some(b),
                _ => None,
            });
        let value = decl.and_then(|d| {
            d.args.iter_mut().find_map(|a| match a {
                ArgItem::Binding(b) if b.port == p.port_key => match &mut b.kind {
                    BindingKind::Param(v) => Some(v),
                    _ => None,
                },
                _ => None,
            })
        });
        let Some(value) = value else { return Ok(()) };
        let says = stored(p, value);
        if says.as_ref() != Some(to) {
            if says != p.from {
                return Err(conflict(&format!("`{}` of `{slug}`", p.port_key)));
            }
            out.note(slug, format!("{}: {value} → {to:?}", p.port_key));
            *value = Value::Str(to.clone());
        }
        out.done
            .insert((p.object_uuid.clone(), Some(p.port_key.clone())));
        Ok(())
    }

    /// `<slug>.room = …` and `<slug>.category = …`.
    fn placement(
        &self,
        fragments: &mut Fragments,
        p: &PlacementChange,
        out: &mut Written,
    ) -> Result<()> {
        let attr = match p.attr {
            "room" => Attr::Room,
            _ => Attr::Category,
        };
        let (Some(slug), Some(to), Some(title)) =
            (self.slugs.get(p.object_uuid.as_str()), &p.to, &p.to_title)
        else {
            return Ok(());
        };
        let new = match self.slugs.get(to.as_str()) {
            Some(room) => Value::Ref((*room).to_string()),
            None => Value::Str(title.clone()),
        };
        let says = |v: &Value| match v {
            Value::Ref(room) => {
                (self.lock.objects.get(room).map(|o| &o.uuid))
                    .or_else(|| self.lock.externals.get(room).map(|e| &e.uuid))
                    == p.from.as_ref()
            }
            v => v.literal().as_deref() == p.from_title.as_deref(),
        };
        let line = format!(
            "{}: {} → {title:?}",
            p.attr,
            (p.from_title.as_ref()).map_or("none".into(), |t| format!("{t:?}"))
        );
        let done = (p.object_uuid.clone(), Some(p.attr.to_string()));
        for (_, _, m) in fragments.iter_mut() {
            for item in &mut m.items {
                if let Item::Attr(a) = item
                    && a.slug == *slug
                    && a.attr == attr
                {
                    if a.value != new {
                        if !says(&a.value) {
                            return Err(conflict(&format!("the {} of `{slug}`", p.attr)));
                        }
                        a.value = new;
                        a.bulk = None;
                        out.note(slug, line);
                    }
                    out.done.insert(done);
                    return Ok(());
                }
            }
        }
        // The block had none in source: a statement below its declaration.
        for (_, _, m) in fragments.iter_mut() {
            let at = m
                .items
                .iter()
                .position(|i| matches!(i, Item::Block(b) if b.slug == *slug));
            if let Some(at) = at {
                let item = Item::Attr(AttrDecl {
                    slug: (*slug).to_string(),
                    attr,
                    value: new,
                    comment: None,
                    bulk: None,
                });
                m.items.insert(at + 1, item);
                out.note(slug, line);
                out.done.insert(done);
                return Ok(());
            }
        }
        Ok(())
    }

    /// `<extern>.title = "…"`.
    fn title_claim(&self, fragments: &mut Fragments, r: &Rename, out: &mut Written) -> Result<()> {
        let (Some(slug), Some(to)) = (self.slugs.get(r.uuid.as_str()), &r.to) else {
            return Ok(());
        };
        for item in fragments.iter_mut().flat_map(|(_, _, m)| &mut m.items) {
            if let Item::Attr(a) = item
                && a.slug == *slug
                && a.attr == Attr::Title
            {
                let says = a.value.literal().map(|v| v.into_owned());
                if says.as_ref() != Some(to) {
                    if says != r.from {
                        return Err(conflict(&format!("the title of `{slug}`")));
                    }
                    out.note(slug, format!("title {} → {to:?}", a.value));
                    a.value = Value::Str(to.clone());
                    a.bulk = None;
                }
                out.done.insert((r.uuid.clone(), None));
            }
        }
        Ok(())
    }

    /// The `schedule` a timer takes its switching times from.
    fn times(&self, fragments: &mut Fragments, uuid: &str, out: &mut Written) -> Result<()> {
        let Some(slug) = self.slugs.get(uuid) else {
            return Ok(());
        };
        let Some(claim) = self.whole.schedule_claims().find(|c| c.slug == *slug) else {
            return Ok(());
        };
        let name = &claim.schedule;
        let (Some(was), Some(is)) = (element(self.base, uuid), element(self.live, uuid)) else {
            return Ok(());
        };
        let uuids: BTreeMap<String, String> = (self.slugs.iter())
            .map(|(u, s)| (s.to_string(), u.to_string()))
            .collect();
        let says = schedule::claimed_columns(self.live, &self.whole, claim, &uuids);
        let new = schedule::columns(is);
        let done = (uuid.to_string(), Some(TIMES.to_string()));
        if says.is_some() && says == new {
            out.done.insert(done);
            return Ok(());
        }
        if says.is_none() || says != schedule::columns(was) {
            return Err(conflict(&format!("the switching times of `{slug}`")));
        }
        let others = self.whole.schedule_claims().filter(|c| c.schedule == *name);
        if others.count() > 1 {
            return Err(Error::Compile(format!(
                "the app changed the switching times of `{slug}`, and other timers take theirs \
                 from `schedule {name}` too. Give `{slug}` a schedule of its own, or change the \
                 other timers in the app to match"
            )));
        }
        let modes: BTreeMap<&str, &str> = (self.slugs.iter())
            .filter(|(_, s)| !schedule::is_day(s))
            .map(|(u, s)| (*u, *s))
            .collect();
        let analog = is.attr("Analog") == Some("true");
        let lines = new.and_then(|new| schedule::lines(self.live, &new, analog, &modes));
        let Some(lines) = lines else { return Ok(()) };
        for item in fragments.iter_mut().flat_map(|(_, _, m)| &mut m.items) {
            let Item::Schedule(decl) = item else { continue };
            if decl.name != *name {
                continue;
            }
            let old: Vec<_> = decl.lines().cloned().collect();
            let bare = |l: &super::ast::ScheduleLine| super::ast::ScheduleLine {
                comment: None,
                ..l.clone()
            };
            for l in old.iter().filter(|l| !lines.contains(&bare(l))) {
                out.note(slug, format!("- {}", bare(l)));
            }
            for l in lines.iter().filter(|l| !old.iter().any(|o| bare(o) == **l)) {
                out.note(slug, format!("+ {l}"));
            }
            // whole-line comments above the times stay, and the one behind a
            // line that says the same
            let mut body: Vec<ScheduleItem> = (decl.body.iter())
                .take_while(|i| matches!(i, ScheduleItem::Comment(_)))
                .cloned()
                .collect();
            body.extend(lines.iter().map(|l| {
                let same = old.iter().find(|o| bare(o) == *l);
                ScheduleItem::Line(same.unwrap_or(l).clone())
            }));
            decl.body = body;
            out.done.insert(done);
            return Ok(());
        }
        Ok(())
    }
}

/// The value statements of all files.
fn sets(fragments: &mut Fragments) -> impl Iterator<Item = &mut SetDecl> {
    (fragments.iter_mut().flat_map(|(_, _, m)| &mut m.items)).filter_map(|i| match i {
        Item::Set(s) => Some(s),
        _ => None,
    })
}
