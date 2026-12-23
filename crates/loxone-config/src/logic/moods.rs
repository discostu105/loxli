//! LightController2 moods from source.
//!
//! A `<controller>.moods = <set>` claim makes the controller's mood list
//! exactly the set's moods, in order, plus the built-in off mood
//! (`SID="778"`), which every controller keeps and source never lists.
//! A mood keeps its identity by name (or by the one `was` gives): one the controller already has
//! keeps its `UUID=`, `SID=`, `CID=` and flags (`Move=` — the motion
//! mood; `ReadOnly=`), only its circuit values are written. A new one is
//! minted the way Loxone Config numbers them — the lowest free `SID` from
//! 1 (776–778 are the built-ins), the lowest free `CID` above the off
//! mood's — and a mood the set leaves out is deleted, unless the
//! controller depends on it: a built-in (`SID` 776/777) or one
//! `<LSConfig>` names (`OpM=`/`ScMv=`) stays and is reported.
//!
//! The circuit values follow each circuit's kind, read off the existing
//! moods ([`crate::moods`]); a claim whose moods already match is a
//! no-op, byte for byte. The lock pins the UUID of each mood the compiler
//! minted until a base carries it ([`crate::lock::Lockfile::moods`]).
//!
//! Decompile and adopt read it the other way round ([`lift`]): a
//! controller's own moods become the lines of a set, which compile back
//! to the same bytes.
//!
//! A controller of the source without moods is one no Loxone Config save
//! has written yet. It gets what that save would write, with or without a
//! claim: the stock moods "Viel Licht" and "Aus" and their behaviour
//! defaults ([`seed`]). The controller's entry in the app names the first.

use super::ast::{Module, MoodLine, MoodSetting, MoodsClaim, MoodsDecl, Value};
use crate::connectors::{CIRCUIT_KINDS, LUMITECH_PREFIX, circuit_name_param, circuit_param};
use crate::doc::LoxoneDoc;
use crate::error::{Error, Result};
use crate::moods::{MoodValue, Moods, OFF_SID, encode, settings};
use crate::uuid::Minter;
use crate::xml::{Element, Node};
use std::collections::{BTreeMap, BTreeSet};

/// The built-in moods source may list but never drop: the alarm-clock
/// mood (776) and "Viel Licht" (777, the motion mood of every observed
/// controller). 778, the off mood, is never listed at all.
const BUILTIN_SIDS: [&str; 3] = ["776", "777", OFF_SID];

