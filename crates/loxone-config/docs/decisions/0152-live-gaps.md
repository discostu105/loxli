# D152: Inputs that stay 0, and two values a new block gets

Status: accepted (2026-12-22), amends [D54](0054-virtual-inputs.md), extends [D64](0064-virtual-modbus-devices.md)

## Context

A page with new blocks ran on a Miniserver for the first time. Three things compiled, passed a save in Loxone Config
and did not work:

- An HTTP command and a Modbus sensor stayed 0 when a wire led straight from them to a block.
- An analog `VirtualIn` without `MinVal:` and `MaxVal:` read 0 whatever it was sent.
- The app showed a meter's power without a unit.

## Decision

- **`loxl lint` reports an input the Miniserver never reads** (`not-polled`), and the compile and
  `loxli config push` warn. The compile does not draw an `InputRef` by itself: it would put an object on a page the
  source does not name.
- **A new analog `VirtualIn` without a range gets 0 to 100.** It is the most common range in the corpus. A block that
  exists keeps what it has; `loxl lint` reports a range with the same number at both ends (`empty-range`).
- **A new meter gets `Un1="<v.3>kW"`**, the unit of every meter in the corpus. `Un1:` sets another one.
- **`Desc: ""` and `Hint: ""` take the text away.** Leaving the setting out hands it back to Loxone Config, so there was
  no way to delete it from source.

## Not decided

- Drawing the `InputRef` from source without naming it.

## Evidence

Live, firmware 17.3.12.11, 2026-12-22: *Which inputs the Miniserver reads* in
[loxone-format.md](../loxone-format.md). `tests/lint_rules.rs`, `tests/periphery.rs`, `tests/block_settings.rs`.
