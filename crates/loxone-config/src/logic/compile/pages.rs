//! `removed page "T"`: deletes a page nothing is on any more. Creating and
//! renaming pages is in the parent module.

use super::*;

/// What is on a page: the objects by name, the source's own first. A page of
/// its own holds nothing but its `<IoData>` (room and category).
fn contents(page: &Element, lock: &Lockfile) -> (Vec<String>, Vec<String>) {
    let slug_of: BTreeMap<&str, &str> = lock
        .objects
        .iter()
        .map(|(slug, o)| (o.uuid.as_str(), slug.as_str()))
        .collect();
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    for el in page.child_elements().filter(|c| c.name != "IoData") {
        match el.attr("U").and_then(|u| slug_of.get(u)) {
            Some(slug) => ours.push(format!("`{slug}`")),
            None => theirs.push(format!(
                "{} {:?}",
                el.attr("Type").unwrap_or(&el.name),
                el.attr_decoded("Title").unwrap_or_default()
            )),
        }
    }
    (ours, theirs)
}

/// The first names of `all`, and how many more there are.
fn some_of(all: &[String]) -> String {
    const SHOWN: usize = 5;
    let mut s = all[..all.len().min(SHOWN)].join(", ");
    if all.len() > SHOWN {
        s.push_str(&format!(" and {} more", all.len() - SHOWN));
    }
    s
}

/// Deletes the pages the source names with `removed page`, last of all, when
/// it shows what is still on them. Loxone Config deletes a page with all that
/// is drawn on it; here a page that holds anything is refused.
///
/// The lock remembers a deleted page while the base has it, so the statement
/// may go right after the compile, as for a block. Without the statement a
/// page somebody has drawn on since is left alone.
pub(super) fn remove_pages(
    doc: &mut LoxoneDoc,
    module: &Module,
    lock: &mut Lockfile,
) -> Result<()> {
    let wanted: BTreeSet<&str> = module.removed_pages().map(|p| p.title.as_str()).collect();
    let pending = std::mem::take(&mut lock.removed_pages);
    if wanted.is_empty() && pending.is_empty() {
        return Ok(());
    }
    let pages: Vec<(String, String, Vec<usize>)> = page_list(doc);
    let mut gone: BTreeMap<String, String> = BTreeMap::new();
    for title in wanted {
        let titled: Vec<_> = pages.iter().filter(|(_, t, _)| t == title).collect();
        let (uuid, path) = match titled[..] {
            [] => continue, // deleted already, or a typo: the lint says
            [(uuid, _, path)] => (uuid, path),
            _ => {
                return Err(Error::Compile(format!(
                    "`removed page {title:?}`: {} pages have this title. Rename the one you \
                     mean in Loxone Config.",
                    titled.len()
                )));
            }
        };
        let page = doc.element_at(path).expect("path from objects()");
        if page.attr("SpNo").is_some() {
            return Err(Error::Compile(format!(
                "`removed page {title:?}`: Loxone Config made this page for its rules. Only \
                 Loxone Config can delete it."
            )));
        }
        let (ours, theirs) = contents(page, lock);
        let mut msg = String::new();
        if !ours.is_empty() {
            msg.push_str(&format!(
                " It holds {} of the source: delete them with `removed <name>` or move them to \
                 the file of another page.",
                some_of(&ours)
            ));
        }
        if !theirs.is_empty() {
            msg.push_str(&format!(
                " It holds what the source does not manage: {}. Delete or move that in Loxone \
                 Config.",
                some_of(&theirs)
            ));
        }
        if !msg.is_empty() {
            return Err(Error::Compile(format!(
                "`removed page {title:?}`: the page is not empty.{msg}"
            )));
        }
        gone.insert(uuid.clone(), title.to_string());
    }
    let named: BTreeSet<&str> = (module.items.iter())
        .filter_map(|i| match i {
            Item::Page(p) => Some(p.title.as_str()),
            _ => None,
        })
        .collect();
    for (uuid, title) in pending {
        let Some((_, now, path)) = pages.iter().find(|(u, _, _)| *u == uuid) else {
            continue; // the removal has reached the base
        };
        let page = doc.element_at(path).expect("path from objects()");
        let (ours, theirs) = contents(page, lock);
        if *now == title && !named.contains(title.as_str()) && ours.is_empty() && theirs.is_empty()
        {
            gone.insert(uuid, title);
        }
    }
    for uuid in gone.keys() {
        doc.remove_by_uuid(uuid);
    }
    lock.removed_pages = gone;
    Ok(())
}