/// Write every claimed mood set onto its controller in the compiled doc,
/// and the stock moods onto a managed controller that has none. `uuid_of` maps extern and managed slugs to their object UUIDs; new
/// moods take their UUIDs from `minter`.
pub(crate) fn apply(
    doc: &mut LoxoneDoc,
    module: &Module,
    uuid_of: &BTreeMap<String, String>,
    pinned: &BTreeMap<String, BTreeMap<String, String>>,
    minter: &mut Minter,
) -> Result<BTreeMap<String, BTreeMap<String, String>>> {
    let mut minted: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let declared = circuits(doc, module, uuid_of)?;
    let managed: Vec<&str> = module
        .blocks()
        .filter(|b| b.block_type == "LightController2")
        .map(|b| uuid_of[&b.slug].as_str())
        .collect();
    if module.moods_claims().next().is_none() && managed.is_empty() {
        return Ok(minted);
    }
    let path_of: BTreeMap<String, Vec<usize>> = doc
        .objects()
        .iter()
        .map(|o| (o.uuid.clone(), o.path.clone()))
        .collect();
    let mut claimed: BTreeMap<&str, &str> = BTreeMap::new();
    let mut claims: BTreeMap<&str, (&MoodsClaim, &MoodsDecl)> = BTreeMap::new();
    for c in module.moods_claims() {
        let uuid = uuid_of[&c.slug].as_str();
        if let Some(other) = claimed.insert(uuid, &c.slug) {
            return Err(Error::Compile(format!(
                "`{c}` and `{other}.moods = …` claim the moods of the same controller \
                 ({uuid}). Keep one."
            )));
        }
        let set = module
            .mood_sets()
            .find(|s| s.name == c.moods)
            .expect("validate admitted only declared mood sets");
        claims.insert(uuid, (c, set));
    }
    let english = in_english(doc);
    let controllers: BTreeSet<&str> = claims.keys().copied().chain(managed).collect();
    for uuid in controllers {
        let claim = claims.get(uuid);
        let fail = |m: String| match claim {
            Some((c, _)) => Error::Compile(format!("`{c}`: {m}")),
            None => Error::Compile(m),
        };
        let el = doc
            .element_at_mut(&path_of[uuid])
            .expect("object path from objects()");
        if el.attr("Type") != Some("LightController2") {
            return Err(fail(format!(
                "{uuid} is a {:?}, not a LightController2",
                el.attr("Type")
            )));
        }
        // A mood new to the controller takes the UUID an earlier compile
        // minted for it, else a fresh one; either way the lock keeps it.
        let lock_entry = minted.entry(uuid.to_string()).or_default();
        let mut mint = |name: &str| {
            let u = pinned
                .get(uuid)
                .and_then(|m| m.get(name))
                .cloned()
                .unwrap_or_else(|| minter.mint_object().to_string());
            lock_entry.insert(name.to_string(), u.clone());
            u
        };
        if Moods::read(el).is_none() {
            let earlier = |name| pinned.get(uuid).is_some_and(|m| m.contains_key(name));
            // A set names the German ones.
            let names = match claim {
                Some(_) => GERMAN,
                None if earlier(GERMAN[0]) => GERMAN,
                None if english || earlier(ENGLISH[0]) => ENGLISH,
                None => GERMAN,
            };
            seed(el, names, &mut mint);
        }
        if let Some(d) = declared.get(uuid) {
            write_circuits(el, d);
        }
        if let Some((_, set)) = claim {
            let have = Moods::read(el).expect("seeded");
            let want = values(set, &have).map_err(fail)?;
            rewrite(el, &have, &want, &mut mint).map_err(fail)?;
        }
    }
    minted.retain(|_, m| !m.is_empty());
    Ok(minted)
}

