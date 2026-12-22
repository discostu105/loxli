# D144: Statistics from source

Status: accepted (2026-12-22), extends [D101](0101-hardware-declarations.md) and
[D139](0139-miniserver-and-extension-io.md)

## Context

`Statistics: on` existed for the inputs and outputs of Tree and Air devices, as `7` or `11`. Blocks, virtual inputs
and meters could not be recorded from source, and an interval could not be chosen.

## Decision

**One setting, `Statistics:`**, on every type whose pane has the section and whose kind the file tells, as a claim
like the other block settings (module `statistics`).

- **`on` is what ticking the box writes**, except the deletion after a month: source never says that values may be
  deleted. An analog value also takes the interval, `5min` to `60min`, `"every change"` or `"every minute"`.
- **The object decides, not the type.** A `Memory` or a `VirtualIn` is digital or analog by its own setting. An
  interval on a digital one is refused at compile time, because only the element shows it.
- **`StatsAutoDel=`, `StatsAcc=` and a meter's `<statGrp>` groups are carried.** `off` removes the first two, as the
  pane does. It leaves the groups, which a save puts back anyway. A minted meter gets the default groups with `on`.
- **A code without a word is carried.** The averages (2 to 6) are no longer offered, so decompile leaves them out.
- **An `HourCounter` is written `5`**, the code every save ends at, and `7` counts as the same.
- **Refused by name:** an `EFM`, which always records, and types without the section.
- **The fingerprint v20** compares `StatsType` on all supported types. v11 to v19 had six.
- **The app catalogue** gets, changes and loses `statistic` and `statisticV2`. A kind whose entry was never seen is
  reported as left to Loxone Config.

## Not decided

- *Delete statistics*, *Differential recording* and the intervals of a meter's values.
- `SysVar` and `WeatherData`: the file does not say which of them are numbers.
- `SpotOpt`, `Wallbox` and `Energy`: their panes were not looked at.

## Evidence

Oracle sessions 122 to 124 ([oracle-sessions.md](../oracle-sessions.md)), *Statistics* in
[loxone-format.md](../loxone-format.md), and `tests/statistics.rs`.
