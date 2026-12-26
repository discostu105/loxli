# D154: The serial of a device is compared, and a merge takes over a new one

Status: accepted (2026-12-23), extends [D21](0021-drift-baseline.md), extended by [D161](0161-device-numbers.md)

## Context

Replacing a broken device in the app, or with `loxli hw replace`, changes one thing in the program: the device's
`Serial=` (`IP=` for Air). UUID, title, room and wires stay. The diff did not compare serials, so a swap was
invisible, and the source kept the old serial and no longer compiled against the new program.

## Decision

- **`diff` reports another serial** as a parameter change with the key `Serial`, for every device type. How it is
  written (`IP=`, colons, small letters) does not count. The fingerprint covers it from version 22 on.
- **A merge writes the new serial into the source**: at the device, at an extern, and at an argument of a
  template instance that has the old one as its value. `RuleMerge::devices` lists what changed.
- **It never stops the merge.** The source names a device by its serial and cannot set it, so there is no source value
  to lose.

## Evidence

Two swaps of a Tree device on a Miniserver on 2026-12-23. The merged source compiled to the live program byte for
byte. See `docs/research/2026-12-pairing-over-http.md` in the loxli repository.
