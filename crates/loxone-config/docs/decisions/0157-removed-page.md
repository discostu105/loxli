# D157: Deleting an empty page from source

Status: accepted (2026-12-23), amends [D56](0056-creating-pages.md)

## Context

The source creates pages (D56) and renames them ([D140](0140-page-rename.md)), but it could not delete one. A page whose
blocks moved elsewhere stayed in the program until somebody deleted it in Loxone Config. D56 left it out because deleting a
page deletes whatever else was drawn on it.

## Decision

`removed page "Title"` deletes the page with that title.

- **Only an empty page.** Empty means no element but the `<IoData>`. Anything else is an error that lists the blocks of the
  source and the objects drawn in Loxone Config. The compile checks its finished output, so the last blocks and the page can
  go in one compile.
- **A title that several pages have is an error**, as for a rename. So is the page Loxone Config makes for automatic rules
  (`SpNo=`), and a title that a `page` statement of the source names, also as `was:`.
- **A title no page has does nothing**, like a `removed` whose block is gone. `loxl lint` compares it with the config the
  source compiles onto and reports `stale-lifecycle`. The lockfile cannot tell: it does not know the pages Loxone Config made.
- **The lockfile remembers the page** (v12 `removed_pages`, page UUID → title) until a base lacks it. A compile onto a base
  from before the push gives the same bytes, with or without the statement
  ([D6](0006-removal-trichotomy.md)). Without the statement, a page that somebody has used, renamed or named in the source
  since is kept.
- **It has its own field**, not an entry in `removed`: that list deletes an object with all it contains.
- **The last page may go.** Loxone Config opens and saves a program without a page.

## Alternatives

- **Deleting the page with its file** would turn a moved or forgotten file into a deletion.
- **Deleting the drawn objects too**, with a flag, would delete logic the source has never shown.
- **A `page` argument** (`page "T" (removed: on)`) would need a file for a page that no longer exists.

## Evidence

On a Miniserver (firmware 17.3.12.11, 2026-12-23) a push deleted an empty page. The program loaded and came back the same.

Oracle session 136: deleting a page in Loxone Config removes its `<C Type="Page">` and nothing else, and the compile gives the
same program. A save keeps it with an empty semantic diff. `tests/pages.rs`.