/// The names of the stock moods, everything on and everything off, in the
/// language Loxone Config runs in.
type StockNames = [&'static str; 2];
const GERMAN: StockNames = ["Viel Licht", "Aus"];
const ENGLISH: StockNames = ["Bright", "Off"];

/// Whether an English Loxone Config made the project's controllers. The off
/// mood is read-only, so its name tells.
pub(super) fn in_english(doc: &LoxoneDoc) -> bool {
    let mut names = Vec::new();
    for o in doc.objects() {
        let Some(el) = doc.element_at(&o.path) else {
            continue;
        };
        let scenes = el.child_elements().filter(|c| c.name == "LightscenesC");
        names.extend(
            scenes
                .flat_map(|s| s.child_elements())
                .filter(|m| m.attr("SID") == Some(OFF_SID))
                .filter_map(|m| m.attr("Name")),
        );
    }
    !names.is_empty() && names.iter().all(|n| *n == ENGLISH[1])
}

/// The circuits a managed controller declares (`Circuit<n>:`).
struct Declared {
    circuits: Vec<Circuit>,
}

/// A declared circuit.
struct Circuit {
    /// The circuit behind `AQ<n>`
    n: usize,
    /// The mood prefix of its kind
    prefix: u32,
    /// The name to write: the one source gives (`CircuitName<n>:`), or the
    /// one a circuit without a name takes
    name: Option<String>,
    /// Source gives the name, as typing it into the mood editor does
    typed: bool,
}

/// The declared circuits of every managed LightController2, by controller
/// UUID. A circuit takes the name source gives it (`CircuitName<n>:`). One
/// without a name yet is named by [`circuit_name`].
fn circuits(
    doc: &LoxoneDoc,
    module: &Module,
    uuid_of: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Declared>> {
    let mut out = BTreeMap::new();
    let objects = doc.objects();
    let mut feeds: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, o) in objects.iter().enumerate() {
        let el = doc.element_at(&o.path).expect("path from objects()");
        for p in crate::doc::ports(el) {
            for src in p.inputs {
                feeds.entry(src).or_default().push(i);
            }
        }
    }
    for b in module.blocks() {
        let kinds: Vec<(usize, &Value)> = b
            .params()
            .filter_map(|(k, v)| Some((circuit_param(&b.block_type, k)?, v)))
            .collect();
        if kinds.is_empty() {
            continue;
        }
        let uuid = &uuid_of[&b.slug];
        let fail =
            |n: usize, m: String| Error::Compile(format!("block `{}`: `Circuit{n}:` {m}", b.slug));
        let el = objects
            .iter()
            .find(|o| &o.uuid == uuid)
            .and_then(|o| doc.element_at(&o.path))
            .expect("a compiled managed block");
        let mut typed: BTreeMap<usize, String> = BTreeMap::new();
        for (k, v) in b.params() {
            if let Some(n) = circuit_name_param(&b.block_type, k) {
                typed.insert(n, module.resolve_value(v)?.to_string());
            }
        }
        let mut circuits = Vec::new();
        for (n, v) in kinds {
            let kind = module.resolve_value(v)?;
            let prefix = CIRCUIT_KINDS
                .iter()
                .find(|(k, _)| *k == kind)
                .map(|(_, p)| *p)
                .expect("validate admitted only circuit kinds");
            let have = el.attr_decoded(&format!("NameAI{}", n - 1));
            let name = match (typed.get(&n), have) {
                (Some(name), Some(have)) if have == name.as_str() => None,
                (Some(name), _) => Some(name.clone()),
                // The controller's own: an earlier compile or Loxone Config named it.
                (None, Some(_)) => None,
                (None, None) => {
                    circuit_name(doc, &objects, &feeds, el, n, prefix).map_err(|m| fail(n, m))?
                }
            };
            circuits.push(Circuit {
                n,
                prefix,
                name,
                typed: typed.contains_key(&n),
            });
        }
        out.insert(uuid.clone(), Declared { circuits });
    }
    Ok(out)
}

/// The name a declared circuit without one takes: the title of the
/// actuator `AQ<n>` drives, directly or through an `OutputRef`, as the
/// mood editor names it (oracle sessions 33 and 45). A Lumitech circuit's
/// value is meant for logic: one that drives no actuator has no title to
/// take and stays unnamed until source names it. Anything else the editor
/// was never seen to name is refused.
fn circuit_name<'a>(
    doc: &LoxoneDoc,
    objects: &'a [crate::doc::ObjectSummary],
    feeds: &BTreeMap<String, Vec<usize>>,
    el: &Element,
    n: usize,
    prefix: u32,
) -> std::result::Result<Option<String>, String> {
    let lumitech = prefix == LUMITECH_PREFIX;
    let port = crate::doc::ports(el)
        .into_iter()
        .find(|p| p.key == format!("AQ{n}"));
    let driven: Vec<&'a crate::doc::ObjectSummary> = port
        .and_then(|p| feeds.get(&p.uuid))
        .into_iter()
        .flatten()
        .map(|&i| &objects[i])
        .collect();
    // An `OutputRef` stands for the object it names.
    let actuator = |o: &'a crate::doc::ObjectSummary| -> Option<&'a crate::doc::ObjectSummary> {
        match o.block_type.as_str() {
            "OutputRef" => doc
                .element_at(&o.path)
                .and_then(|e| e.attr("Ref"))
                .and_then(|r| objects.iter().find(|x| x.uuid == r)),
            _ => Some(o),
        }
        .filter(|a| matches!(a.block_type.as_str(), "Actor" | "TreeAactor"))
    };
    if lumitech && !driven.iter().any(|o| actuator(o).is_some()) {
        return Ok(None);
    }
    let [o] = driven[..] else {
        return Err(if driven.is_empty() {
            format!(
                "AQ{n} drives no actuator, and the circuit is named after it. \
                 Wire AQ{n} to the light first"
            )
        } else {
            format!(
                "AQ{n} drives {} objects, and Lox Logic does not know which one \
                 Loxone Config names the circuit after. Set the circuit up in \
                 Loxone Config's mood editor",
                driven.len()
            )
        });
    };
    let Some(a) = actuator(o) else {
        return Err(format!(
            "AQ{n} drives a {}, not a relay or Tree actuator, which is all \
             Lox Logic has seen the mood editor name a circuit after. \
             A circuit whose value goes to logic is `\"lumitech\"`",
            o.block_type
        ));
    };
    let a_el = doc.element_at(&a.path).expect("path from objects()");
    if a_el.attr("CCap").is_some() {
        return Err(format!(
            "AQ{n} drives a colour actuator, and Lox Logic declares switch, dimmer \
             and Lumitech circuits only. Set the circuit up in Loxone Config's mood editor"
        ));
    }
    let Some(title) = a.title.clone().filter(|t| !t.is_empty()) else {
        return Err(format!(
            "AQ{n} drives an actuator without a title. Give it one"
        ));
    };
    Ok(Some(title))
}

