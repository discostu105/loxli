//! The `InputRef` an HTTP or Modbus input needs before the Miniserver reads
//! it. A wire straight from such an input compiles, and the input stays 0
//! ([`unpolled_inputs`]). Loxone Config draws the ref when the input is
//! dragged to a page; here the compile does it, for a wire the source states.
//!
//! Whether an input needs one shows only in the finished config: another ref,
//! an app entry, a statistic or a sibling on the same HTTP device will do. So
//! a module that wires such an input is built twice, first as written, then
//! with the refs that build turned out to need.

use super::*;
use crate::logic::ast::{ArgItem, Binding, BindingKind, PortRef};
use crate::logic::unpolled_inputs;

/// The input types the Miniserver reads only when something uses them.
pub(crate) const POLLED_TYPES: &[&str] = &["VirtualHttpInCmd", "ModbusASensor", "ModbusSensor"];

/// The refs to add to a module: (input, page UUID) → slug.
pub(super) type PlacedRefs = BTreeMap<(String, String), String>;

/// XML type per declared block and extern.
fn types(module: &Module) -> BTreeMap<&str, &str> {
    let blocks = module.blocks().map(|b| (&*b.slug, &*b.block_type));
    let externs = module.externs().map(|e| (&*e.slug, &*e.block_type));
    blocks.chain(externs).collect()
}

/// Whether the module wires an input this is about at all.
pub(super) fn wires_polled_input(module: &Module) -> bool {
    let types = types(module);
    module.wire_pairs().iter().any(|(from, _)| {
        types
            .get(&*from.slug)
            .is_some_and(|t| POLLED_TYPES.contains(t))
    })
}

