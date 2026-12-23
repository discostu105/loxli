# D151: App entries for the function blocks

Status: accepted (2026-12-22), extends [D61](0061-app-catalogue.md) and [D66](0066-app-blocks.md), extended by
[D156](0156-app-entries-trees.md)

## Context

The app reads `LoxAPP3.json`, which only Loxone Config writes. A push adds an entry for a new control when Lox Logic knows
the entry of its type (D61, D66). It knew 22 types, of objects this installation already had. A new alarm, room
controller or presence detector stayed out of the app until someone saved the project in Loxone Config (#190).

There was no way to see an entry without a save to a Miniserver. Loxone Config in a sandbox, connected to a stand-in, now
writes them for any project ([oracle-wine.md](../oracle-wine.md), *A stand-in for the Miniserver*).

## Decision

- **Entries for 64 types.** The new ones are a table of states per block type (`src/catalogue/blocks.rs`) and a function
  for the details. A setting whose entry was not seen gives no entry, and the push says so.
- **The compile mints what the entry names.** A new block gets its special states, and a light controller and a room
  controller their further UUIDs, pinned in the lock (`states`). The number belongs to the block version, so most types
  get them at version 179 only.
- **The catalogue's language.** Loxone Config's own texts are written in German or English, by `msInfo.languageCode`. An
  entry with such a text is left for a save in any other language.
- **The self-check of D61 stays.** Before a push adds an entry, Lox Logic must reproduce every listed entry of the same
  type. A master colour with the range an older loxli wrote passes, so that one old entry does not block new
  controllers. It is not rewritten.

## Not decided

- **A block that an older loxli pushed** has no special states and no entry. The compile does not add them later, because
  the block's identity is the base's by then. One save in Loxone Config adds both.
- `EFM`, `Intercom`, `NfcCodeTouch` and a wallbox manager with wallboxes: see [D156](0156-app-entries-trees.md).

## Evidence

Live, firmware 17.3.12.11, 2026-12-22: 46 new blocks showed up in the app in their room and category, and each one's
page opened. A `SpotOpt` without prices made the app log an error.

Oracle session 134 ([oracle-sessions.md](../oracle-sessions.md)), `tests/app_entries.rs`, and the tests in
`src/catalogue.rs` and `src/catalogue/blocks.rs`. `LOXL_CATALOGUE_CORPUS=<dir> cargo test -p loxone-config --lib
the_entries_of_real_saves` compares the entries with a directory of real saves.
