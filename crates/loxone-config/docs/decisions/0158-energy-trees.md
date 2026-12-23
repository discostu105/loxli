# D158: The trees of energy flow monitors and wallbox managers from source

Status: accepted (2026-12-23), extends [D156](0156-app-entries-trees.md) and [D39](0039-attribute-claims.md)

## Context

An energy flow monitor (`EFM`) shows the meters of its tree, a wallbox manager (`WBEM`) shares power among the wallboxes of
its own. Both trees were set in a dialog of Loxone Config only. A new meter from source reached the energy flow after
somebody had opened that dialog.

## Decision

`<monitor>.meters = (…)` and `<manager>.wallboxes = (…)` are claims on the whole tree.

- **One nested list.** What stands in the parentheses behind a name is below it: `haus (pumpe, licht)`. `group "Title" (…)`
  is a group. The settings of a level stand in its list: `Rest:`, `Fuse:`, `Icon:`.
- **`grid` and `producer` in front of a name** say what a meter is. Consumer is the default and not written. A storage, a
  wallbox and a node with others below it need no word, because the dialog offers no choice either.
- **What the dialog cannot make is an error**: a producer with meters below it, a wallbox below a wallbox, a wallbox in two
  managers, `Rest:` without meters.
- **A tree that says the same is not written.** UUIDs and icons stay as Loxone Config left them. A changed tree keeps the
  UUID of every node that stays, wherever it moves.
- **The compile writes what the dialog writes**: `Rec=` and `WBEM=` on the blocks, statistics for a block that joins, the
  states, and a nested meter for each rest.
- **A new monitor shows the rest**, with or without a claim, as one inserted in Loxone Config does. `Rest:` left out of a
  claim means no rest.
- **A block the compile deletes leaves its trees**, also those without a claim, and what was below it moves up. Loxone Config
  leaves a node that points nowhere.
- **Titles follow.** A renamed meter is renamed in the trees and in the app's entry.
- **No lock state**, as with `.members`: withdrawing the claim leaves the last tree.
- **The semantic fingerprint has the trees** (version 23), so `loxl drift` reports a change made in the dialog.

The app's entry follows a changed tree. That also ends two gaps D156 had left open: a monitor with a meter for the rest, and
meters and wallboxes without a room.

An entry may name states the block does not have, when it is from another save than the program. The app cannot show those
values. The compile puts them right when nothing else differs.

## Alternatives

- **A named set** (`flow haus … end`, then `x.meters = haus`) like moods. A tree belongs to one monitor, so a name would only
  be one more thing to keep in step.
- **A setting on the meter** (`Flow: fluss, Below: haus`). A meter can be in several monitors, and the order of the nodes
  would have no place.
- **Keeping the node of a deleted meter**, as Loxone Config does. The app shows such a node without a value.

## Evidence

Oracle session 137 ([oracle-sessions.md](../oracle-sessions.md)), `tests/trees.rs` and `tests/app_entries.rs`. The claim for
a real monitor with 32 meters, written from its config, compiles to the same bytes.

On a Miniserver (firmware 17.3.12.11) a monitor with grid, producer, storage, a meter below another and a group gave the
right consumption and rests, also after a push moved one meter and removed another. A wallbox manager with a group and
fuses loaded without a message. How it shares power among cars is untested: no wallbox had one.
