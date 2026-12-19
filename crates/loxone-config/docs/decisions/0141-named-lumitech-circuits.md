# D141: Naming a circuit from source, and its app entry

Status: accepted (2026-12-19)

## Context

A Lumitech circuit that drives logic (a program block for Hue lamps) has no actuator, so
[D96](0096-circuits-from-source.md) left it unnamed. Two things were wrong with that on a Miniserver
(issue #491, live tests in [loxone-format.md](../loxone-format.md), *LightController2 moods*):

- The movement mood left the unnamed circuit off. Every other mood set it.
- The app had no control for the circuit. The Miniserver took `AI<n>/temp(…)` for it all the same.

Naming the circuit fixed the first. The second needs the circuit in the app catalogue, which only a save
from Loxone Config wrote ([D72](0072-light-controllers-catalogue.md)).

## Decision

**The name.** `CircuitName<n>:` names the circuit `Circuit<n>:` declares.

- It writes `NameAI<n-1>=` and `PresM<n-1>="65535"`, and sets bit `n-1` of `COName=`, as a name typed
  into the mood editor does. D96 never wrote `COName=`; a typed name is the one case that needs it.
- A name from source replaces the circuit's name. Without the parameter a name stays, as before.
- It needs `Circuit<n>:` on the same block, so the kind is never left to guess.
- `decompile` and `adopt` do not write it. The name stays with the controller, and a recompile is
  byte-identical.

**The catalogue.** A named circuit without a capability whose moods all carry prefix 5 is a
`ColorPickerV2` with `pickerType` `Lumitech` and 1000–16000 K. For the masters it counts as a colour.

**A listed controller.** D61 carried names, rooms and members into an existing entry, never circuits. A
push now rewrites a listed controller's `details` and `subControls` when the entry holds nothing but
what the live program derives. An entry may lack a circuit the live program names already: an earlier
push named it and left the catalogue behind.

**A push for the catalogue alone.** When the Miniserver runs the compiled program and only the
catalogue is behind, `loxli config push` uploads it. Before, it said there was nothing to push.

**Lint.** `unnamed-circuit` reports a Lumitech circuit without a name that the movement mood gives a
value.

## Evidence and its limits

- The Lumitech entry: one controller with one such circuit, written by Loxone Config 17.2. Lox Logic
  reproduces its `details` and `subControls`.
- The masters next to a Lumitech circuit follow the rule for colours. No save of Loxone Config shows
  them. On a Miniserver they work after a push: the states report values, and `masterValue` and
  `masterColor` set the Lumitech circuits (2026-12-19, four controllers).
- The push for the catalogue alone ran on the same Miniserver: the program stayed byte-identical, and it
  served the new catalogue.

## Alternatives

- **Name the circuit after the block its output feeds.** One program block often takes several circuits
  of several controllers, so the title says little.
- **Lift the name in `decompile`.** It would add a parameter to every adopted controller for a value the
  base already keeps.
- **Leave a stale entry for the next save from Loxone Config.** A project pushed from source may never
  see one.
