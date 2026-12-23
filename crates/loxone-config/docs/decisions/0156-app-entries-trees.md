# D156: App entries for the energy flow monitor, wallbox manager, Code Touch and intercoms

Status: accepted (2026-12-23), extends [D151](0151-app-entries.md) and [D58](0058-lighting-moods.md), amended by
[D158](0158-energy-trees.md)

## Context

After D151 five blocks still waited for a save in Loxone Config (#190): the energy flow monitor (`EFM`), the wallbox
manager (`WBEM`) with wallboxes, the Code Touch (`NfcCodeTouch`), the intercom (`Intercom`), and a light controller
created without circuits.

## Decision

- **Entries for `EFM`, `WBEM`, `NfcCodeTouch` and `Intercom`**, and for `Doorcontroller`, the custom intercom, which
  shares most of its entry with `Intercom`. That makes 68 types.
- **A `Wallbox` under a manager** (`WBEM=`) and one that records have an entry too. Loxone Config turns recording on for
  a new wallbox, so without it hardly any wallbox had one.
- **A new `EFM` gets its `<root>` from the compile**, its UUID pinned in the lock (`states`). The entry names it.
- **Every light controller created from source gets the stock moods**, not only one with a claim or circuits. Its entry
  needs them, and the first save would add them. That also reaches one an older loxli pushed bare.
- **The moods are named "Viel Licht" and "Aus"**, or "Bright" and "Off" when every other controller of the project has an
  off mood named "Off". With a claim they stay German, because a set keeps the motion mood by that name.

## Left to Loxone Config

- **An `EFM` with a meter of its own for the rest.** Its dialog makes one. The entry has a node for that meter whose
  UUID is new in every save and stands nowhere in the program. A UUID of our own would probably work, but nobody has
  seen the app take one.
- **A `Doorcontroller` on a Loxone Intercom or an Intercom XL.** By Loxone's document the entry tells the two apart. How
  the program does is not known.
- **An `NfcCodeTouch` on an Air device**, and node kinds the dialogs do not write. They were not tried or are not clear.

## Not decided

- **Node titles of a listed `EFM` or `WBEM`** stay as they are when a push renames a meter. The names a `WindowsMonitor`
  lists have the same gap.
- **A block without a room.** Loxone Config lists a meter and a wallbox without one, Lox Logic does not.

## Evidence

Oracle session 135 ([oracle-sessions.md](../oracle-sessions.md)), `tests/app_entries.rs`, `tests/logic.rs` and the tests
in `src/catalogue/blocks.rs`.

On a Miniserver (firmware 17.3.12.11, 2026-12-23) a pushed `EFM`, `WBEM`, `Wallbox` and `LightController2` without circuits
opened in the web app. None had nodes, so an energy flow with meters has not been seen there. Neither have a Code Touch or
an intercom, which only pairing creates.
