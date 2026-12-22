# D147: Climate, alarm and irrigation settings, the password switch and the hint text

Status: accepted (2026-12-22), extends [D95](0095-block-settings.md) and [D143](0143-app-settings.md), narrows the
refusals of [D98](0098-central-members.md) (#253)

## Context

D98 refused the settings of the climate controller, the alarms and the irrigation, because no document or real config
explained them. The panes of Loxone Config 17.3 do. The app's password switch and the hint text were carried as they
are, so a new block needed Loxone Config for both.

## Decision

- **`HeatIRoomController2`** takes `AllSources:`, `PwmOutputs:`, `SingleComfort:`, `NoMonitoring:` and `Surplus:`.
  `NoMonitoring:` is named after what the file stores: the attribute says that monitoring is off. `Surplus:` is one word
  for the two boxes, since the file holds one number.
- **`Alarm`** takes `Messages:`, `StartDelay:` and `SuppressOutputs:`, **`SmokeAlarm`** and **`Irrigation`** take
  `Messages:`. A save drops the other two from a smoke alarm, so it refuses them.
- **`VisuPwd:`** is a switch, next to the app settings of D143. The password itself stays with the user. Types whose
  pane has no such field refuse it.
- **`Hint:`** (`NTXT=`) and nine more types with **`Desc:`** follow the panes. More than 500 characters are an error,
  since the field takes no more.
- **Ranges are a lint**, `out-of-range`, like those of the other settings.
- **The drift fingerprint v21 compares them.** It had not been released, so there is no v22. A lock with an older form
  still reads as in sync.
- **The app catalogue** follows the password (`isSecured`) and the hint text (`hasControlNotes`).

## Not decided

- The sources of a climate controller. The dialog is empty until one is linked, so nothing could be read from it.
- `NDOC=`, the documentation text. Only Loxone Config shows it, and in source a comment does the job.

## Evidence

Oracle session 128 ([oracle-sessions.md](../oracle-sessions.md)), *Settings of the climate controller, the alarms and
the irrigation* in [loxone-format.md](../loxone-format.md), `tests/block_settings.rs` and `tests/app_settings.rs`.