/// Write the declared circuits onto the controller the way the mood
/// editor does (oracle session 45): a circuit without a name gets
/// `NameAI<n-1>=` and `PresM<n-1>="65535"`, placed in index order before
/// the sequencing lists; a name from source sets the circuit's bit in
/// `COName=`, as a typed one does; a circuit whose kind changes gets its
/// new prefix in every mood, with the value cleared, as the editor's *Typ*
/// does.
fn write_circuits(el: &mut Element, d: &Declared) {
    for &Circuit {
        n,
        prefix,
        ref name,
        typed,
    } in &d.circuits
    {
        let i = n - 1;
        if typed {
            let bit = 1u32 << i;
            let have: u32 = el.attr("COName").and_then(|v| v.parse().ok()).unwrap_or(0);
            if have & bit == 0 {
                let value = (have | bit).to_string();
                if el.attr("COName").is_some() {
                    el.set_attr("COName", &value);
                } else {
                    // Loxone Config writes it after the special states.
                    let at = el
                        .attrs
                        .iter()
                        .position(|a| a.name == "SpStates")
                        .map_or(el.attrs.len(), |p| p + 1);
                    el.attrs.insert(
                        at,
                        crate::xml::Attr {
                            name: "COName".into(),
                            value,
                        },
                    );
                }
            }
        }
        let key = format!("NameAI{i}");
        if let Some(name) = name
            && el.attr(&key).is_some()
        {
            el.set_attr(&key, name);
        } else if let Some(name) = name {
            // After the attributes of the circuits before it, else
            // before the first attribute that follows the circuits.
            let after = el.attrs.iter().rposition(|a| {
                ["NameAI", "CapAI", "PresM"].iter().any(|p| {
                    a.name
                        .strip_prefix(p)
                        .and_then(|k| k.parse::<usize>().ok())
                        .is_some_and(|k| k < i)
                })
            });
            let at = match after {
                Some(p) => p + 1,
                None => el
                    .attrs
                    .iter()
                    .position(|a| {
                        matches!(
                            a.name.as_str(),
                            "uuidSeqencing" | "uuidSeqenceIx" | "SpStates" | "COName"
                        ) || ["NameAI", "CapAI", "PresM"]
                            .iter()
                            .any(|p| a.name.starts_with(p))
                    })
                    .unwrap_or(el.attrs.len()),
            };
            el.attrs.insert(
                at,
                crate::xml::Attr {
                    name: format!("PresM{i}"),
                    value: "65535".into(),
                },
            );
            el.attrs.insert(
                at,
                crate::xml::Attr {
                    name: format!("NameAI{i}"),
                    value: crate::xml::escape(name).into_owned(),
                },
            );
        }
        let Some(scenes) = el.child_elements_mut().find(|c| c.name == "LightscenesC") else {
            continue;
        };
        for m in scenes
            .child_elements_mut()
            .filter(|c| c.name == "LightsceneC")
        {
            let key = format!("Q{n}");
            let q: u32 = m.attr(&key).and_then(|q| q.parse().ok()).unwrap_or(0);
            if q >> 28 != prefix {
                m.set_attr(&key, &(prefix << 28).to_string());
            }
        }
    }
}