/// Calls `f` for every wire of the module with the `page` in force at its
/// statement, the source and the slug of the sink.
fn each_wire(module: &mut Module, mut f: impl FnMut(Option<&str>, &mut PortRef, &str)) {
    let mut page: Option<String> = None;
    for item in &mut module.items {
        match item {
            Item::Page(p) => page = Some(p.title.clone()),
            Item::FragmentEnd => page = None,
            Item::Wire(w) => f(page.as_deref(), &mut w.from, &w.to.slug),
            Item::Block(b) => {
                for arg in &mut b.args {
                    if let ArgItem::Binding(Binding {
                        kind: BindingKind::Wire(from),
                        ..
                    }) = arg
                    {
                        f(page.as_deref(), from, &b.slug);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Where each wire's ref would go, in the config built without them.
struct Pages<'a> {
    doc: &'a LoxoneDoc,
    lock: &'a Lockfile,
    index: crate::doc::DocIndex,
    default: Option<String>,
}

impl<'a> Pages<'a> {
    fn new(doc: &'a LoxoneDoc, lock: &'a Lockfile, opts: &CompileOptions) -> Self {
        let default = doc.page_path(opts.page_title.as_deref());
        Pages {
            doc,
            lock,
            index: doc.index(),
            default: default.and_then(|p| Some(doc.element_at(&p)?.attr("U")?.to_string())),
        }
    }

    fn uuid(&self, slug: &str) -> Option<&'a str> {
        let managed = self.lock.objects.get(slug).map(|o| &*o.uuid);
        managed.or_else(|| self.lock.externals.get(slug).map(|x| &*x.uuid))
    }

    /// The page of the sink. A sink of the object tree (an actuator) is on
    /// none: there it is the page a block at that statement would go to.
    fn of_sink(&self, sink: &str, in_force: Option<&str>) -> Option<String> {
        let path = self.index.by_uuid.get(self.uuid(sink)?)?;
        page_of(self.doc, path).or_else(|| match in_force {
            Some(title) => {
                let page = self.doc.page_path(Some(title))?;
                Some(self.doc.element_at(&page)?.attr("U")?.to_string())
            }
            None => self.default.clone(),
        })
    }
}

/// The refs the module needs, given the config `doc` and the lock `built` it
/// compiles to without any. `lock` is the lock before that build: a ref it
/// already holds stays as long as the source wires its input on that page,
/// whatever else makes the Miniserver read the input by now. Loxone Config
/// may have moved it, or wired from it.
pub(super) fn needed_refs(
    module: &Module,
    doc: &LoxoneDoc,
    built: &Lockfile,
    lock: &Lockfile,
    opts: &CompileOptions,
) -> PlacedRefs {
    let types = types(module);
    let unpolled: BTreeSet<String> = unpolled_inputs(doc).into_iter().collect();
    let pages = Pages::new(doc, built, opts);
    let declared: BTreeSet<&str> = types.keys().copied().collect();
    let mut taken: BTreeSet<String> = lock.objects.keys().cloned().collect();
    taken.extend(lock.externals.keys().cloned());
    taken.extend(declared.iter().map(|s| s.to_string()));
    taken.extend(module.lets().map(|l| l.name.clone()));
    taken.extend(module.rule_decls().map(|r| r.slug.clone()));

    let mut refs = PlacedRefs::new();
    each_wire(&mut module.clone(), |in_force, from, sink| {
        let polled = types
            .get(&*from.slug)
            .is_some_and(|t| POLLED_TYPES.contains(t));
        // A ref the source declares is fed by the input itself, and is all it
        // needs.
        if !polled || types.get(sink) == Some(&"InputRef") {
            return;
        }
        let Some(page) = pages.of_sink(sink, in_force) else {
            return;
        };
        let key = (from.slug.clone(), page);
        if refs.contains_key(&key) {
            return;
        }
        let kept = lock.placed_refs(&from.slug).into_iter().find(|slug| {
            !declared.contains(slug.as_str())
                && lock.objects[slug].page_uuid.as_deref() == Some(&*key.1)
        });
        let slug = match kept {
            Some(slug) => slug,
            None if pages.uuid(&from.slug).is_some_and(|u| unpolled.contains(u)) => {
                let mut names = (1..).map(|n| crate::lock::placed_ref_slug(&from.slug, n));
                let free = names.find(|s| !taken.contains(s));
                free.expect("some number is free")
            }
            None => return,
        };
        taken.insert(slug.clone());
        refs.insert(key, slug);
    });
    refs
}

/// Adds the refs to the module: each reads the outputs its input has in
/// `doc`, and the wires on its page start at the ref.
pub(super) fn add_refs(
    module: &Module,
    doc: &LoxoneDoc,
    built: &Lockfile,
    opts: &CompileOptions,
    refs: &PlacedRefs,
) -> Module {
    let mut out = module.clone();
    let types = types(module);
    let pages = Pages::new(doc, built, opts);
    // The input's outputs in connector order. A ref carries the first on
    // `AI` → `AQ`, the second on `I` → `Q`.
    let outputs = |input: &str| -> Vec<&'static str> {
        let specs = builtin(types[input]).expect("a type with a link code is in the table");
        specs.iter().map(|s| s.key).collect()
    };
    each_wire(&mut out, |in_force, from, sink| {
        if types.get(sink) == Some(&"InputRef") {
            return;
        }
        let Some(page) = pages.of_sink(sink, in_force) else {
            return;
        };
        if let Some(slug) = refs.get(&(from.slug.clone(), page)) {
            let key = crate::port_names::key_or_raw(types[&*from.slug], &from.port);
            let second = outputs(&from.slug).get(1) == Some(&key);
            *from = PortRef {
                slug: slug.clone(),
                port: if second { "Q" } else { "AQ" }.to_string(),
            };
        }
    });
    for ((input, _), slug) in refs {
        let has: Vec<String> = pages
            .uuid(input)
            .and_then(|u| doc.element_at(pages.index.by_uuid.get(u)?))
            .map(|el| ports(el).into_iter().map(|p| p.key).collect())
            .unwrap_or_default();
        let feeds = ["AI", "I"].into_iter().zip(outputs(input));
        let feeds = feeds.filter(|(_, key)| has.iter().any(|k| k == key));
        let mirrors = ("mirrors", BindingKind::Param(Value::Ref(input.clone())));
        let args = std::iter::once(mirrors).chain(feeds.map(|(port, key)| {
            let from = PortRef {
                slug: input.clone(),
                port: key.to_string(),
            };
            (port, BindingKind::Wire(from))
        }));
        out.items.push(Item::Block(BlockDecl {
            slug: slug.clone(),
            block_type: "InputRef".to_string(),
            title: None,
            args: args
                .map(|(port, kind)| {
                    ArgItem::Binding(Binding {
                        port: port.to_string(),
                        kind,
                        comment: None,
                    })
                })
                .collect(),
            comment: None,
            close_comment: None,
        }));
    }
    out
}
