//! Bring rules edited in the app into source (`loxli config merge`).
//!
//! The app saves a rule edit into the program file, so a download carries it.
//! A push compiles the module against that download, and a `rule` declaration
//! from before the edit would write the old rule back. [`merge_rules`] lifts
//! the rules the module declares from the live config, rewrites their
//! declarations, and checks that the module then compiles to the live config
//! byte for byte. Other live changes pass through when the source doesn't own
//! them (a plugin added in Loxone Config, say); a change to what the source
//! owns stops the merge.
//!
//! A title, a parameter, a setting, a room, a category or a switching time the
//! app changed goes into the source too: see [`super::settings_merge`].
//!
//! A replaced device has a new serial and is otherwise the old one. The source
//! finds its devices by serial, so the merge writes the new one into it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::ast::{
    ArgItem, BindingKind, Item, MatchSpec, Module, RULE_BLOCK_TYPE, RuleDecl, RuleItem, Value,
};
use super::compile::{CompileOptions, compile};
use super::settings_merge::{TIMES, Written, claimed_timers, said_numbers, write_settings};
use crate::diff::DocDiff;
use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::lock::Lockfile;

/// What [`merge_rules`] changes, verified, not yet written.
#[derive(Debug)]
pub struct RuleMerge {
    /// The module files whose text changes, with their new text
    pub files: Vec<(PathBuf, String)>,
    /// The lockfile after compiling into the live config
    pub lock: Lockfile,
    /// The compiled output: the live config, byte for byte
    pub out: Vec<u8>,
    /// Declarations rewritten from the live rule: `slug`, then what changed
    pub updated: Vec<(String, Vec<String>)>,
    /// Declarations of rules deleted in the app, removed from source
    pub removed: Vec<String>,
    /// Replaced devices the source finds by their serial
    pub devices: Vec<NewSerial>,
    /// The module changes the live config (source changes not pushed yet)
    pub source_ahead: bool,
    /// Settings of blocks and switching times the app changed, written into
    /// the source: the slug, then what changed
    pub settings: Vec<(String, Vec<String>)>,
    /// Rules of the live config that no declaration owns, by name (new in the
    /// app, say). The push keeps them as they are live.
    pub unmanaged: Vec<String>,
    /// Other live changes the source doesn't own, one line each: they pass
    /// through as live
    pub kept: Vec<String>,
}

/// A serial in the source that became another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSerial {
    /// What says it: the device's declaration, or the template instance it
    /// comes from
    pub slug: String,
    pub from: String,
    pub to: String,
}

