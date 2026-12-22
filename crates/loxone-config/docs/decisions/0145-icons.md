# D145: Icons from source

Status: accepted (2026-12-22), extends [D143](0143-app-settings.md)

## Context

`IconV=` holds a number written as a UUID. Nothing in the program file or in Loxone Config's dialog says which icon
it is.

## Decision

**`Icon: "lightbulb-3"`**, an app setting like `Rating:`. The name is the file name in Loxone Config's icon library,
which is also what the app catalogue calls the icon.

- **A generated table of numbers and names** (`src/icon_names.rs`, by `scripts/icon_names.py`), like the Automatic
  Designer's codes. It holds no picture and no search word of Loxone's.
- **Only icons with a picture.** The library lists 20 without one. They are refused, and carried where a project has
  them.
- **`"none"` removes the icon**, as the empty tile of the dialog does.
- **`loxl icons [<text>]` lists the names.** The dialog does not show them.
- **A symbol of the project is carried.** Its title is localized and need not be unique, and a save replaces the old
  ones anyway.
- **The app catalogue** gets the new `defaultIcon`. A light controller, a jalousie and a central block have no such
  member in the entries seen, so theirs is reported as left to Loxone Config.

## Not decided

- The icon of a room or a category (`Icon=`). It uses the same values. Decided in [D146](0146-room-look.md).
- Pictures of the user's own.

## Evidence

Oracle session 125 ([oracle-sessions.md](../oracle-sessions.md)), *Icons* in [loxone-format.md](../loxone-format.md),
and `tests/app_settings.rs`.
