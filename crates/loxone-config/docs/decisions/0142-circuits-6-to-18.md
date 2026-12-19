# D142: Circuits 6 to 18, and the app entry of a deleted control

Status: accepted (2026-12-19)

## Context

[D96](0096-circuits-from-source.md) declared the circuits `AQ1` to `AQ5` and refused the rest: no real
config showed the settings of a sixth circuit. A room with more than five lights then needed a second
controller, and a mood covers one controller only.

Deleting a controller in the same change showed a second gap. [D61](0061-app-catalogue.md) keeps the app
entry of a deleted control while another entry names it, such as a central block's list. Once the list
no longer named it, the entry stayed for good: the next push found the control in neither config and
took the leftover for staleness from an older push, which D61 does not touch.

## Evidence

- Oracle session 99 ([oracle-sessions.md](../oracle-sessions.md)): circuits 6, 7, 8, 12 and 18, written
  as D96 writes the first five, survive an open and save in Loxone Config 17.3. The mood editor lists
  18 circuits and shows these with their names, kinds and mood values. A name typed there for circuit 9
  wrote `NameAI8=`, `PresM8=` and bit 8 of `COName=`.
- A Miniserver ran a controller with eight circuits, six of them Lumitech, and set each one from its
  moods ([loxone-format.md](../loxone-format.md), *The mood editor's circuits*).
- In that installation every control of the catalogue is an object of the program (148 of 148).

## Decision

**Circuits.** `Circuit1:` … `Circuit18:` and `CircuitName1:` … `CircuitName18:`, one per output. The
attributes and the mood values are the ones D96 and [D141](0141-named-lumitech-circuits.md) write, at
the circuit's index.

**The catalogue.** An entry whose control is an object of neither the live nor the compiled program goes,
unless another entry names it. A push that rewrites the list naming a deleted control deletes the
control's entry in the same run.

## Not decided

- The circuit inputs of circuits 9 to 18 are not in the connector table. Nothing wired them yet.
- `removed <slug>` leaves what names the deleted object elsewhere: a right (`<PRM>`), an alarm's
  `Objects=`, and a central block's `rec=` without a `.members` claim. Loxone Config opens such a file
  without a message (session 100). What it removes itself when a block is deleted there is not recorded.

## Rejected

- Removing every catalogue entry that the catalogue rules would not write. D61's reason stands: that
  would mean trusting the rules for every entry.
