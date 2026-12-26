# D161: The number of an Intercom or a 1-Wire device is a setting

Status: accepted (2026-12-26), extends [D154](0154-replaced-devices.md)

## Context

The Miniserver's device search replaces Tree and Air devices. An Intercom and a 1-Wire device get a new number in the
properties of Loxone Config instead, and the project is uploaded. Lox Logic could not say that number.

## Decision

- **`MAC` and `Addr` of a `NetworkDevice` and `ROMID` of a `Lox1wireDevice` are settings.** They are claims at an extern
  and arguments of a declaration, like the other device settings.
- **The compile checks a number**: its length, the checksum and product family of a `ROMID`, and that no other device
  has it. Loxone Config checks the same for 1-Wire.
- **`adopt` leaves them out.** The number belongs to the device, not to the logic. A source that states every number
  would have to change with every swap in Loxone Config.
- **The diff compares them.** The fingerprint covers them from version 24 on.
- **A merge follows Loxone Config.** It writes a new number into the source where the source states one. If both sides
  changed it, the merge stops.

## Alternatives

- **Matching a `NetworkDevice` by `serial:`**, as for a Tree device. The serial would then both find the device and
  replace it, and a typo would find nothing or the wrong one.
- **A command that patches the program file.** The next compile from an older `base` would bring the old number back.

## Evidence

Two saves of Loxone Config 17.3.12.11, see *Another number for the same device* in
[loxone-format.md](../loxone-format.md). `tests/device_numbers.rs`. No swap was tried on a Miniserver yet.
