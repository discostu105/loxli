# D150: Validation of virtual commands, and the login methods

Status: accepted (2026-12-22), extends [D64](0064-virtual-modbus-devices.md) and
[D135](0135-project-and-miniserver-settings.md)

## Context

The *Validation* section of a virtual HTTP or UDP command could only be set in part (#355), and the allowed methods of
the multi-factor login not at all (#489).

## Decision

- **`RangeCheck:`, `OutOfRange:` and `NoMonitoring:`** on `VirtualHttpInCmd` and `VirtualUdpInCmd`. An HTTP command
  also takes `DefVal:`. `NoMonitoring:` is named after what the file stores, as on the room controller
  ([D147](0147-house-settings.md)).
- **`ValOT:` takes 0 or 1.** A save keeps other numbers, but Loxone Config offers two choices, and nobody knows what
  another number means. Adopt leaves such a number in the file and out of the source.
- **`MultiFactorMethods` is a list of words** (`"email, app, passkey"`, or `"none"`), not the sum the file stores.
  A sum with a bit that has no word is not adopted.
- **`EV=` (*Display Error Output*) stays out.** It shows an output in the editor that the file has no connector for.

## Evidence

Oracle sessions 97 and 131 ([oracle-sessions.md](../oracle-sessions.md)), `tests/periphery.rs`,
`tests/system_settings.rs`.