/// What Loxone Config writes into a LightController2 on its first save
/// (17.2.8.28 and 17.3.12.11): the stock moods "Viel Licht" (every circuit
/// on, the motion mood) and "Aus", the mood behaviour, presence and HCL
/// defaults. A controller minted from source has none of it until then.
/// Missing children only: a child already there is the controller's own.
fn seed(el: &mut Element, [on, off]: StockNames, mint: &mut impl FnMut(&str) -> String) {
    let mut stock = |name: &str, flag: &str, sid: &str, cid: &str, q: &str| {
        let mut e = Element::new("LightsceneC");
        e.set_attr("Name", name);
        e.set_attr("UUID", &mint(name));
        e.set_attr(flag, "true");
        e.set_attr("Outputs", "18");
        e.set_attr("SID", sid);
        e.set_attr("CID", cid);
        for n in 1..=18 {
            e.set_attr(&format!("Q{n}"), q);
        }
        e
    };
    let mut scenes = Element::new("LightscenesC");
    scenes.set_attr("FC", "0040FFFF,008080FF,00FFFF80,0040FF40");
    scenes.set_attr("Outputs", "18");
    scenes.set_attr("Num", "2");
    scenes.push_child(stock(on, "Move", "777", "22", "1"));
    scenes.push_child(stock(off, "ReadOnly", OFF_SID, "11", "0"));
    let with = |name: &str, attrs: &[(&str, &str)]| {
        let mut e = Element::new(name);
        for (k, v) in attrs {
            e.set_attr(k, v);
        }
        e
    };
    let defaults = [
        scenes,
        with(
            "LSConfig",
            &[("OpM", OFF_SID), ("ScMv", "777"), ("ScAc", "1")],
        ),
        with("IoData", &[("Visu", "true"), ("Rating", "1")]),
        with(
            "PSD",
            &[
                ("As", "-2"),
                ("Ae", "1380"),
                ("Amin", "1"),
                ("Amax", "4"),
                ("Dmin", "30"),
                ("Dmax", "180"),
                ("V", "20"),
            ],
        ),
        with(
            "HCL",
            &[
                ("T", "2"),
                ("M", "0"),
                ("TMIN", "2000"),
                ("TMAX", "6500"),
                ("FROM", "0"),
                ("TO", "0"),
            ],
        ),
        with("COHist", &[("TRK_NE", "20"), ("TRK_MAX", "100")]),
    ];
    let order: Vec<String> = defaults.iter().map(|d| d.name.clone()).collect();
    for (i, d) in defaults.into_iter().enumerate() {
        if el.child_elements().any(|c| c.name == d.name) {
            continue;
        }
        // In front of the first one that comes later in a save.
        let later = |n: &Node| matches!(n, Node::Element(e) if order[i..].contains(&e.name));
        match el.children.iter().position(later) {
            Some(at) => el.children.insert(at, Node::Element(d)),
            None => el.push_child(d),
        }
    }
}

/// A mood of a set, for one controller.
struct Wanted<'a> {
    name: &'a str,
    /// The controller's mood it renames: one the controller has, while it
    /// has none of the new name yet.
    renames: Option<&'a str>,
    qs: Vec<u32>,
}

/// The set's moods as circuit values for this controller.
fn values<'a>(set: &'a MoodsDecl, have: &Moods) -> std::result::Result<Vec<Wanted<'a>>, String> {
    let prefixes = have.prefixes()?;
    let off = have.moods.iter().find(|m| m.is_off());
    set.moods()
        .map(|m| {
            if let Some(off) = off.filter(|o| o.name == m.name) {
                return Err(format!(
                    "mood \"{}\" is the controller's built-in off mood, which is always there. Leave it out of the set.",
                    off.name
                ));
            }
            let has = |name: &str| have.moods.iter().any(|h| !h.is_off() && h.name == name);
            Ok(Wanted {
                name: &m.name,
                renames: m.was.as_deref().filter(|was| has(was) && !has(&m.name)),
                qs: circuit_values(m, &prefixes)?,
            })
        })
        .collect()
}