impl RuleMerge {
    /// Whether the source changes at all.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// Lift the rules the module declares from `live`. `sources` are the module
/// files with their text, in module order; `base` is the config the lock was
/// compiled against. `opts.accept_version` is for `live`. Fails, with nothing to write, when live changed what the
/// source owns outside its rules, when a rule cannot be written as
/// source, or when the result does not compile to `live` byte for byte.
pub fn merge_rules(
    sources: &[(PathBuf, String)],
    base: &LoxoneDoc,
    live: &LoxoneDoc,
    lock: &Lockfile,
    opts: &CompileOptions,
) -> Result<RuleMerge> {
    merge(sources, base, live, lock, opts, false)
}

/// [`merge_rules`], but where live changed what the source owns, the source
/// wins: the output differs from `live` there, and a push overwrites it.
pub fn merge_rules_keeping_source(
    sources: &[(PathBuf, String)],
    base: &LoxoneDoc,
    live: &LoxoneDoc,
    lock: &Lockfile,
    opts: &CompileOptions,
) -> Result<RuleMerge> {
    merge(sources, base, live, lock, opts, true)
}

/// Whether the live config changed `key` of the object `uuid`.
fn changes_key(d: &DocDiff, uuid: &str, key: &str) -> bool {
    (d.param_changes.iter()).any(|p| p.object_uuid == uuid && p.port_key == key)
        || (d.placements.iter()).any(|p| p.object_uuid == uuid && p.attr == key)
        || key == "title" && d.renamed.iter().any(|r| r.uuid == uuid)
}

/// Devices whose serial changed since the base: the old one, the new one.
fn new_serials(changes: &DocDiff) -> Vec<(String, String)> {
    let serials = changes.param_changes.iter();
    serials
        .filter(|p| p.port_key == crate::diff::SERIAL)
        .filter_map(|p| Some((p.from.clone()?, p.to.clone()?)))
        .collect()
}

/// Put the new serials where the items say the old ones: at a device, and at
/// a template's argument one may come from. A constant cannot give one.
fn write_serials(items: &mut [Item], new: &[(String, String)], out: &mut Vec<NewSerial>) {
    let next = |old: &str| {
        (new.iter()
            .find(|(from, _)| crate::doc::same_serial(from, old)))
        .map(|(_, to)| to.clone())
    };
    let value = |slug: &str, v: &mut Value, out: &mut Vec<NewSerial>| {
        let (Value::Str(old) | Value::Number(old)) = &*v else {
            return;
        };
        let Some(to) = next(old) else { return };
        out.push(NewSerial {
            slug: slug.to_string(),
            from: old.clone(),
            to: to.clone(),
        });
        // a serial of digits only reads as a number
        *v = match to.bytes().all(|b| b.is_ascii_digit()) {
            true => Value::Number(to),
            false => Value::Str(to),
        };
    };
    for item in items {
        let instance = matches!(item, Item::Instance(_));
        match item {
            Item::Block(b) | Item::Instance(b) => {
                let device = crate::hardware::is_device(&b.block_type);
                for arg in &mut b.args {
                    if let ArgItem::Binding(arg) = arg
                        && let BindingKind::Param(v) = &mut arg.kind
                        && (instance || device && arg.port == "serial")
                    {
                        value(&b.slug, v, out);
                    }
                }
            }
            Item::Template(t) => write_serials(&mut t.body, new, out),
            Item::Extern(e) => {
                let says = match &mut e.match_spec {
                    MatchSpec::Serial(s) => Some(s),
                    _ => None,
                };
                for s in says.into_iter().chain(&mut e.device) {
                    if let Some(to) = next(s) {
                        out.push(NewSerial {
                            slug: e.slug.clone(),
                            from: std::mem::replace(s, to.clone()),
                            to,
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

fn merge(
    sources: &[(PathBuf, String)],
    base: &LoxoneDoc,
    live: &LoxoneDoc,
    lock: &Lockfile,
    opts: &CompileOptions,
    source_wins: bool,
) -> Result<RuleMerge> {
    let mut fragments = Vec::new();
    for (path, src) in sources {
        let m = Module::parse_fragment(src)
            .map_err(|e| Error::Compile(format!("{}: {e}", path.display())))?;
        fragments.push((path.clone(), src.clone(), m));
    }

    let changes = crate::diff::diff(base, live);
    let whole = Module::from_fragments(fragments.iter().map(|(_, _, m)| m.clone()));
    let timers = claimed_timers(&whole, lock);
    let numbers = said_numbers(&whole, lock);
    let written = match source_wins {
        true => Written::default(),
        false => write_settings(&mut fragments, base, live, lock, &changes)?,
    };
    let (kept_live, mut owned) = live_changes(&changes, base, lock, &timers, &numbers, &written);
    if !owned.is_empty() && !source_wins {
        let n = owned.len();
        owned.truncate(5);
        return Err(Error::Compile(format!(
            "the live config changed what the source owns since the base ({n} change(s), first: \
             {}). Review them with `loxli logic diff`, update the module, and run the merge again",
            owned.join("; ")
        )));
    }
    let serials = new_serials(&changes);

    let objects = live.objects();
    let rules: BTreeMap<&str, _> = objects
        .iter()
        .filter(|o| o.block_type == RULE_BLOCK_TYPE)
        .map(|o| (o.uuid.as_str(), o))
        .collect();
    let slug_of = |u: &str| -> Option<String> {
        lock.objects
            .iter()
            .find(|(_, lo)| lo.uuid == u)
            .map(|(s, _)| s.clone())
            .or_else(|| {
                lock.externals
                    .iter()
                    .find(|(_, le)| le.uuid == u)
                    .map(|(s, _)| s.clone())
            })
    };
    let uuid_of = |decl: &RuleDecl| -> Option<&String> {
        match decl.title {
            Some(_) => lock.rules.get(&decl.slug),
            None => lock.externals.get(&decl.slug).map(|e| &e.uuid),
        }
    };

    let lift = |doc: &LoxoneDoc, uuid: &str, decl: &RuleDecl| -> Option<Result<RuleDecl>> {
        let o = doc
            .objects()
            .into_iter()
            .find(|o| o.uuid == uuid && o.block_type == RULE_BLOCK_TYPE)?;
        let apc = doc
            .element_at(&o.path)
            .and_then(|el| el.attr_decoded("APC"))
            .map(|a| a.into_owned())
            .unwrap_or_default();
        Some(
            super::rule::lift(&decl.slug, &apc, doc, &slug_of)
                .map(|mut d| {
                    d.title = decl
                        .title
                        .as_ref()
                        .map(|_| o.title.clone().unwrap_or_default());
                    // The lock names a template's block `kueche_lc`; the
                    // source writes `kueche.lc`.
                    let mut items = [Item::Rule(d)];
                    whole.respell(&mut items);
                    let [Item::Rule(d)] = items else {
                        unreachable!("respell keeps the items")
                    };
                    d
                })
                .map_err(|why| {
                    Error::Compile(format!(
                        "`rule {}`: the rule cannot be written as source: {why}",
                        decl.slug
                    ))
                }),
        )
    };
    let conflict = |decl: &RuleDecl| {
        Error::Compile(format!(
            "`rule {}`: changed both in the app and in source since the base. Push or revert \
             the source change first, or edit the rule in the app to match",
            decl.slug
        ))
    };

    let mut new_lock = lock.clone();
    let mut owned = Vec::new();
    let mut taken = Vec::new();
    let mut updated = Vec::new();
    let mut removed = Vec::new();
    let mut devices = Vec::new();
    for (_, _, module) in &mut fragments {
        if !serials.is_empty() {
            write_serials(&mut module.items, &serials, &mut devices);
        }
        let mut kept = Vec::with_capacity(module.items.len());
        for item in std::mem::take(&mut module.items) {
            let Item::Rule(decl) = &item else {
                kept.push(item);
                continue;
            };
            let Some(uuid) = uuid_of(decl).cloned() else {
                // Not compiled yet: the push creates it.
                kept.push(item);
                continue;
            };
            owned.push(uuid.clone());
            // Three ways: what the base had, what the source says, what runs.
            let in_base = lift(base, &uuid, decl).transpose()?;
            let in_live = lift(live, &uuid, decl).transpose()?;
            let same = |a: &RuleDecl, b: &RuleDecl| rule_changes(a, b).is_empty();
            let live_moved = match (&in_base, &in_live) {
                (Some(b), Some(l)) => !same(b, l),
                (None, None) => false,
                _ => true,
            };
            if !live_moved {
                kept.push(item);
                continue;
            }
            let source_moved = in_base.as_ref().is_none_or(|b| !same(b, decl));
            match in_live {
                None => {
                    if source_moved || decl.title.is_none() {
                        return Err(conflict(decl));
                    }
                    new_lock.rules.remove(&decl.slug);
                    removed.push(decl.slug.clone());
                }
                Some(lifted) => {
                    let changes = rule_changes(decl, &lifted);
                    if changes.is_empty() {
                        kept.push(item);
                        continue;
                    }
                    if source_moved {
                        return Err(conflict(decl));
                    }
                    taken.push(uuid.clone());
                    updated.push((decl.slug.clone(), changes));
                    kept.push(Item::Rule(carry_comments(decl, lifted)));
                }
            }
        }
        module.items = kept;
    }

    let unmanaged = rules
        .values()
        .filter(|o| !owned.contains(&o.uuid))
        .map(|o| o.title.clone().unwrap_or_else(|| o.uuid.clone()))
        .collect();

    // Compile the module as `loxli logic compile` loads it: `file("…")` values read
    // relative to their fragment, instances classified across fragments.
    let load = |frags: Vec<(&PathBuf, &Module)>| -> Result<Module> {
        let mut loaded = Vec::new();
        for (path, m) in frags {
            let mut m = m.clone();
            m.load_files(path.parent().unwrap_or(std::path::Path::new(".")))?;
            loaded.push(m);
        }
        Ok(Module::from_fragments(loaded))
    };
    let original: Vec<Module> = sources
        .iter()
        .map(|(_, src)| Module::parse_fragment(src).expect("parsed above"))
        .collect();
    let old = load(
        sources
            .iter()
            .map(|(p, _)| p)
            .zip(original.iter())
            .collect(),
    )?;
    // `accept_version` is about live
    let base_opts = CompileOptions {
        accept_version: opts
            .accept_version
            .clone()
            .filter(|v| base.config_version().as_ref() == Some(v)),
        ..opts.clone()
    };
    let merged = load(fragments.iter().map(|(p, _, m)| (p, m)).collect())?;
    let doc = compile(live, &merged, &mut new_lock, opts)?;
    let out = doc.to_bytes();
    let in_sync = out == live.to_bytes();
    // A module that compiles to the live config has nothing left to push,
    // whatever a compile against the base gives (a block version this
    // release writes and the base's did not, say).
    let source_ahead = !in_sync
        && compile(base, &old, &mut lock.clone(), &base_opts)?.to_bytes() != base.to_bytes();
    if !in_sync && !source_ahead && !source_wins {
        let d = crate::diff::diff(live, &doc);
        let what = if d.is_empty() {
            "the bytes differ".to_string()
        } else {
            first_lines(&d)
        };
        return Err(Error::Compile(format!(
            "after the merge the module does not compile to the live config ({what}); \
             nothing written"
        )));
    }
    // With source changes not pushed yet, each rule taken over must at least
    // compile to what runs.
    for uuid in &taken {
        let attrs = |d: &LoxoneDoc| {
            d.objects()
                .into_iter()
                .find(|o| &o.uuid == uuid)
                .and_then(|o| {
                    let el = d.element_at(&o.path)?;
                    Some(
                        ["Title", "APC", "STA"]
                            .map(|a| el.attr(a).map(str::to_string))
                            .to_vec(),
                    )
                })
        };
        if attrs(&doc) != attrs(live) {
            return Err(Error::Compile(format!(
                "after the merge the rule {uuid} does not compile to the live rule; nothing \
                 written"
            )));
        }
    }

    if source_ahead && !written.lines.is_empty() {
        let d = crate::diff::diff(live, &doc);
        let left = (d.param_changes.iter())
            .map(|p| (p.object_uuid.as_str(), p.port_key.as_str()))
            .chain((d.placements.iter()).map(|p| (p.object_uuid.as_str(), p.attr)))
            .chain(d.renamed.iter().map(|r| (r.uuid.as_str(), "title")))
            .find(|(u, key)| written.covers(u, key) && changes_key(&changes, u, key));
        if let Some((uuid, key)) = left {
            return Err(Error::Compile(format!(
                "after the merge `{key}` of {uuid} does not compile to the live value; nothing \
                 written"
            )));
        }
    }

    // The text must say what was compiled above: values of the app are in it.
    let mut files = Vec::new();
    for (path, src, m) in &fragments {
        let text = m.to_text();
        if *src == text {
            continue;
        }
        let reads = Module::parse_fragment(&text).ok();
        if reads.map(without_lines) != Some(without_lines(m.clone())) {
            return Err(Error::Compile(format!(
                "after the merge {} does not read back as it was checked; nothing written",
                path.display()
            )));
        }
        files.push((path.clone(), text));
    }
    Ok(RuleMerge {
        files,
        lock: new_lock,
        out,
        updated,
        removed,
        devices,
        source_ahead,
        unmanaged,
        kept: kept_live,
        settings: written.lines,
    })
}

/// The module without the line numbers of its bulk statements, which a changed
/// line above them moves.
fn without_lines(mut m: Module) -> Module {
    fn clear(items: &mut [Item]) {
        for item in items {
            match item {
                Item::Set(s) => s.bulk = None,
                Item::Attr(a) => a.bulk = None,
                Item::Template(t) => clear(&mut t.body),
                _ => {}
            }
        }
    }
    clear(&mut m.items);
    m
}

/// A connector a newer block version brought, on a managed block whose lock
/// entry does not know it yet: the compile takes it over. Any other value of a
/// managed block is the source's.
pub(super) fn new_connector(lock: &Lockfile, object: &str, block_type: &str, key: &str) -> bool {
    crate::connectors::builtin(block_type)
        .is_some_and(|specs| specs.iter().any(|s| s.key == key && s.since != 0))
        && (lock.objects.values()).any(|o| o.uuid == object && !o.ports.contains_key(key))
}

/// What changed between base and live outside the rules. Changes to objects
/// the source doesn't own pass through: the compile carries them over from
/// live, and they are returned first, as lines for the report. Second come
/// the changes the source owns: a managed block, its ports and wires, an
/// extern's claimed title, room, category or assigned port, an owned hardware
/// declaration, an extern removed, a page the compiler made.
fn live_changes(
    d: &DocDiff,
    base: &LoxoneDoc,
    lock: &Lockfile,
    timers: &BTreeSet<String>,
    numbers: &BTreeSet<(String, String)>,
    written: &Written,
) -> (Vec<String>, Vec<String>) {
    let is_rule = |t: &str| t == RULE_BLOCK_TYPE;
    // Managed blocks and every port they own.
    let mut managed: BTreeSet<&str> = BTreeSet::new();
    for o in lock.objects.values() {
        managed.insert(&o.uuid);
        managed.extend(o.ports.values().map(String::as_str));
    }
    let pages: BTreeSet<&str> = lock.pages.values().map(String::as_str).collect();
    let externs: BTreeMap<&str, &crate::lock::LockedExternal> = lock
        .externals
        .values()
        .map(|e| (e.uuid.as_str(), e))
        .collect();
    let owned = |u: &str| externs.get(u).is_some_and(|e| e.owned);
    let claimed = |u: &str| lock.attr_claims.contains_key(u);
    // Port UUIDs of the source's extern assignments (`x.Port = value`).
    let assigned = |object: &str, key: &str| -> bool {
        base.objects()
            .into_iter()
            .find(|o| o.uuid == object)
            .and_then(|o| base.element_at(&o.path))
            .is_some_and(|el| {
                crate::doc::ports(el)
                    .iter()
                    .any(|p| p.key == key && lock.set_originals.contains_key(&p.uuid))
            })
    };
    let extern_wire = |w: &crate::doc::WireView| {
        lock.extern_wires
            .iter()
            .any(|l| l.from == w.from_port && l.to == w.to_port)
    };

    let title_of = |u: &str| {
        (base.objects().into_iter())
            .find(|o| o.uuid == u)
            .and_then(|o| o.title)
    };

    let mut kept = Vec::new();
    let mut owned_changes = Vec::new();
    let mut sort = |source_owns: bool, line: String| {
        if source_owns {
            owned_changes.push(line);
        } else {
            kept.push(line);
        }
    };
    for o in d.added.iter().filter(|o| !is_rule(&o.block_type)) {
        sort(
            managed.contains(o.uuid.as_str()),
            format!("added {} {}", o.block_type, name(&o.title, &o.uuid)),
        );
    }
    for o in d.removed.iter().filter(|o| !is_rule(&o.block_type)) {
        let u = o.uuid.as_str();
        sort(
            managed.contains(u) || externs.contains_key(u) || pages.contains(u),
            format!("removed {} {}", o.block_type, name(&o.title, &o.uuid)),
        );
    }
    for r in d.renamed.iter().filter(|r| !is_rule(&r.block_type)) {
        let u = r.uuid.as_str();
        if written.covers(u, "title") {
            continue;
        }
        sort(
            managed.contains(u) || owned(u) || claimed(u) || pages.contains(u),
            format!(
                "renamed {} {:?} → {:?}",
                r.block_type,
                r.from.as_deref().unwrap_or(""),
                r.to.as_deref().unwrap_or("")
            ),
        );
    }
    for p in d.param_changes.iter().filter(|p| !is_rule(&p.block_type)) {
        let u = p.object_uuid.as_str();
        if p.port_key == crate::diff::SERIAL {
            // The source finds the device by it and cannot set it.
            sort(
                false,
                format!(
                    "{} {}: serial {} → {}",
                    p.block_type,
                    name(&title_of(u), u),
                    p.from.as_deref().unwrap_or("none"),
                    p.to.as_deref().unwrap_or("none")
                ),
            );
            continue;
        }
        // The number of a device in the source is one it was replaced by
        // earlier. Without one the live number stays.
        if crate::settings::is_identity(&p.block_type, &p.port_key)
            && !written.covers(u, &p.port_key)
        {
            sort(
                numbers.contains(&(u.to_string(), p.port_key.clone())),
                format!(
                    "{} {}: {} {} → {}",
                    p.block_type,
                    name(&title_of(u), u),
                    p.port_key,
                    p.from.as_deref().unwrap_or("none"),
                    p.to.as_deref().unwrap_or("none")
                ),
            );
            continue;
        }
        let new = new_connector(lock, u, &p.block_type, &p.port_key);
        if !new && written.covers(u, &p.port_key) {
            continue;
        }
        // Switching times stay as they are live unless a `schedule` says them.
        let times = p.port_key.starts_with(TIMES);
        sort(
            (times && timers.contains(u))
                || (managed.contains(u) && !times && !new)
                || owned(u)
                || assigned(u, &p.port_key),
            format!(
                "{} {} {}: {:?} → {:?}",
                p.block_type,
                p.object_uuid,
                p.port_key,
                p.from.as_deref().unwrap_or(""),
                p.to.as_deref().unwrap_or("")
            ),
        );
    }
    for p in d.placements.iter().filter(|p| !is_rule(&p.block_type)) {
        let u = p.object_uuid.as_str();
        if written.covers(u, p.attr) {
            continue;
        }
        sort(
            managed.contains(u) || owned(u) || claimed(u),
            format!(
                "{} {} {}",
                p.block_type,
                name(&p.title, &p.object_uuid),
                p.attr
            ),
        );
    }
    for (verb, wires) in [("added", &d.wires_added), ("removed", &d.wires_removed)] {
        for w in wires {
            sort(
                managed.contains(w.from_port.as_str())
                    || managed.contains(w.to_port.as_str())
                    || extern_wire(w),
                format!("wire {verb} {} → {}", w.from_port, w.to_port),
            );
        }
    }
    (kept, owned_changes)
}

fn name(title: &Option<String>, uuid: &str) -> String {
    match title {
        Some(t) if !t.is_empty() => format!("{t:?}"),
        _ => uuid.to_string(),
    }
}

fn first_lines(d: &DocDiff) -> String {
    let mut parts = Vec::new();
    if !d.added.is_empty() {
        parts.push(format!("{} added", d.added.len()));
    }
    if !d.removed.is_empty() {
        parts.push(format!("{} removed", d.removed.len()));
    }
    if let Some(p) = d.param_changes.first() {
        parts.push(format!(
            "{} param change(s), first {} {}",
            d.param_changes.len(),
            p.block_type,
            p.port_key
        ));
    }
    let wires = d.wires_added.len() + d.wires_removed.len();
    if wires > 0 {
        parts.push(format!("{wires} wire(s)"));
    }
    if parts.is_empty() {
        parts.push("renames, placements or access".into());
    }
    parts.join(", ")
}

/// What differs between a declaration and the one lifted from live, as
/// source lines (`- …`, `+ …`); empty when the two say the same.
fn rule_changes(old: &RuleDecl, new: &RuleDecl) -> Vec<String> {
    let mut out = Vec::new();
    if old.title != new.title {
        out.push(format!(
            "name {:?} → {:?}",
            old.title.as_deref().unwrap_or(""),
            new.title.as_deref().unwrap_or("")
        ));
    }
    let text = |d: &RuleDecl| -> Vec<String> {
        let bare = RuleDecl {
            slug: d.slug.clone(),
            title: None,
            body: d
                .stmts()
                .map(|s| {
                    RuleItem::Stmt(super::ast::RuleStmt {
                        kind: s.kind.clone(),
                        comment: None,
                    })
                })
                .collect(),
            comment: None,
            end_comment: None,
        };
        let m = Module {
            items: vec![Item::Rule(bare)],
        };
        m.to_text()
            .lines()
            .filter(|l| l.starts_with('\t'))
            .map(|l| l.trim().to_string())
            .collect()
    };
    let (a, b) = (text(old), text(new));
    if a != b {
        out.extend(
            a.iter()
                .filter(|l| !b.contains(l))
                .map(|l| format!("- {l}")),
        );
        out.extend(
            b.iter()
                .filter(|l| !a.contains(l))
                .map(|l| format!("+ {l}")),
        );
        if out.is_empty() || out.len() == usize::from(old.title != new.title) {
            out.push("statement order".into());
        }
    }
    out
}

/// The lifted declaration with the old one's comments: the header and `end`
/// comments, whole-line comments before the first statement, and the trailing
/// comment of each statement that stays the same.
fn carry_comments(old: &RuleDecl, mut new: RuleDecl) -> RuleDecl {
    new.comment = old.comment.clone();
    new.end_comment = old.end_comment.clone();
    let leading: Vec<RuleItem> = old
        .body
        .iter()
        .take_while(|i| matches!(i, RuleItem::Comment(_)))
        .cloned()
        .collect();
    for item in &mut new.body {
        if let RuleItem::Stmt(s) = item
            && let Some(o) = old.stmts().find(|o| o.kind == s.kind)
        {
            s.comment = o.comment.clone();
        }
    }
    new.body.splice(0..0, leading);
    new
}
