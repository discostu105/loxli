//! Where the source says what the editors change: the declaration of an
//! object, and the places that connect one object to another.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Context, Result, bail};
use loxone_config::access::PrincipalKind;
use loxone_config::logic::{
    AccessClaim, AccessDecl, AccessGrant, AccessItem, ArgItem, Attr, AttrDecl, Binding,
    BindingKind, BlockDecl, ExternDecl, Item, MatchSpec, Module, PortRef, RemovedDecl, RightKind,
    SetDecl, SetKind, TemplateDecl, TemplateParam, Value, ValueKind, WireDecl, groups,
};
use loxone_config::port_names::{default_output, key_or_raw, name_of};

use super::workspace::{Compiled, Workspace};
use crate::logic::Logic;

/// The source writes a template's block as `hall.lc`, the lockfile as `hall_lc`.
pub fn flat(slug: &str) -> String {
    slug.replace('.', "_")
}

/// Where the source declares an object.
#[derive(Debug, Clone, PartialEq)]
pub enum Decl {
    /// A block or `extern`: file and item
    Own { file: usize, item: usize },
    /// A block of a template: the instance, and the block's name in there
    Template {
        file: usize,
        item: usize,
        template: String,
        block: String,
    },
}

/// A statement that connects an output to an input.
#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    file: usize,
    item: usize,
    /// The argument; `None` for a `<-` statement
    arg: Option<usize>,
    /// The object connected, behind its references
    pub from: String,
    /// Its output: the port key
    pub out: String,
    /// The inputs it reaches: object and port key
    pub to: Vec<(String, String)>,
}

impl Site {
    /// Where the source says it: file and item
    pub fn at(&self) -> (usize, usize) {
        (self.file, self.item)
    }

    /// It is a statement of its own.
    pub fn is_statement(&self) -> bool {
        self.arg.is_none()
    }
}

pub struct Parts<'a> {
    logic: &'a Logic,
    pub files: Vec<(String, Module)>,
    uuids: HashMap<String, String>,
    /// What the source makes or owns
    managed: BTreeSet<String>,
    templates: BTreeMap<String, TemplateDecl>,
    touched: BTreeSet<usize>,
}

/// An argument that is one output, without logic.
fn output(kind: &BindingKind) -> Option<PortRef> {
    match kind {
        BindingKind::Wire(p) => Some(p.clone()),
        BindingKind::Param(Value::Ref(slug)) => Some(PortRef {
            slug: slug.clone(),
            port: String::new(),
        }),
        _ => None,
    }
}