fn circuit_values(m: &MoodLine, prefixes: &[u32]) -> std::result::Result<Vec<u32>, String> {
    let ctx = |s: &dyn std::fmt::Display| format!("mood \"{}\", `{s}`", m.name);
    let mut qs = Vec::with_capacity(prefixes.len());
    let all = m
        .settings
        .iter()
        .find(|s| s.circuit.is_none())
        .map_or(MoodValue::Off, |s| s.value);
    for (i, &prefix) in prefixes.iter().enumerate() {
        let explicit = m.settings.iter().find(|s| s.circuit == Some(i as u8 + 1));
        let q = match explicit {
            Some(s) => {
                encode(prefix, s.value).map_err(|e| format!("{}: AQ{} is {e}", ctx(s), i + 1))?
            }
            // `all` sets the circuits it fits: `all on` switches every
            // switch circuit on and leaves a colour circuit off unless the
            // mood names its colour.
            None => encode(prefix, all).unwrap_or(prefix << 28),
        };
        qs.push(q);
    }
    if let Some(s) = m
        .settings
        .iter()
        .find(|s| s.circuit.is_some_and(|n| usize::from(n) > prefixes.len()))
    {
        return Err(format!(
            "{}: the controller has {} circuits (AQ1 … AQ{})",
            ctx(s),
            prefixes.len(),
            prefixes.len()
        ));
    }
    Ok(qs)
}

/// Make the `<LightscenesC>` hold exactly `want` plus the off mood (and
/// whatever the controller cannot lose); nothing at all when it already
/// does.
fn rewrite(
    el: &mut Element,
    have: &Moods,
    want: &[Wanted],
    mint: &mut impl FnMut(&str) -> String,
) -> std::result::Result<(), String> {
    let current: Vec<(&str, &[u32])> = have
        .moods
        .iter()
        .filter(|m| !m.is_off())
        .map(|m| (m.name.as_str(), m.qs.as_slice()))
        .collect();
    let wanted: Vec<(&str, &[u32])> = want.iter().map(|w| (w.name, w.qs.as_slice())).collect();
    if current == wanted {
        return Ok(());
    }

    // `<LSConfig>` names moods by `SID`; read it before borrowing the
    // scenes mutably.
    let lsconfig: BTreeSet<String> = el
        .child_elements()
        .filter(|c| c.name == "LSConfig")
        .flat_map(|c| ["OpM", "ScMv"].into_iter().filter_map(|a| c.attr(a)))
        .map(String::from)
        .collect();
    let scenes = el
        .child_elements_mut()
        .find(|c| c.name == "LightscenesC")
        .expect("Moods::read found it");
    let old: Vec<Element> = scenes
        .child_elements()
        .filter(|c| c.name == "LightsceneC")
        .cloned()
        .collect();
    let is_off = |e: &Element| e.attr("SID") == Some(OFF_SID);
    let names: BTreeSet<&str> = want
        .iter()
        .flat_map(|w| [Some(w.name), w.renames])
        .flatten()
        .collect();
    let survives = |e: &Element| is_off(e) || names.contains(name_of(e).as_str());

    // A mood the controller depends on cannot go.
    for e in old.iter().filter(|e| !survives(e)) {
        let sid = e.attr("SID").unwrap_or("");
        let why = if BUILTIN_SIDS.contains(&sid) {
            "a built-in mood"
        } else if lsconfig.contains(sid) {
            "named by the controller's motion settings (`<LSConfig>`)"
        } else {
            continue;
        };
        return Err(format!(
            "mood \"{}\" is {why} (SID {sid}) and cannot be dropped. Keep it in the set, with any values you like.",
            name_of(e)
        ));
    }

    // Ids in use by the moods that stay; the built-in SIDs never go to a
    // new mood.
    let mut sids: BTreeSet<u32> = BUILTIN_SIDS.iter().filter_map(|s| s.parse().ok()).collect();
    let mut cids: BTreeSet<u32> = BTreeSet::new();
    for e in old.iter().filter(|e| survives(e)) {
        sids.extend(e.attr("SID").and_then(|s| s.parse::<u32>().ok()));
        cids.extend(e.attr("CID").and_then(|c| c.parse::<u32>().ok()));
    }
    let off_cid: u32 = old
        .iter()
        .find(|e| is_off(e))
        .and_then(|e| e.attr("CID"))
        .and_then(|c| c.parse().ok())
        .unwrap_or(7);

    let outputs = have.outputs.to_string();
    let mut moods: Vec<Element> = Vec::new();
    for Wanted { name, renames, qs } in want {
        let own = renames.unwrap_or(name);
        let mut m = match old.iter().find(|e| !is_off(e) && name_of(e) == own) {
            Some(e) => {
                let mut m = e.clone();
                if renames.is_some() {
                    m.set_attr("Name", name);
                }
                m
            }
            None => {
                let sid = (1..).find(|s| !sids.contains(s)).expect("unbounded");
                sids.insert(sid);
                let cid = (off_cid + 1..)
                    .find(|c| !cids.contains(c))
                    .expect("unbounded");
                cids.insert(cid);
                let mut m = Element::new("LightsceneC");
                m.set_attr("Name", name);
                m.set_attr("UUID", &mint(name));
                m.set_attr("Outputs", &outputs);
                m.set_attr("SID", &sid.to_string());
                m.set_attr("CID", &cid.to_string());
                m
            }
        };
        for (i, q) in qs.iter().enumerate() {
            m.set_attr(&format!("Q{}", i + 1), &q.to_string());
        }
        moods.push(m);
    }
    // The off mood keeps its place: first stays first, last stays last
    // (new moods go before it, where Loxone Config puts them), anywhere
    // else keeps its index.
    if let Some(pos) = old.iter().position(is_off) {
        let at = if pos == 0 {
            0
        } else if pos + 1 == old.len() {
            moods.len()
        } else {
            pos.min(moods.len())
        };
        moods.insert(at, old[pos].clone());
    }
    scenes.set_attr("Num", &moods.len().to_string());
    scenes
        .children
        .retain(|n| !matches!(n, Node::Element(e) if e.name == "LightsceneC"));
    scenes.children.extend(moods.into_iter().map(Node::Element));
    scenes.self_closing = false;
    Ok(())
}

