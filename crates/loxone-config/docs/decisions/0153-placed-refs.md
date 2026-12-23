# D153: The compile places the ref an HTTP or Modbus input needs

Status: accepted (2026-12-23), amends [D152](0152-live-gaps.md), builds on [D33](0033-minted-mirrors.md) and
[D34](0034-mirror-routing.md)

## Context

The Miniserver reads an HTTP command or a Modbus sensor only when it has an `InputRef` on a page, its own app entry or a
statistic. A wire from source gives it none of these, so the input stayed 0. D152 warned about it and asked for the ref
in source: a line that says nothing about the logic, with ports (`AI`, `In`) nobody needs to know. Loxone Config draws
the ref without asking when an input is dragged to a page.

## Decision

- **A wire from an input nobody reads gets an `InputRef`.** The compile places it on the page of the block that reads the
  input, feeds it from the input and wires the block to it. All wires of that input on the page go through the one ref.
  Another page gets its own, like in Loxone Config.
- **Only where it is needed.** An input with a ref, an app entry or a statistic gets none, nor does an HTTP command whose
  device is read through another command. The compile judges the finished config, so a ref drawn in Loxone Config counts.
  A project without such an input compiles to the same bytes as before.
- **The ref belongs to the compile**, like the blocks of an expression ([D24](0024-expression-bindings.md)): the
  lockfile pins it as `<input>__ref1` with `expr_owned`. It needs no `removed`.
- **It stays while the source has a wire from the input on that page**, even when the input later gets `Visu: on`. The
  position it got in Loxone Config and the wires drawn from it there survive. It goes with the last wire.
- **`moved` and `loxl rename` take it along** with the input.
- **A block of that name in source takes it over**, with its UUID.
- **A wire into an actuator**, which is on no page, places the ref on the page in force at the statement.

The other commands need nothing new:

- `decompile` and `adopt` fold the ref into the wire (`In1: leistung.AQ`), as they do with every ref. The next compile finds
  the ref on the page and wires through it (D34).
- `diff` shows the ref and its wires as added. They are a change to the program.
- `not-polled` and the warnings of the compile and the push stay. They report what is left: a wire that is not in the source,
  and a config without a page.

## Alternatives

- **Setting `Visu: on`** would show the input in the app.
- **One ref per input** instead of one per page would draw wires across pages.
- **A ref for every wired input**, read or not, would change every project.

## Evidence

On a Miniserver (firmware 17.3.12.11, 2026-12-23) an HTTP command wired only to an expression got a placed ref, and the
Miniserver read it: the ref and the command had the value of the page. A Modbus input was not tried there.

Oracle session 136: a save keeps the placed refs with an empty semantic diff, and a compile onto that save gives the same
bytes. `tests/polled_refs.rs`.
