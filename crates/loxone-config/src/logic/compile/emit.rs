//! Emission: the managed `<C>` elements, built and inserted into their
//! pinned page or container where the base had them.

use super::*;
use crate::doc::DocIndex;
use crate::logic::ast::BindingKind;
use crate::xml::Attr;

/// Builds the managed `<C>` elements and inserts each into its pinned
/// page, where the base had it. The index is taken once after
/// teardown; inserting into a page never shifts the page paths.
pub(super) fn emit_blocks(
    doc: &mut LoxoneDoc,
    lock: &Lockfile,
    cx: &Rebuild,
    params: &Params,
) -> Result<()> {
    let Rebuild {
        module, residue, ..
    } = *cx;
    let page_index = doc.index();
    // Managed blocks carry the document's block version if the builtin
    // table is verified for it, so a GUI save has none to restamp.
    let block_version = managed_block_version(doc);
    // A fresh VirtualIn gets the next free `VI<n>` designation, a
    // fresh virtual or Modbus object the next of its prefix — past
    // every one the torn-down base and the carried residue hold.
    let inames: Vec<String> = doc
        .objects()
        .iter()
        .filter_map(|o| doc.element_at(&o.path)?.attr("IName").map(String::from))
        .chain(residue.values().flat_map(|r| {
            r.attrs
                .iter()
                .filter(|(n, _)| n == "IName")
                .map(|(_, v)| v.clone())
        }))
        .collect();
    let mut next_iname: BTreeMap<&str, u32> = BTreeMap::new();
    for prefix in
        std::iter::once("VI").chain(crate::periphery::PERIPHERY.iter().filter_map(|p| p.iname))
    {
        let n = inames
            .iter()
            .filter_map(|n| n.strip_prefix(prefix)?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        next_iname.insert(prefix, n + 1);
    }
    // A fresh user-defined operating mode gets the next `Mode=`
    // number: one below the lowest the document or the residue holds (the
    // GUI numbers them -1, -2, … — built-in ones are 0 and up).
    let next_mode: i64 = doc
        .objects()
        .iter()
        .filter(|o| o.block_type == "Mode")
        .filter_map(|o| doc.element_at(&o.path)?.attr("Mode")?.parse::<i64>().ok())
        .chain(residue.values().flat_map(|r| {
            r.attrs
                .iter()
                .filter(|(n, _)| n == "Mode")
                .filter_map(|(_, v)| v.parse::<i64>().ok())
        }))
        .min()
        .unwrap_or(0)
        .min(0)
        - 1;
    // Devices before what hangs below them, so a minted I/O finds
    // its minted device.
    let rank = |t: &str| {
        if crate::periphery::device_types(t).is_empty() {
            0
        } else if crate::periphery::PERIPHERY
            .iter()
            .any(|p| crate::periphery::device_types(p.block_type).contains(&t))
        {
            1
        } else {
            2
        }
    };
    let mut build_order: Vec<_> = module.blocks().collect();
    build_order.sort_by_key(|b| rank(&b.block_type));
    let mut fresh = Fresh {
        block_version,
        next_iname,
        next_mode,
    };
    for block in build_order {
        let mut el = element_attrs(cx, lock, params, &mut fresh, block)?;
        check_hidden_ports(block, &el)?;
        push_connectors(cx, params, block, &mut el)?;
        push_children(cx, lock, params, &fresh, block, &mut el)?;
        insert_block(doc, &page_index, cx, block, el)?;
    }
    Ok(())
}

/// Refuses settings Loxone Config does not offer together, and a wire into
/// a connector the block hides at its settings: a save would drop it.
fn check_hidden_ports(block: &BlockDecl, el: &Element) -> Result<()> {
    if block.block_type == "JoinWindowSensor"
        && el.attr("PosW") == Some("1")
        && el.attr("PosT") != Some("2")
    {
        return Err(Error::Compile(format!(
            "block `{}`: `OpenSensor: \"handle side top\"` needs `TiltSensor: \"hinge side \
             top\"`: both contacts cannot sit in the same corner",
            block.slug
        )));
    }
    let Some((hidden, why)) =
        crate::connectors::hidden_ports(&block.block_type, |name| el.attr(name))
    else {
        return Ok(());
    };
    for b in block.bindings() {
        let key = crate::port_names::key_or_raw(&block.block_type, &b.port);
        if hidden.contains(&key) && matches!(b.kind, BindingKind::Wire(_) | BindingKind::Expr(_)) {
            return Err(Error::Compile(format!(
                "block `{}`: a Loxone Config save drops a wire into `{}` {why}, or give \
                 `{}` a value",
                block.slug, b.port, b.port
            )));
        }
    }
    Ok(())
}

/// Document-wide values a built element is stamped with: the block version
/// and the next free designations of fresh objects.
struct Fresh {
    block_version: String,
    /// Next `VI<n>` or periphery designation per prefix.
    next_iname: BTreeMap<&'static str, u32>,
    /// Next user-defined operating mode number.
    next_mode: i64,
}

/// A managed block's element with its attributes: identity, position,
/// display state, ref identity, settings and the carried GUI residue.
fn element_attrs(
    cx: &Rebuild,
    lock: &Lockfile,
    params: &Params,
    fresh: &mut Fresh,
    block: &BlockDecl,
) -> Result<Element> {
    let Rebuild {
        managed,
        residue,
        mirror_of,
        ..
    } = *cx;
    let managed_attrs = &params.managed_attrs;
    let Fresh {
        block_version,
        next_iname,
        next_mode,
    } = fresh;
    let pt = crate::periphery::periphery(&block.block_type);
    let plan = &managed[&block.slug];
    let res = residue.get(&plan.uuid);
    let carried = |name: &str| {
        res.and_then(|r| r.attrs.iter().find(|(n, _)| n == name))
            .map(|(_, v)| v.as_str())
    };
    let claimed = |name: &str| managed_attrs.get(&(block.slug.clone(), name.to_string()));
    let mut el = Element::new("C");
    el.set_attr("Type", &block.block_type);
    // A save writes `Desc=` right after `Type=`.
    if let Some(d) = claimed("Desc") {
        el.set_attr("Desc", d);
    }
    let iname_prefix = if block.block_type == "VirtualIn" {
        Some("VI")
    } else {
        pt.and_then(|p| p.iname)
    };
    if let Some(prefix) = iname_prefix {
        match carried("IName") {
            Some(v) => el.set_attr_raw("IName", v),
            None => {
                let n = next_iname.get_mut(prefix).expect("every prefix counted");
                el.set_attr("IName", &format!("{prefix}{n}"));
                *n += 1;
            }
        }
    }
    if res.is_none()
        && let Some(p) = pt
        && let Some(missing) = p.required.iter().find(|a| {
            let name = attr_name(&block.block_type, a).to_string();
            !managed_attrs.contains_key(&(block.slug.clone(), name))
        })
    {
        return Err(Error::Compile(format!(
            "block `{}`: a new {} needs `{missing}:` ({})",
            block.slug,
            block.block_type,
            p.required.join(", ")
        )));
    }
    el.set_attr("V", block_version);
    el.set_attr("U", &plan.uuid);
    // A ref block's title is GUI-derived from its mirror target
    // (oracle session 11) — emit the derived value so a save is a
    // no-op; validate refuses an explicit label on ref blocks.
    match mirror_of.get(&block.slug) {
        Some(m) => el.set_attr("Title", &m.title),
        None => el.set_attr("Title", block.title.as_deref().unwrap_or(&block.slug)),
    }
    // Blocks without a position get theirs once the wires are drawn;
    // objects of the object tree have none.
    if plan.placed {
        let at = plan.layout.unwrap_or(Layout::at(0, 0, 0, 0));
        at.write_to(&mut el);
    }
    // A block that existed in the base re-emits its GUI-owned display
    // state verbatim, including *absence* (some types lose `WF` on a GUI
    // save). Only a fresh mint writes the defaults. A virtual input gets
    // the folder's grey (seen in real configs) and the same `WF` a save
    // gives a page block (verified with Loxone Config).
    let mint_attr = |name: &str| {
        pt.and_then(|p| p.mint_attrs.iter().find(|(n, _)| *n == name))
            .map(|(_, v)| *v)
    };
    let wf = match mint_attr("WF") {
        Some(v) => v.unwrap_or_default(),
        None if pt.is_some() => "",
        None => "147456",
    };
    let cl = match mint_attr("Cl") {
        Some(v) => v.unwrap_or_default(),
        None if pt.is_some() => "",
        None if plan.placed => "141,255,112",
        None => "238,238,238",
    };
    // A fresh message ref gets what Loxone Config gives one:
    // black, and no `WF=`.
    let message_ref = block.block_type == "OutputRefLM";
    match (res, carried("Cl")) {
        (Some(_), Some(v)) => el.set_attr_raw("Cl", v),
        (Some(_), None) => {}
        (None, _) if message_ref => el.set_attr("Cl", "0,0,0"),
        (None, _) if cl.is_empty() => {}
        (None, _) => el.set_attr("Cl", cl),
    }
    // A device without connectors has no `Nio=`.
    if !plan.keys.is_empty() || pt.is_none() {
        el.set_attr("Nio", &plan.keys.len().to_string());
    }
    // Minted-ref identity, in the GUI's observed attribute
    // order: `Ref=` after `Nio=`; `Analog=` or `Text=`, then
    // `LinkRefType=`, after `WF=`.
    if let Some(m) = mirror_of.get(&block.slug) {
        el.set_attr("Ref", &m.ref_uuid);
    }
    if let Some(v) = carried("LtE") {
        el.set_attr_raw("LtE", v);
    }
    match (res, carried("WF")) {
        (Some(_), Some(v)) => el.set_attr_raw("WF", v),
        (Some(_), None) => {}
        (None, _) if message_ref || wf.is_empty() => {}
        (None, _) => el.set_attr("WF", wf),
    }
    if res.is_none()
        && let Some(o) = lock.objects.get(&block.slug)
        && !o.states.is_empty()
    {
        special_states(&mut el, &block.block_type, block_version, &o.states);
    }
    if let Some(m) = mirror_of.get(&block.slug) {
        match m.value {
            RefValue::Digital => {}
            RefValue::Analog => el.set_attr("Analog", "true"),
            RefValue::Text => el.set_attr("Text", "true"),
        }
        if let Some(code) = m.link_type {
            el.set_attr("LinkRefType", &code.to_string());
        }
    }
    if block.block_type == "VirtualIn" {
        virtual_in_attrs(&mut el, &block.slug, managed_attrs, res)?;
    }
    // A fresh virtual or Modbus object: its settings and the
    // defaults a save gives one, in the order the save writes them.
    if res.is_none()
        && let Some(p) = pt
    {
        for (name, default) in p.mint_attrs {
            if matches!(*name, "Cl" | "Nio" | "WF") {
                continue;
            }
            match managed_attrs.get(&(block.slug.clone(), (*name).to_string())) {
                Some(v) => el.set_attr(name, v),
                None => {
                    if let Some(d) = default {
                        el.set_attr(name, d);
                    }
                }
            }
        }
    }
    if block.block_type == "Mode" && res.is_none() {
        el.set_attr("Mode", &next_mode.to_string());
        *next_mode -= 1;
    }
    // A fresh room or category names its permission group last.
    if res.is_none()
        && crate::logic::taxonomy::TYPES.contains(&block.block_type.as_str())
        && let Some(group) = lock
            .objects
            .get(&block.slug)
            .and_then(|o| o.companions.first())
    {
        el.set_attr("RGR", group);
    }
    // `At:` is a fixed time of day, `Typ="0"` (#248). Any other `Typ=`
    // is a time function (sunrise, an hour pulse …), and a fixed time
    // on it would mean something else. `Pulse:` claims `Typ=`.
    if block.block_type == "PulseAt"
        && claimed("Sec").is_some()
        && let Some(typ) = claimed("Typ")
            .map(String::as_str)
            .or_else(|| carried("Typ"))
        && typ != "0"
    {
        return Err(Error::Compile(format!(
            "block `{}`: `At:` sets a fixed time of day, but the block fires on a \
             time function (`Typ=\"{typ}\"`, set in Loxone Config). Remove `At:`, or \
             add `Pulse: \"time\"`.",
            block.slug
        )));
    }
    for param in attr_params(&block.block_type) {
        let name = attr_name(&block.block_type, param);
        // A cell of a row is written with the rows, see `push_children`.
        if crate::rows::is_slot(name) {
            continue;
        }
        // A claimed attribute the base element has is written where the
        // base has it, by the carried pass below.
        if res.is_some_and(|r| r.attrs.iter().any(|(n, _)| n == name)) {
            continue;
        }
        if let Some(v) = claimed(name) {
            el.set_attr(name, v);
        } else if res.is_none()
            && let Some(v) = crate::connectors::mint_default(&block.block_type, name)
        {
            el.set_attr(name, v);
        }
    }
    // A formula travels with its `Valid=`. Loxone Config checks a formula
    // only when its text is edited, not on load or save: an unchanged text
    // keeps the base's flag, and a new or changed one is `Valid="false"`
    // for Loxone Config to check.
    if block.block_type == "Formula"
        && let Some(text) = claimed("Formula")
    {
        let valid = res
            .and_then(|r| r.formula_valid.as_ref())
            .filter(|(base_text, _)| base_text == text)
            .map_or("false", |(_, valid)| valid.as_str());
        el.set_attr_raw("Valid", valid);
    }
    if let Some(r) = res {
        for (n, v) in &r.attrs {
            // On a ref block the mirror identity is compiler-owned
            // (recomputed from `mirrors:` above) — carrying the base's
            // copy verbatim would clobber a retarget. A GUI-owned
            // attribute the source binds (`Code:`, `At:`) takes
            // the claimed value here, at the base's position; the claim
            // wins over the carried copy.
            let compiler_owned = matches!(n.as_str(), "Cl" | "LtE" | "WF" | "IName")
                || (is_ref_type(&block.block_type)
                    && matches!(n.as_str(), "Ref" | "LinkRefType" | "Analog" | "Text"));
            if let Some(v) = claimed(n) {
                if attr_param(&block.block_type, n).is_some() {
                    el.set_attr(n, v);
                }
            } else if !compiler_owned {
                el.set_attr_raw(n, v);
            }
        }
    }
    // Loxone Config sets the averaging interval to 15 minutes when it turns
    // a load manager to a peak mode. Absent it would be 0.
    let peak = |mode: Option<&str>| matches!(mode, Some("1" | "2"));
    if block.block_type == "LoadShed"
        && claimed("pmI").is_none()
        && el.attr("pmI").is_none()
        && peak(el.attr("opMode"))
        && !peak(carried("opMode"))
        && let Some(at) = el.attrs.iter().position(|a| a.name == "opMode")
    {
        el.attrs.insert(
            at + 1,
            Attr {
                name: "pmI".into(),
                value: "900000".into(),
            },
        );
    }
    if let Some(v) = claimed(crate::constant::SLOT) {
        crate::constant::write(&mut el, v);
    }
    // What a save leaves out has no attribute: a bound `off` on an
    // unticked box of a virtual command or output, a bound 0 on a number.
    for param in attr_params(&block.block_type) {
        let name = attr_name(&block.block_type, param);
        if managed_attrs
            .get(&(block.slug.clone(), name.to_string()))
            .is_some_and(|v| omitted_value(&block.block_type, name, v))
        {
            el.remove_attr(name);
        }
    }
    Ok(el)
}

/// The block's connectors in spec order: GUI-owned ones verbatim,
/// the rest with their bound or stale `Def=`.
fn push_connectors(
    cx: &Rebuild,
    params: &Params,
    block: &BlockDecl,
    el: &mut Element,
) -> Result<()> {
    let Rebuild {
        managed, residue, ..
    } = *cx;
    let managed_defs = &params.managed_defs;
    let plan = &managed[&block.slug];
    let res = residue.get(&plan.uuid);
    for key in &plan.keys {
        // A GUI-owned (`Inv=`) connector is re-emitted verbatim at its
        // spec position; a parameter binding on it would be
        // silently overridden, so it is refused instead.
        if let Some(carried) = res.and_then(|r| r.gui_ports.get(key)) {
            if managed_defs.contains_key(&(block.slug.clone(), key.clone())) {
                return Err(Error::Compile(format!(
                    "block `{}`: connector `{key}` is inverted in Loxone Config, \
                         so its value cannot be set from source. Change it in Loxone Config instead.",
                    block.slug
                )));
            }
            el.push_child(carried.clone());
            continue;
        }
        let mut co = Element::new("Co");
        co.set_attr("K", key);
        if let Some(def) = managed_defs.get(&(block.slug.clone(), key.clone())) {
            // A bound 0 is no attribute, as a save writes it.
            if crate::connectors::def_written(def) {
                co.set_attr("Def", def);
            }
        } else if let Some(stale) = res.and_then(|r| r.stale_defs.get(key))
            && block.bindings().any(|b| {
                crate::port_names::key_or_raw(&block.block_type, &b.port) == key
                    && matches!(b.kind, BindingKind::Wire(_) | BindingKind::Expr(_))
            })
        {
            // A stale constant under a wire the source keeps.
            co.set_attr_raw("Def", stale);
        } else if plan.gui_defaults
            && let Some(def) = crate::gui_defaults::gui_default(&block.block_type, key)
        {
            // What Loxone Config places a new block with.
            co.set_attr("Def", def);
        } else if let Some(def) = crate::connectors::added_default(&block.block_type, key) {
            // What a newer block version adds the connector with.
            co.set_attr("Def", def);
        }
        // A connector the base brought with a value the source does not
        // state: writing another value would change it unseen.
        if let Some(Some(base)) = plan.taken.get(key)
            && co.attr("Def") != Some(base.as_str())
            && !block
                .bindings()
                .any(|b| crate::port_names::key_or_raw(&block.block_type, &b.port) == key)
        {
            let name = crate::port_names::name_of(&block.block_type, key);
            return Err(Error::Compile(format!(
                "block `{}`: the base config gives it the connector `{name}` with the value \
                 {base}, which the source does not state. Add `{name}: {base}` to the block.",
                block.slug
            )));
        }
        co.set_attr("U", &plan.ports[key]);
        el.push_child(co);
    }
    Ok(())
}

/// The block's child elements after its connectors: a message ref's
/// message, then the carried residue in base order or what a
/// save gives a fresh object.
fn push_children(
    cx: &Rebuild,
    lock: &Lockfile,
    params: &Params,
    fresh: &Fresh,
    block: &BlockDecl,
    el: &mut Element,
) -> Result<()> {
    let Rebuild {
        managed,
        residue,
        mirror_of,
        ..
    } = *cx;
    let managed_msgs = &params.managed_msgs;
    let pt = crate::periphery::periphery(&block.block_type);
    let plan = &managed[&block.slug];
    let res = residue.get(&plan.uuid);
    let message_ref = block.block_type == "OutputRefLM";
    // The message of a message ref follows its connectors, as
    // Loxone Config writes it: the target, the texts it sends on and off
    // (an empty one is left out), the least time between two messages, and
    // `NL="1"`, which every notification carries and no other target does.
    if message_ref && let Some(m) = mirror_of.get(&block.slug) {
        let msg = |k: &str| managed_msgs.get(&(block.slug.clone(), k.to_string()));
        let mut lm = Element::new("LoggerMailer");
        let target = message_target_attr(&m.target_type).expect("resolve_mirrors checked it");
        lm.set_attr(target, &m.ref_uuid);
        for k in ["On", "Off"] {
            if let Some(text) = msg(k).filter(|t| !t.is_empty()) {
                lm.set_attr(k, text);
            }
        }
        lm.set_attr(
            "MinimumTime",
            msg("MinimumTime").map_or(DEFAULT_MINIMUM_TIME_MS, String::as_str),
        );
        if m.target_type == NOTIFICATION {
            lm.set_attr("NL", "1");
        }
        el.push_child(lm);
    }
    if let Some(r) = res {
        for c in &r.children {
            el.push_child(c.clone());
        }
        // Attributes and connectors in the order the base wrote them.
        // Loxone Config's order differs from ours (it writes
        // `Desc=` right after `Type=`, 17.2 moves a connector).
        el.attrs = in_base_order(std::mem::take(&mut el.attrs), |a| {
            r.attr_order.iter().position(|n| *n == a.name)
        });
        order_connectors(el, &r.co_order);
    } else if let Some(p) = pt {
        for (name, attrs, open) in p.mint_children {
            let mut c = Element::new(*name);
            for (k, v) in *attrs {
                c.set_attr(k, v);
            }
            c.self_closing = !open;
            el.push_child(c);
        }
    } else if block.block_type == "VirtualIn" {
        // What a save gives a fresh virtual input (oracle session
        // 18): shown in the app, one decimal — the GUI's from then on.
        let mut io = Element::new("IoData");
        io.set_attr("Visu", "true");
        io.set_attr("St", "2");
        el.push_child(io);
        let mut display = Element::new("Display");
        display.set_attr("Type", "1");
        display.set_attr("Unit", "<v.1>");
        display.set_attr("StateOnly", "true");
        el.push_child(display);
    } else if let Some(rows) = crate::rows::of(&block.block_type) {
        let ids = lock
            .objects
            .get(&block.slug)
            .map_or(&[][..], |o| o.companions.as_slice());
        for row in rows.mint(ids) {
            el.push_child(row);
        }
    }
    crate::logic::schedule::give_days(el, res.is_none());
    if res.is_none()
        && let Some(d) = save_defaults(&block.block_type, &fresh.block_version)
    {
        if d.shown {
            let mut io = Element::new("IoData");
            io.set_attr("Visu", "true");
            el.push_child(io);
        }
        if d.root
            && let Some(states) = lock.objects.get(&block.slug).map(|o| &o.states)
            && states.len() == d.uuids()
            && let Some(uuid) = states.last()
        {
            // The tree of an energy flow monitor without meters.
            let mut root = Element::new("root");
            root.set_attr("u", uuid);
            root.set_attr("t", "5");
            root.set_attr("ctrlUuid", el.attr("U").unwrap_or_default());
            root.set_attr("rst", "true");
            root.set_attr("rstName", "");
            el.push_child(root);
        }
        if let Some(n) = d.history {
            let mut history = Element::new("COHist");
            history.set_attr("TRK_NE", n);
            history.set_attr("TRK_MAX", "100");
            el.push_child(history);
        }
    }
    for param in crate::rows::params(&block.block_type) {
        let slot = attr_name(&block.block_type, param);
        if let Some(v) = params
            .managed_attrs
            .get(&(block.slug.clone(), slot.to_string()))
        {
            let left_out = omitted_value(&block.block_type, slot, v);
            if !crate::rows::write(el, slot, (!left_out).then_some(v.as_str())) {
                return Err(Error::Compile(format!(
                    "block `{}`: `{param}:` has no row in the file. Save the project once in \
                     Loxone Config, which creates the rows.",
                    block.slug
                )));
            }
        }
    }
    Ok(())
}

/// Inserts a built element: an object of the tree into its folder or
/// device, a block into its pinned page.
fn insert_block(
    doc: &mut LoxoneDoc,
    page_index: &DocIndex,
    cx: &Rebuild,
    block: &BlockDecl,
    el: Element,
) -> Result<()> {
    let Rebuild { managed, snap, .. } = *cx;
    let BaseSnapshot {
        base_page_order,
        base_tree_order,
        ..
    } = snap;
    let pt = crate::periphery::periphery(&block.block_type);
    let plan = &managed[&block.slug];
    // The object tree: a device or I/O goes into its folder or
    // device by UUID — inserting a device shifts its siblings' paths.
    if pt.is_some() {
        let order = base_tree_order.get(&plan.page_uuid);
        let container = find_c_mut(&mut doc.xml.root, &plan.page_uuid).ok_or_else(|| {
            Error::Compile(format!(
                "block `{}`: the object `{}` it goes into is not in the config",
                block.slug, plan.page_uuid
            ))
        })?;
        if let Some(f) = container_type(&block.block_type)
            && container.attr("Type") != Some(f)
        {
            return Err(Error::Compile(format!(
                "block `{}`: object `{}` is a `{}`, not a {f}",
                block.slug,
                plan.page_uuid,
                container.attr("Type").unwrap_or("?")
            )));
        }
        insert_in_page(container, el, order.map_or(&[], Vec::as_slice));
        return Ok(());
    }
    let page_path = page_index.by_uuid.get(&plan.page_uuid).ok_or_else(|| {
        Error::Compile(format!(
            "the page `{}` recorded for block `{}` no longer exists in the \
                 base config; re-pin it by editing the lockfile entry's page_uuid \
                 (or remove the block from the lock to place it afresh)",
            plan.page_uuid, block.slug
        ))
    })?;
    let page = doc.element_at_mut(page_path).expect("indexed path");
    let want = container_type(&block.block_type).unwrap_or("Page");
    if page.attr("Type") != Some(want) {
        return Err(Error::Compile(format!(
            "object `{}` recorded as the page for block `{}` is a `{}`, not a {want}",
            plan.page_uuid,
            block.slug,
            page.attr("Type").unwrap_or("?")
        )));
    }
    // A VirtualIn's folder is no page: its order is the tree's.
    let order = base_page_order
        .get(&plan.page_uuid)
        .or_else(|| base_tree_order.get(&plan.page_uuid));
    insert_in_page(page, el, order.map_or(&[], Vec::as_slice));
    Ok(())
}

/// The UUIDs a save gives a fresh block for its app entry, from the lock:
/// the special states come first there, the further lists after them. The
/// one of its `<root>` is the last, see [`push_children`].
fn special_states(el: &mut Element, block_type: &str, version: &str, uuids: &[String]) {
    let mut special = uuids;
    if let Some(d) = save_defaults(block_type, version)
        && d.uuids() == uuids.len()
    {
        let mut rest;
        (special, rest) = uuids.split_at(d.special);
        for (attr, n) in d.lists {
            let list;
            (list, rest) = rest.split_at(*n);
            el.set_attr(attr, &list.join(","));
        }
    }
    el.set_attr("SpStates", &special.join(","));
}

/// A VirtualIn's input-dialog attributes in the order a Loxone
/// Config save writes them. Each is the source's binding, else the base's
/// value, else (on a fresh mint only) what a save fills in: an analog input
/// gets `EnVal="true"`, a digital one the 0/1 range and its change filter.
/// A fresh analog input without a range also gets 0 to 100. A save adds none,
/// and an absent `MaxVal=` is 0: the input would read 0 whatever it is sent.
fn virtual_in_attrs(
    el: &mut Element,
    slug: &str,
    bound: &BTreeMap<(String, String), String>,
    res: Option<&Residue>,
) -> Result<()> {
    let bound = |n: &str| bound.get(&(slug.to_string(), n.to_string()));
    let carried = |n: &str| {
        res.and_then(|r| r.attrs.iter().find(|(a, _)| a == n))
            .map(|(_, v)| v.as_str())
    };
    let analog = match bound("Analog") {
        Some(v) if v == "true" || v == "false" => v.as_str(),
        Some(v) => {
            return Err(Error::Compile(format!(
                "block `{slug}`: `Analog:` is `on` or `off`, not `{v}`"
            )));
        }
        None => carried("Analog").unwrap_or("false"),
    };
    // A digital input's range is fixed at 0 to 1: a save rewrites any
    // other bound range.
    for name in ["MinVal", "MaxVal"] {
        if let Some(v) = bound(name)
            && let Some(e) = crate::connectors::save_rewrite_error(
                slug,
                "VirtualIn",
                name,
                (v, v),
                analog == "false",
            )
        {
            return Err(Error::Compile(e));
        }
    }
    let ranged = bound("MinVal").is_some() || bound("MaxVal").is_some();
    let fresh: &[(&str, &str)] = if analog == "true" && ranged {
        &[("Analog", "true"), ("EnVal", "true")]
    } else if analog == "true" {
        &[("Analog", "true"), ("EnVal", "true"), ("MaxVal", "100")]
    } else {
        &[
            ("Analog", "false"),
            ("MaxVal", "1"),
            ("MinChange", "0.5"),
            ("MinTime", "10"),
        ]
    };
    for name in [
        "Analog",
        "EnVal",
        "DefVal",
        "MinVal",
        "MaxVal",
        "MinChange",
        "MinTime",
    ] {
        if let Some(v) = bound(name) {
            el.set_attr(name, v);
        } else if let Some(v) = carried(name) {
            el.set_attr_raw(name, v);
        } else if res.is_none()
            && let Some((_, v)) = fresh.iter().find(|(n, _)| *n == name)
        {
            el.set_attr(name, v);
        }
    }
    Ok(())
}