impl<'a> Parts<'a> {
    pub fn new(ws: &Workspace, c: &Compiled, logic: &'a Logic) -> Result<Parts<'a>> {
        let files = ws.fragments()?;
        let uuids = (c.lock.objects.iter().map(|(s, o)| (s, &o.uuid)))
            .chain(c.lock.externals.iter().map(|(s, o)| (s, &o.uuid)))
            .map(|(s, u)| (flat(s), u.to_string()))
            .collect();
        let templates = files
            .iter()
            .flat_map(|(_, m)| &m.items)
            .filter_map(|i| match i {
                Item::Template(t) => Some((t.name.clone(), t.clone())),
                _ => None,
            })
            .collect();
        Ok(Parts {
            logic,
            files,
            uuids,
            managed: (c.lock.objects.values())
                .map(|o| o.uuid.to_string())
                .collect(),
            templates,
            touched: BTreeSet::new(),
        })
    }

    /// Write the files that changed.
    pub fn store(self, ws: &mut Workspace) {
        for (i, (name, m)) in self.files.into_iter().enumerate() {
            if self.touched.contains(&i) {
                ws.files.insert(name, m.to_text());
            }
        }
    }

    /// The number of a file.
    pub fn file(&self, name: &str) -> Option<usize> {
        self.files.iter().position(|(n, _)| n == name)
    }

    /// What a file says.
    pub fn items(&self, file: usize) -> Option<&[Item]> {
        self.files.get(file).map(|(_, m)| m.items.as_slice())
    }

    pub fn touch(&mut self, file: usize) -> &mut Module {
        self.touched.insert(file);
        &mut self.files[file].1
    }

    pub fn template(&self, name: &str) -> Option<&TemplateDecl> {
        self.templates.get(name)
    }

    /// The file and item that define a template.
    pub fn template_at(&self, name: &str) -> Option<(usize, usize)> {
        self.files.iter().enumerate().find_map(|(f, (_, m))| {
            m.items
                .iter()
                .position(|i| matches!(i, Item::Template(t) if t.name == name))
                .map(|i| (f, i))
        })
    }

    /// The instances of a template: file, item and name.
    pub fn instances(&self, template: &str) -> Vec<(usize, usize, String)> {
        let mut out = Vec::new();
        for (f, (_, m)) in self.files.iter().enumerate() {
            for (i, item) in m.items.iter().enumerate() {
                if let Item::Block(b) | Item::Instance(b) = item
                    && b.block_type == template
                {
                    out.push((f, i, b.slug.clone()));
                }
            }
        }
        out
    }

    pub fn uuid(&self, slug: &str) -> Option<&str> {
        self.uuids.get(&flat(slug)).map(String::as_str)
    }

    /// The object an output belongs to, behind aliases and references, and the
    /// output's port key.
    fn owner(&self, p: &PortRef) -> Option<(String, String)> {
        if p.port.is_empty() {
            let alias = self
                .files
                .iter()
                .flat_map(|(_, m)| &m.items)
                .find_map(|i| match i {
                    Item::Let(l) if l.name == p.slug => match &l.value {
                        Value::Port(p) => Some(p.clone()),
                        _ => None,
                    },
                    _ => None,
                });
            if let Some(p) = alias.filter(|a| a.slug != p.slug) {
                return self.owner(&p);
            }
        }
        if self.uuid(&p.slug).is_none()
            && let Some(inner) = self.output_of(p)
        {
            return self.owner(&inner);
        }
        let uuid = self.logic.resolve_center(self.uuid(&p.slug)?);
        let typ = self.type_of(uuid);
        let port = match p.port.as_str() {
            "" => default_output(typ).unwrap_or("Q"),
            port => port,
        };
        let out = key_or_raw(typ, port);
        Some((uuid.to_string(), out.to_string()))
    }

    /// The port in a template that an output of its instance stands for.
    fn output_of(&self, p: &PortRef) -> Option<PortRef> {
        let mut items = self.files.iter().flat_map(|(_, m)| &m.items);
        let t = items.find_map(|i| match i {
            Item::Block(b) | Item::Instance(b) if b.slug == p.slug => self.template(&b.block_type),
            _ => None,
        })?;
        let mut outputs = t.outputs.iter();
        let out = match p.port.as_str() {
            "" => outputs.next(),
            name => outputs.find(|o| o.name == name),
        }?;
        Some(PortRef {
            slug: format!("{}.{}", p.slug, out.port.slug),
            port: out.port.port.clone(),
        })
    }

    pub fn type_of(&self, uuid: &str) -> &str {
        self.logic.blocks.get(uuid).map_or("", |b| &b.typ)
    }

    /// The inputs an object's port name stands for.
    fn inputs(&self, slug: &str, port: &str) -> Vec<(String, String)> {
        let Some(uuid) = self.uuid(slug) else {
            return Vec::new();
        };
        vec![(
            uuid.to_string(),
            key_or_raw(self.type_of(uuid), port).to_string(),
        )]
    }

    /// The ports of a template's blocks that a parameter reaches.
    pub fn fed(&self, t: &TemplateDecl, param: &str) -> Vec<(String, String)> {
        let is = |p: &PortRef| p.slug == param && p.port.is_empty();
        let mut out = Vec::new();
        for i in &t.body {
            match i {
                Item::Block(b) | Item::Instance(b) => {
                    for x in b.bindings() {
                        if output(&x.kind).is_some_and(|p| is(&p)) {
                            out.push((b.slug.clone(), x.port.clone()));
                        }
                    }
                }
                Item::Wire(w) if is(&w.from) => out.push((w.to.slug.clone(), w.to.port.clone())),
                _ => {}
            }
        }
        out
    }

    fn reached(&self, b: &BlockDecl, port: &str) -> Vec<(String, String)> {
        match self.template(&b.block_type) {
            Some(t) => self
                .fed(t, port)
                .into_iter()
                .flat_map(|(block, port)| self.inputs(&format!("{}.{block}", b.slug), &port))
                .collect(),
            None => self.inputs(&b.slug, port),
        }
    }

    /// Every plain connection the source makes.
    pub fn sites(&self) -> Vec<Site> {
        let mut out = Vec::new();
        for (file, (_, m)) in self.files.iter().enumerate() {
            for (item, i) in m.items.iter().enumerate() {
                let mut site = |arg, from: Option<PortRef>, to: Vec<(String, String)>| {
                    if let Some((from, out_key)) = from.and_then(|p| self.owner(&p))
                        && !to.is_empty()
                    {
                        out.push(Site {
                            file,
                            item,
                            arg,
                            from,
                            out: out_key,
                            to,
                        });
                    }
                };
                match i {
                    Item::Extern(e) => {
                        for (n, a) in e.args.iter().enumerate() {
                            if let ArgItem::Binding(x) = a {
                                site(Some(n), output(&x.kind), self.inputs(&e.slug, &x.port));
                            }
                        }
                    }
                    Item::Block(b) | Item::Instance(b) => {
                        for (n, a) in b.args.iter().enumerate() {
                            if let ArgItem::Binding(x) = a {
                                site(Some(n), output(&x.kind), self.reached(b, &x.port));
                            }
                        }
                    }
                    Item::Wire(w) => site(
                        None,
                        Some(w.from.clone()),
                        self.inputs(&w.to.slug, &w.to.port),
                    ),
                    _ => {}
                }
            }
        }
        out
    }

    /// Take these connections out of the source.
    pub fn disconnect(&mut self, mut sites: Vec<Site>) {
        // from the end, so that the others stay where they are
        sites.sort_by_key(|s| std::cmp::Reverse((s.file, s.item, s.arg)));
        for s in sites {
            let m = self.touch(s.file);
            match (&mut m.items[s.item], s.arg) {
                (Item::Extern(ExternDecl { args, .. }), Some(a))
                | (Item::Block(BlockDecl { args, .. }), Some(a))
                | (Item::Instance(BlockDecl { args, .. }), Some(a)) => {
                    args.remove(a);
                }
                _ => {
                    m.items.remove(s.item);
                }
            }
        }
    }

    pub fn find(&self, uuid: &str) -> Option<Decl> {
        let is = |slug: &str| self.uuid(slug) == Some(uuid);
        for (file, (_, m)) in self.files.iter().enumerate() {
            for (item, i) in m.items.iter().enumerate() {
                match i {
                    Item::Extern(e) if is(&e.slug) => return Some(Decl::Own { file, item }),
                    Item::Block(b) | Item::Instance(b) => {
                        let Some(t) = self.template(&b.block_type) else {
                            if is(&b.slug) {
                                return Some(Decl::Own { file, item });
                            }
                            continue;
                        };
                        let block = t.body.iter().find_map(|i| match i {
                            Item::Block(x) | Item::Instance(x)
                                if is(&format!("{}.{}", b.slug, x.slug)) =>
                            {
                                Some(x.slug.clone())
                            }
                            _ => None,
                        });
                        if let Some(block) = block {
                            return Some(Decl::Template {
                                file,
                                item,
                                template: t.name.clone(),
                                block,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    fn slug_at(&self, file: usize, item: usize) -> Option<&str> {
        match &self.files[file].1.items[item] {
            Item::Extern(e) => Some(&e.slug),
            Item::Block(b) | Item::Instance(b) => Some(&b.slug),
            _ => None,
        }
    }

    /// The name of an object in the source.
    pub fn name_of(&self, uuid: &str) -> Option<String> {
        Some(match self.find(uuid)? {
            Decl::Own { file, item } => self.slug_at(file, item)?.to_string(),
            Decl::Template {
                file, item, block, ..
            } => format!("{}.{block}", self.slug_at(file, item)?),
        })
    }

    /// The name of an object in the source, which gets one if it has none.
    /// A new declaration goes into `file`.
    pub fn name(&mut self, uuid: &str, file: usize) -> Result<String> {
        if let Some(n) = self.name_of(uuid) {
            return Ok(n);
        }
        let b = self
            .logic
            .blocks
            .get(uuid)
            .context("The Miniserver does not have this")?;
        let words = format!("{} {}", b.device.as_deref().unwrap_or(""), b.title);
        let typ = b.typ.clone();
        Ok(self.declare(uuid, &typ, &words, file))
    }

    /// Declare an object of the program as an `extern` in `file`, named after `words`.
    pub fn declare(&mut self, uuid: &str, typ: &str, words: &str, file: usize) -> String {
        let slug = self.free(words);
        let item = Item::Extern(ExternDecl {
            slug: slug.clone(),
            block_type: typ.to_string(),
            match_spec: MatchSpec::Uuid(uuid.to_string()),
            room: None,
            category: None,
            device: None,
            args: Vec::new(),
            comment: None,
            close_comment: None,
        });
        self.uuids.insert(slug.clone(), uuid.to_string());
        self.append(file, vec![item]);
        slug
    }

    /// Write at the end of a file. A comment there is not about it.
    pub fn append(&mut self, file: usize, new: Vec<Item>) {
        let items = &mut self.touch(file).items;
        if matches!(items.last(), Some(Item::Comment(_))) {
            items.push(Item::Gap);
        }
        items.extend(new);
    }

    /// A name nothing has yet.
    pub fn free(&self, words: &str) -> String {
        let mut base = String::new();
        for ch in words.to_lowercase().chars() {
            match ch {
                'ä' => base.push_str("ae"),
                'ö' => base.push_str("oe"),
                'ü' => base.push_str("ue"),
                'ß' => base.push_str("ss"),
                c if c.is_ascii_alphanumeric() => base.push(c),
                _ if base.ends_with('_') => {}
                _ => base.push('_'),
            }
        }
        let base = base.trim_matches('_');
        let base = match base.chars().next() {
            Some(c) if c.is_ascii_alphabetic() => base.to_string(),
            _ => format!("x_{base}"),
        };
        let taken = |s: &str| {
            self.uuids.contains_key(s)
                || loxone_config::logic::valid_slug(s).is_err()
                || self.files.iter().any(|(_, m)| {
                    m.names_object(s)
                        || m.rule_decls().any(|r| r.slug == s)
                        || m.items.iter().any(|i| match i {
                            Item::Let(l) => l.name == s,
                            Item::Schedule(x) => x.name == s,
                            Item::Access(x) => x.name == s,
                            Item::Removed(RemovedDecl { slug, .. }) => slug == s,
                            _ => false,
                        })
                })
        };
        (1..)
            .map(|i| match i {
                1 => base.clone(),
                i => format!("{base}_{i}"),
            })
            .find(|s| !taken(s))
            .expect("unbounded")
    }

    /// Connect an output to an input (its port key).
    pub fn connect(&mut self, from: &str, output: &str, to: &str, key: &str) -> Result<()> {
        let port = name_of(self.type_of(to), key).to_string();
        let decl = match self.find(to) {
            Some(d) => d,
            None => {
                // next to what it comes from
                let file = match self.find(from) {
                    Some(Decl::Own { file, .. } | Decl::Template { file, .. }) => file,
                    None => self.files.len().saturating_sub(1),
                };
                if self.files.is_empty() {
                    bail!("The project has no source");
                }
                self.name(to, file)?;
                self.find(to).expect("just declared")
            }
        };
        let (Decl::Own { file, item } | Decl::Template { file, item, .. }) = decl;
        let source = PortRef {
            slug: self.name(from, file)?,
            port: output.to_string(),
        };
        let binding = |port: String| {
            ArgItem::Binding(Binding {
                port,
                kind: BindingKind::Wire(source.clone()),
                comment: None,
            })
        };
        let param = match &decl {
            Decl::Own { .. } => Some(port.clone()),
            Decl::Template {
                template, block, ..
            } => self.template(template).and_then(|t| {
                let only = [(block.clone(), port.clone())];
                t.params
                    .iter()
                    .filter(|p| matches!(p, TemplateParam::Input { .. }))
                    .map(|p| p.name().to_string())
                    .find(|p| self.fed(t, p) == only)
            }),
        };
        let m = self.touch(file);
        match (&mut m.items[item], param, &decl) {
            (
                Item::Extern(ExternDecl { args, .. })
                | Item::Block(BlockDecl { args, .. })
                | Item::Instance(BlockDecl { args, .. }),
                Some(p),
                _,
            ) => {
                // after the others at this input
                let at = args
                    .iter()
                    .rposition(|a| matches!(a, ArgItem::Binding(b) if b.port == p))
                    .map_or(args.len(), |i| i + 1);
                args.insert(at, binding(p));
            }
            (Item::Block(b) | Item::Instance(b), None, Decl::Template { block, .. }) => {
                let wire = Item::Wire(WireDecl {
                    to: PortRef {
                        slug: format!("{}.{block}", b.slug),
                        port,
                    },
                    from: source.clone(),
                    comment: None,
                });
                m.items.insert(item + 1, wire);
            }
            _ => unreachable!("find points at a declaration"),
        }
        Ok(())
    }
}

/// Whether a statement connects or sets this port of the object it names.
fn is_port(typ: &str, port: &str, key: &str) -> bool {
    key_or_raw(typ, port) == key
}

impl Parts<'_> {
    /// The logic that the source writes for an input, as it is written.
    pub fn expression(&self, uuid: &str, key: &str) -> Option<String> {
        let typ = self.type_of(uuid);
        let name = self.name_of(uuid)?;
        for i in self.files.iter().flat_map(|(_, m)| &m.items) {
            match i {
                Item::ExprWire(w) if w.to.slug == name && is_port(typ, &w.to.port, key) => {
                    return Some(w.expr.to_string());
                }
                Item::Block(BlockDecl { slug, args, .. })
                | Item::Extern(ExternDecl { slug, args, .. })
                    if *slug == name =>
                {
                    let expr = args.iter().find_map(|a| match a {
                        ArgItem::Binding(b) if is_port(typ, &b.port, key) => match &b.kind {
                            BindingKind::Expr(e) => Some(e.to_string()),
                            _ => None,
                        },
                        _ => None,
                    });
                    if expr.is_some() {
                        return expr;
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// A value is no connection.
    fn literal(&self, kind: &BindingKind) -> bool {
        matches!(kind, BindingKind::Param(_))
            && output(kind).is_none_or(|p| self.owner(&p).is_none())
    }

    /// Where the source gives an input a value: file, item and argument.
    fn value_at(&self, uuid: &str, key: &str) -> Option<(usize, usize, Option<usize>)> {
        let typ = self.type_of(uuid);
        let name = self.name_of(uuid)?;
        for (f, (_, m)) in self.files.iter().enumerate() {
            for (i, item) in m.items.iter().enumerate() {
                let args = match item {
                    Item::Set(s) if s.target.slug == name && is_port(typ, &s.target.port, key) => {
                        return Some((f, i, None));
                    }
                    Item::Block(BlockDecl { slug, args, .. })
                    | Item::Extern(ExternDecl { slug, args, .. })
                        if *slug == name =>
                    {
                        args
                    }
                    _ => continue,
                };
                let at = args.iter().position(|a| {
                    matches!(a, ArgItem::Binding(b)
                        if is_port(typ, &b.port, key) && self.literal(&b.kind))
                });
                if at.is_some() {
                    return Some((f, i, at));
                }
            }
        }
        None
    }

    /// The value that the source gives an input.
    pub fn value_of(&self, uuid: &str, key: &str) -> Option<Value> {
        let (f, i, arg) = self.value_at(uuid, key)?;
        match (&self.files[f].1.items[i], arg) {
            (Item::Set(s), _) => Some(s.value.clone()),
            (
                Item::Block(BlockDecl { args, .. }) | Item::Extern(ExternDecl { args, .. }),
                Some(a),
            ) => match &args[a] {
                ArgItem::Binding(Binding {
                    kind: BindingKind::Param(v),
                    ..
                }) => Some(v.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// Take the value of an input away: a connection decides it from now on.
    /// Returns whether there was one.
    pub fn clear(&mut self, uuid: &str, key: &str) -> Result<bool> {
        if let Some((f, i, arg)) = self.value_at(uuid, key) {
            let items = &mut self.touch(f).items;
            match (&mut items[i], arg) {
                (
                    Item::Block(BlockDecl { args, .. }) | Item::Extern(ExternDecl { args, .. }),
                    Some(a),
                ) => drop(args.remove(a)),
                _ => drop(items.remove(i)),
            }
            return Ok(true);
        }
        if self.set_by_template(uuid, key) {
            bail!("Its template sets a value for this input. Change it in the source.");
        }
        Ok(false)
    }

    /// The template of a block gives this input a value.
    pub fn set_by_template(&self, uuid: &str, key: &str) -> bool {
        let Some(Decl::Template {
            template, block, ..
        }) = self.find(uuid)
        else {
            return false;
        };
        let port = name_of(self.type_of(uuid), key);
        matches!(self.in_body(&template, &block, port), Some(BindingKind::Param(v)) if !self.takes(&template, v))
    }

    /// The value is an input of the template, which each instance connects.
    fn takes(&self, template: &str, value: &Value) -> bool {
        let Value::Ref(name) = value else {
            return false;
        };
        self.template(template).is_some_and(|t| {
            (t.params.iter()).any(|p| matches!(p, TemplateParam::Input { .. }) && p.name() == name)
        })
    }

    /// The template of a block says itself what this port is connected to.
    pub fn in_its_template(&self, uuid: &str, key: &str) -> bool {
        let Some(Decl::Template {
            template, block, ..
        }) = self.find(uuid)
        else {
            return false;
        };
        let typ = self.type_of(uuid);
        self.template(&template).is_some_and(|t| {
            t.body.iter().any(|i| match i {
                Item::Block(b) if b.slug == block => {
                    b.bindings().any(|x| is_port(typ, &x.port, key))
                }
                Item::Wire(w) => w.to.slug == block && is_port(typ, &w.to.port, key),
                Item::ExprWire(w) => w.to.slug == block && is_port(typ, &w.to.port, key),
                _ => false,
            })
        })
    }

    /// The source declares the object, or can.
    pub fn is_managed(&self, uuid: &str) -> bool {
        self.managed.contains(uuid)
    }
}

// ── Values ────────────────────────────────────────────────────────────────────

/// Where a value of an object comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Origin {
    /// It can change for this object alone
    Own,
    /// Its template says it for every object that comes from it
    Template,
    /// Something is connected, which decides it
    Connected,
}

impl Parts<'_> {
    /// `slug.Port = value` statements: file and item.
    fn set_at(&self, slug: &str, port: &str) -> Option<(usize, usize)> {
        self.files.iter().enumerate().find_map(|(f, (_, m))| {
            let of = |i: &Item| matches!(i, Item::Set(s) if s.target.slug == slug && s.target.port == port);
            m.items.iter().position(of).map(|i| (f, i))
        })
    }

    /// What a template's block says about a port.
    fn in_body(&self, template: &str, block: &str, port: &str) -> Option<&BindingKind> {
        self.template(template)?.body.iter().find_map(|i| match i {
            Item::Block(b) if b.slug == block => {
                b.bindings().find(|x| x.port == port).map(|x| &x.kind)
            }
            _ => None,
        })
    }

    /// The value parameter that a binding of a template's block is.
    fn value_param(&self, template: &str, kind: &BindingKind) -> Option<String> {
        let BindingKind::Param(Value::Ref(name)) = kind else {
            return None;
        };
        (self.template(template)?.params.iter())
            .any(|p| matches!(p, TemplateParam::Value { name: n, .. } if n == name))
            .then(|| name.clone())
    }

    pub fn origin(&self, uuid: &str, port: &str) -> Origin {
        let decided = |k: &BindingKind| matches!(k, BindingKind::Wire(_) | BindingKind::Expr(_));
        let Some(decl) = self.find(uuid) else {
            return Origin::Own;
        };
        match &decl {
            Decl::Own { file, item } => {
                let mut args = match &self.files[*file].1.items[*item] {
                    Item::Extern(e) => e.args.iter(),
                    Item::Block(b) | Item::Instance(b) => b.args.iter(),
                    _ => [].iter(),
                };
                if args
                    .any(|a| matches!(a, ArgItem::Binding(b) if b.port == port && decided(&b.kind)))
                {
                    return Origin::Connected;
                }
                Origin::Own
            }
            Decl::Template {
                template, block, ..
            } => {
                let name = self.name_of(uuid).unwrap_or_default();
                if self.set_at(&name, port).is_some() {
                    return Origin::Own;
                }
                match self.in_body(template, block, port) {
                    Some(k) if decided(k) => Origin::Connected,
                    Some(k) if self.value_param(template, k).is_some() => Origin::Own,
                    // an instance may say what the template does not
                    _ => Origin::Template,
                }
            }
        }
    }

    /// The objects that a template's value is for.
    pub fn sharing(&self, uuid: &str, port: &str) -> Vec<String> {
        let Some(Decl::Template {
            template, block, ..
        }) = self.find(uuid)
        else {
            return vec![uuid.to_string()];
        };
        self.instances(&template)
            .into_iter()
            .map(|(_, _, slug)| format!("{slug}.{block}"))
            .filter(|s| self.set_at(s, port).is_none())
            .filter_map(|s| self.uuid(&s).map(String::from))
            .collect()
    }

    /// Give a port a value; `all` changes the template. Returns the objects
    /// that get it. `write` makes the value, given the one that was there.
    pub fn set(
        &mut self,
        uuid: &str,
        port: &str,
        all: bool,
        write: &dyn Fn(Option<&Value>) -> Value,
    ) -> Result<Vec<String>> {
        if self.origin(uuid, port) == Origin::Connected {
            bail!("Something else decides this");
        }
        if self.find(uuid).is_none() {
            let last = self.files.len().checked_sub(1);
            self.name(uuid, last.context("The project has no source")?)?;
        }
        let name = self.name_of(uuid).expect("just declared");
        let decl = self.find(uuid).expect("just declared");
        let own = vec![uuid.to_string()];
        if let Some((f, i)) = self.set_at(&name, port) {
            if let Item::Set(s) = &mut self.touch(f).items[i] {
                s.value = write(Some(&s.value));
                s.bulk = None;
            }
            return Ok(own);
        }
        let (file, item, template, block) = match decl {
            Decl::Own { file, item } => {
                self.set_arg(file, item, port, None, write);
                return Ok(own);
            }
            Decl::Template {
                file,
                item,
                template,
                block,
            } => (file, item, template, block),
        };
        let kind = self.in_body(&template, &block, port).cloned();
        if let Some(param) = kind.as_ref().and_then(|k| self.value_param(&template, k)) {
            let kind = self.template(&template).and_then(|t| {
                t.params.iter().find_map(|p| match p {
                    TemplateParam::Value {
                        name,
                        kind,
                        default,
                        ..
                    } if *name == param => Some(default.clone().or(match kind {
                        // how a value of this kind is written
                        ValueKind::Number => Some(Value::Number("0".into())),
                        ValueKind::Bool => Some(Value::Bool(false)),
                        ValueKind::Str => Some(Value::Str(String::new())),
                        _ => None,
                    })),
                    _ => None,
                })
            });
            self.set_arg(file, item, &param, kind.flatten(), write);
            return Ok(own);
        }
        let old = match kind {
            Some(BindingKind::Param(v)) => Some(v),
            _ => None,
        };
        let (tf, ti) = self.template_at(&template).expect("it has an instance");
        if all {
            let affected = self.sharing(uuid, port);
            self.in_template(tf, ti, &block, port, write(old.as_ref()));
            return Ok(affected);
        }
        let Some(old) = old else {
            let set = Item::Set(SetDecl {
                target: PortRef {
                    slug: name,
                    port: port.into(),
                },
                value: write(None),
                comment: None,
                bulk: None,
            });
            self.touch(file).items.insert(item + 1, set);
            return Ok(own);
        };
        // The others keep what the template says: it becomes the default of
        // a new parameter.
        let kind = match &old {
            Value::Unit { unit, .. } if unit.is_time() => ValueKind::Duration,
            Value::Unit { .. } | Value::Number(_) => ValueKind::Number,
            Value::Bool(_) => ValueKind::Bool,
            Value::Str(_) => ValueKind::Str,
            _ => bail!("The source says this in a way that loxli cannot change here"),
        };
        let Item::Template(t) = &mut self.touch(tf).items[ti] else {
            unreachable!("template_at points at it")
        };
        let mut words = String::new();
        for ch in port.chars() {
            if ch.is_uppercase() && !words.is_empty() {
                words.push('_');
            }
            words.extend(ch.to_lowercase());
        }
        let taken = |s: &str| {
            loxone_config::logic::valid_slug(s).is_err()
                || t.params.iter().any(|p| p.name() == s)
                || t.body.iter().any(|i| match i {
                    Item::Block(b) | Item::Instance(b) => b.slug == s,
                    Item::Let(l) => l.name == s,
                    _ => false,
                })
        };
        let param = (1..)
            .map(|i| match i {
                1 => words.clone(),
                i => format!("{words}_{i}"),
            })
            .find(|s| !taken(s))
            .expect("unbounded");
        // after the other values, before the inputs
        let at = (t.params.iter())
            .rposition(|p| matches!(p, TemplateParam::Value { .. }))
            .map_or(t.params.len(), |i| i + 1);
        t.params.insert(
            at,
            TemplateParam::Value {
                name: param.clone(),
                kind,
                default: Some(old.clone()),
                typed: true,
            },
        );
        self.in_template(tf, ti, &block, port, Value::Ref(param.clone()));
        self.set_arg(file, item, &param, Some(old), write);
        Ok(own)
    }

    /// An argument of a declaration; `like` is a value as it is written.
    fn set_arg(
        &mut self,
        file: usize,
        item: usize,
        port: &str,
        like: Option<Value>,
        write: &dyn Fn(Option<&Value>) -> Value,
    ) {
        let args = match &mut self.touch(file).items[item] {
            Item::Extern(e) => &mut e.args,
            Item::Block(b) | Item::Instance(b) => &mut b.args,
            _ => unreachable!("find points at a declaration"),
        };
        let have = args.iter_mut().find_map(|a| match a {
            ArgItem::Binding(b) if b.port == port => Some(b),
            _ => None,
        });
        match have {
            Some(b) => {
                let old = match &b.kind {
                    BindingKind::Param(v) => Some(v.clone()),
                    _ => like,
                };
                b.kind = BindingKind::Param(write(old.as_ref()));
            }
            None => args.push(ArgItem::Binding(Binding {
                port: port.into(),
                kind: BindingKind::Param(write(like.as_ref())),
                comment: None,
            })),
        }
    }

    fn in_template(&mut self, file: usize, item: usize, block: &str, port: &str, value: Value) {
        let Item::Template(t) = &mut self.touch(file).items[item] else {
            unreachable!("template_at points at it")
        };
        for i in &mut t.body {
            let Item::Block(b) = i else { continue };
            if b.slug != block {
                continue;
            }
            let kind = BindingKind::Param(value);
            let have = b.args.iter_mut().find_map(|a| match a {
                ArgItem::Binding(b) if b.port == port => Some(b),
                _ => None,
            });
            match have {
                Some(x) => x.kind = kind,
                None => b.args.push(ArgItem::Binding(Binding {
                    port: port.into(),
                    kind,
                    comment: None,
                })),
            }
            return;
        }
    }
}

// ── Name, room, category and rights ───────────────────────────────────────────

/// A block of a template, whose title is one parameter: that parameter.
fn title_param(t: &TemplateDecl, block: &str) -> Option<String> {
    let titles = || {
        t.body.iter().filter_map(|i| match i {
            Item::Block(b) => Some((b.slug.as_str(), b.title.as_deref()?)),
            _ => None,
        })
    };
    let title = titles().find(|(slug, _)| *slug == block)?.1;
    let param = title.strip_prefix('{')?.strip_suffix('}')?;
    let used = format!("{{{param}}}");
    let alone = titles().filter(|(_, t)| t.contains(&used)).count() == 1;
    (alone && t.params.iter().any(|p| p.name() == param)).then(|| param.to_string())
}

impl Parts<'_> {
    /// The source makes or owns the object, so that it can say everything
    /// about it.
    pub fn declares(&self, uuid: &str) -> bool {
        match self.find(uuid) {
            Some(Decl::Own { file, item }) => {
                !matches!(self.files[file].1.items[item], Item::Extern(_))
            }
            Some(Decl::Template { .. }) => true,
            None => false,
        }
    }

    /// loxli finds where to write about the object. It does not for a block
    /// that a rule or a signal makes.
    pub fn reachable(&self, uuid: &str) -> bool {
        self.find(uuid).is_some() || (!self.managed.contains(uuid) && !self.files.is_empty())
    }

    /// Whether the name can change for this object alone.
    pub fn renames(&self, uuid: &str) -> bool {
        match self.find(uuid) {
            Some(Decl::Template {
                template, block, ..
            }) => (self.template(&template)).is_some_and(|t| title_param(t, &block).is_some()),
            _ => self.reachable(uuid),
        }
    }

    /// Where the object is declared, as an `extern` if it is not yet. New
    /// declarations go to the end of the last file.
    fn declared(&mut self, uuid: &str) -> Result<(String, Decl)> {
        if self.find(uuid).is_none() {
            let last = self.files.len().checked_sub(1);
            self.name(uuid, last.context("The project has no source")?)?;
        }
        Ok((
            self.name_of(uuid).expect("just declared"),
            self.find(uuid).expect("just declared"),
        ))
    }

    /// An `extern` found by what is about to change is found by its UUID
    /// from now on.
    fn pin(&mut self, uuid: &str, decl: &Decl, attr: Attr) {
        let Decl::Own { file, item } = *decl else {
            return;
        };
        let Item::Extern(e) = &self.files[file].1.items[item] else {
            return;
        };
        let by = match attr {
            Attr::Title => matches!(e.match_spec, MatchSpec::Title(_)),
            Attr::Room => e.room.is_some(),
            Attr::Category => e.category.is_some(),
        };
        if by && let Item::Extern(e) = &mut self.touch(file).items[item] {
            e.match_spec = MatchSpec::Uuid(uuid.into());
            e.room = None;
            e.category = None;
            e.device = None;
        }
    }

    /// Write `slug.attr = value`, where the source says it already or after
    /// the declaration.
    fn claim(&mut self, slug: &str, decl: &Decl, attr: Attr, value: Value) {
        let of = |i: &Item| matches!(i, Item::Attr(a) if a.slug == slug && a.attr == attr);
        let have = (self.files.iter().enumerate())
            .find_map(|(f, (_, m))| m.items.iter().position(of).map(|i| (f, i)));
        if let Some((f, i)) = have {
            if let Item::Attr(a) = &mut self.touch(f).items[i] {
                a.value = value;
                a.bulk = None;
            }
            return;
        }
        let (Decl::Own { file, item } | Decl::Template { file, item, .. }) = *decl;
        let new = Item::Attr(AttrDecl {
            slug: slug.into(),
            attr,
            value,
            comment: None,
            bulk: None,
        });
        self.touch(file).items.insert(item + 1, new);
    }

    /// Give an object another name.
    pub fn rename(&mut self, uuid: &str, old: &str, new: &str) -> Result<()> {
        let (slug, decl) = self.declared(uuid)?;
        self.pin(uuid, &decl, Attr::Title);
        match &decl {
            Decl::Own { file, item } => match &mut self.touch(*file).items[*item] {
                Item::Block(b) | Item::Instance(b) => b.title = Some(new.into()),
                _ => self.claim(&slug, &decl, Attr::Title, Value::Str(new.into())),
            },
            Decl::Template {
                file,
                item,
                template,
                block,
            } => {
                let param = (self.template(template))
                    .and_then(|t| title_param(t, block))
                    .context("Its template says the name. Change it in the source.")?;
                match &mut self.touch(*file).items[*item] {
                    Item::Block(b) | Item::Instance(b) if param == "label" && b.title.is_some() => {
                        b.title = Some(new.into());
                    }
                    _ => self.set_arg(*file, *item, &param, None, &|_| Value::Str(new.into())),
                }
            }
        }
        if self.type_of(uuid) == groups::TYPE {
            self.rename_in_sets(PrincipalKind::Group, old, Some(new));
        }
        // what is in a room by its name follows it by its slug
        let attr = match self.type_of(uuid) {
            "Place" => Attr::Room,
            "Category" => Attr::Category,
            _ => return Ok(()),
        };
        let mut externs = Vec::new();
        for f in 0..self.files.len() {
            for i in 0..self.files[f].1.items.len() {
                match &self.files[f].1.items[i] {
                    Item::Attr(a) if a.attr == attr && a.value == Value::Str(old.into()) => {
                        if let Item::Attr(a) = &mut self.touch(f).items[i] {
                            a.value = Value::Ref(slug.clone());
                        }
                    }
                    Item::Extern(e) => {
                        let by = if attr == Attr::Room {
                            &e.room
                        } else {
                            &e.category
                        };
                        if by.as_deref() == Some(old) {
                            externs.push((Decl::Own { file: f, item: i }, e.slug.clone()));
                        }
                    }
                    _ => {}
                }
            }
        }
        for (decl, slug) in externs {
            let found = self.uuid(&slug).map(String::from);
            self.pin(&found.context("The source is not compiled")?, &decl, attr);
        }
        Ok(())
    }

    /// Let the sets that name a user or a group call them `new`, or name them
    /// no longer.
    pub fn rename_in_sets(&mut self, kind: PrincipalKind, old: &str, new: Option<&str>) {
        let is = |line: &AccessItem| matches!(line, AccessItem::Grant(g) if g.kind == kind && g.principal == old);
        for f in 0..self.files.len() {
            for i in 0..self.files[f].1.items.len() {
                match &self.files[f].1.items[i] {
                    Item::Access(set) if set.body.iter().any(is) => {}
                    _ => continue,
                }
                let Item::Access(set) = &mut self.touch(f).items[i] else {
                    unreachable!("it was one")
                };
                let Some(new) = new else {
                    set.body.retain(|line| !is(line));
                    continue;
                };
                for line in set.body.iter_mut().filter(|line| is(line)) {
                    if let AccessItem::Grant(g) = line {
                        g.principal = new.into();
                    }
                }
            }
        }
    }

    /// Put an object into a room or category.
    pub fn assign(&mut self, uuid: &str, attr: Attr, to: &str, title: &str) -> Result<()> {
        let value = match self.name_of(to) {
            Some(slug) => Value::Ref(slug),
            None => Value::Str(title.into()),
        };
        let (slug, decl) = self.declared(uuid)?;
        self.pin(uuid, &decl, attr);
        self.claim(&slug, &decl, attr, value);
        Ok(())
    }

    /// The source itself says the room or category of an object.
    pub fn assigns(&self, uuid: &str, attr: Attr) -> bool {
        let Some(slug) = self.name_of(uuid) else {
            return false;
        };
        let of = |i: &Item| matches!(i, Item::Attr(a) if a.slug == slug && a.attr == attr);
        self.files.iter().any(|(_, m)| m.items.iter().any(of))
    }

    /// The template of an object says who sees it.
    pub fn rights_shared(&self, uuid: &str) -> bool {
        let Some(Decl::Template {
            template, block, ..
        }) = self.find(uuid)
        else {
            return false;
        };
        (self.template(&template)).is_some_and(|t| {
            t.body.iter().any(|i| {
                matches!(i, Item::AccessClaim(c)
                    if c.slug == block && c.right == RightKind::Permissions)
            })
        })
    }

    /// Say who sees an object in the app.
    pub fn permit(&mut self, uuid: &str, grants: Vec<AccessGrant>) -> Result<()> {
        const RIGHT: RightKind = RightKind::Permissions;
        let (slug, decl) = self.declared(uuid)?;
        let claims = |i: &Item| matches!(i, Item::AccessClaim(c) if c.right == RIGHT);
        let have = (self.files.iter().enumerate()).find_map(|(f, (_, m))| {
            (m.items.iter())
                .position(
                    |i| matches!(i, Item::AccessClaim(c) if c.right == RIGHT && c.slug == slug),
                )
                .map(|i| (f, i))
        });
        let set = have.and_then(|(f, i)| match &self.files[f].1.items[i] {
            Item::AccessClaim(c) => Some(c.set.clone()),
            _ => None,
        });
        if let Some(set) = &set {
            let all = || self.files.iter().flat_map(|(_, m)| &m.items);
            let uses =
                all().filter(|i| claims(i) && matches!(i, Item::AccessClaim(c) if c.set == *set));
            // a template may take the set by its name
            let passed = all().any(|i| match i {
                Item::Block(b) | Item::Instance(b) => b
                    .bindings()
                    .any(|b| matches!(&b.kind, BindingKind::Param(Value::Ref(n)) if n == set)),
                Item::Template(t) => t.params.iter().any(|p| {
                    matches!(p, TemplateParam::Set { kind: SetKind::Permissions, default, .. }
                        if default.as_ref() == Some(set))
                }),
                _ => false,
            });
            let at = (self.files.iter().enumerate()).find_map(|(f, (_, m))| {
                (m.items.iter())
                    .position(
                        |i| matches!(i, Item::Access(a) if a.right == RIGHT && a.name == *set),
                    )
                    .map(|i| (f, i))
            });
            if uses.count() == 1
                && !passed
                && let Some((f, i)) = at
                && let Item::Access(a) = &mut self.touch(f).items[i]
            {
                let old = std::mem::take(&mut a.body);
                let mut grants = grants;
                // what stays keeps its place and its comment
                for item in old {
                    match item {
                        AccessItem::Grant(o) => {
                            let same = (grants.iter())
                                .position(|g| g.kind == o.kind && g.principal == o.principal);
                            if let Some(n) = same {
                                let g = grants.remove(n);
                                a.body.push(AccessItem::Grant(AccessGrant {
                                    comment: o.comment,
                                    ..g
                                }));
                            }
                        }
                        comment => a.body.push(comment),
                    }
                }
                a.body.extend(grants.into_iter().map(AccessItem::Grant));
                return Ok(());
            }
        }
        let name = self.free(&format!("{}_permissions", flat(&slug)));
        let new = Item::Access(AccessDecl {
            right: RIGHT,
            name: name.clone(),
            body: grants.into_iter().map(AccessItem::Grant).collect(),
            comment: None,
            end_comment: None,
        });
        if let Some((f, i)) = have {
            let items = &mut self.touch(f).items;
            if let Item::AccessClaim(c) = &mut items[i] {
                c.set = name;
            }
            items.insert(i, new);
            return Ok(());
        }
        let (Decl::Own { file, item } | Decl::Template { file, item, .. }) = decl;
        let claim = Item::AccessClaim(AccessClaim {
            slug,
            right: RIGHT,
            set: name,
            comment: None,
        });
        self.touch(file)
            .items
            .splice(item + 1..item + 1, [new, claim]);
        Ok(())
    }
}