fn name_of(e: &Element) -> String {
    e.attr_decoded("Name").unwrap_or_default().into_owned()
}

/// A controller's moods as the lines of a `moods` set — the decompile
/// and adopt side of a claim: every mood but the off mood, in order,
/// each circuit in source terms. Compiled back as a claim onto the same
/// controller it is a no-op, byte for byte. `None` when there is nothing
/// for source to own: no moods, or only the stock "Viel Licht" a first
/// Loxone Config save writes ([`seed`]). `Err` names what keeps the moods
/// from being written as a set; they stay with Loxone Config.
pub(super) fn lift(el: &Element) -> Option<std::result::Result<Vec<MoodLine>, String>> {
    let have = Moods::read(el)?;
    let moods: Vec<_> = have.moods.iter().filter(|m| !m.is_off()).collect();
    if let [m] = moods[..]
        && m.name == "Viel Licht"
        && m.sid.as_deref() == Some("777")
        && m.qs.iter().all(|&q| q == 1)
    {
        return None;
    }
    let lines = || {
        have.prefixes()?;
        let off = have.moods.iter().find(|m| m.is_off());
        let mut names: BTreeSet<&str> = BTreeSet::new();
        moods
            .iter()
            .map(|m| {
                if m.name.is_empty() {
                    return Err("a mood without a name".to_string());
                }
                if !names.insert(&m.name) || off.is_some_and(|o| o.name == m.name) {
                    return Err(format!("two moods named \"{}\"", m.name));
                }
                let settings = settings(&m.qs)
                    .into_iter()
                    .map(|(circuit, value)| {
                        let circuit = circuit.map(u8::try_from).transpose().map_err(|_| {
                            format!("{} circuits, more than source can name", have.outputs)
                        })?;
                        Ok(MoodSetting { circuit, value })
                    })
                    .collect::<std::result::Result<_, String>>()?;
                Ok(MoodLine {
                    name: m.name.clone(),
                    was: None,
                    settings,
                    comment: None,
                })
            })
            .collect()
    };
    Some(lines())
}
