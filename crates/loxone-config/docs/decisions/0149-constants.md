# D149: Constants from source, and the lint for values the Miniserver ignores

Status: accepted (2026-12-22), extends [D101](0101-hardware-declarations.md)

## Context

`MeterDig(…, Active: on)` compiles to `Def="1"`, and the meter never runs (#496). A text on a program's text input
compiles too, and the program reads an empty text (#493). Loxone Config has an object for such inputs, the `Constant`,
which source could only use as an extern.

## Decision

- **`Constant` is declared like an operating mode.** `Value:` takes a number or `on`/`off`, and stands for the three
  attributes Loxone Config uses (`Analog=`, `Constant=`, `AnalogConstant=`). One setting cannot contradict itself.
- **A fourth decimal is refused.** A save would round it, and 0.0004 would become 0.
- **`loxl lint` reports a value the Miniserver ignores** (`ignored-constant`). It covers the inputs that were measured:
  `TextIn1` to `TextIn3` of a program, a text on a `Memory`, and `Active` of a `MeterDig`.
- **The compile still accepts such a value.** A project that has one would otherwise stop compiling, and a later
  firmware may read it.
- **The compile does not put a `Constant` in front by itself.** It would create an object the source does not name.

## Not decided

- Other digital inputs. No config of the corpus has a value on one, but nobody has measured what the Miniserver does.

## Evidence

Oracle session 130 ([oracle-sessions.md](../oracle-sessions.md)), *Constants* in
[loxone-format.md](../loxone-format.md), `tests/constants.rs`.
