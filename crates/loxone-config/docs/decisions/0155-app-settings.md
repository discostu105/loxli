# D155: A merge writes what the app changed in a block into source

Status: accepted (2026-12-23), extends [D21](0021-drift-baseline.md) and [D53](0053-daytimer-schedules.md)

## Context

The app changes more than rules: names, rooms, parameters, settings and switching times of blocks the source
declares. A merge stopped at each of them, and the way out led through Loxone Config and an edit of the source by
hand.

## Decision

- **`merge_rules` compares three ways**, as for a rule: what the base had, what runs, and what the source says. A value
  only the app changed goes into the statement that says it. `RuleMerge::settings` lists the changes.
  - **Title, parameters and settings** go into the declaration, or into the `x.Port = value` or `x.title` statement
    of an extern.
  - **Room and category** go into the `x.room` or `x.category` statement. A block without one gets one below its
    declaration.
  - **Switching times** go into the `schedule` a timer claims. A timer without a claim keeps the times of the app; they
    are not the source's.
- **It stops** when the source changed the value too, takes it from a constant, or gets it from a template, and when
  timers share the schedule.
- **What the source cannot say stops it as before**: a wire, or a room taken away.
- **A new `DayTimer` and a new room controller have days.** The compile writes the ten a first save writes, on all
  day. One an earlier version made without days gets Monday to Sunday with no times, so it stays off as it was.
- The final check is unchanged: the merged source compiles to the live program byte for byte. When the source has more
  changes of its own, each value the merge wrote must compile to the live one.

## Evidence

- Every setting of the app's editor and the times of a `DayTimer` and a room controller, changed on a Miniserver on
  2026-12-23. The custom changes and what a save adds to a block are in [loxone-format.md](../loxone-format.md)
  (*Blocks changed in the app*).
- The whole way on a Miniserver on 2026-12-23: a new name, room, rating, duration and times from the app, merged into
  source and pushed. The push compares `LoxAPP3.json` and `permissions.bin` of the download with the program file they
  belong to, without the app's changes. Otherwise the app would show the old name again.
- A Miniserver restarted by itself after times were set on a `DayTimer` without days. With days, the same commands
  worked.
