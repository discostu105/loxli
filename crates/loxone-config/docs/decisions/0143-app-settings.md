# D143: App settings from source: shown, stars, favourite

Status: accepted (2026-12-22), narrows a non-goal of [vision.md](../vision.md)

## Context

Source could place a block in a room and a category ([D63](0063-managed-room-category.md)) and name it for
the app (`Desc:`, [D95](0095-block-settings.md)). Whether the app shows it, its stars and the favourite
stayed in Loxone Config, although rooms had both settings since [D136](0136-rooms-and-categories.md). An
agent that built a helper block could not hide it, and could not put the light on the favourites page.

## Decision

**`Visu:`, `Rating:` and `UseFav:`** on every type with an app entry, as claims like the other block
settings. The names are those of the file, and of a room's settings. They are stored in the `<IoData>`
child, in the module `app_entry`.

- **One list of types.** `app_entry` holds the types with an entry and what a save gives a new block of
  each. A type outside it refuses the settings.
- **Defaults are the type's own.** Decompile and adopt lift what differs from the entry a save writes. A
  light controller without stars reads `Rating: 0`, one with a star says nothing.
- **A block minted with a room or a setting gets the type's default entry**, not only `Visu="true"`. Before,
  a light controller minted with a room lost its star.
- **Off is no attribute**, and an entry without attributes is written `<IoData></IoData>`: a save fills
  `<IoData/>` with the defaults.
- **Externs** take the settings as claims with a restore, as [D65](0065-physical-io-settings.md) does. An
  object without an `<IoData>` refuses them. What its default would be is known only for some types.
- **The fingerprint v20** compares the settings on every object. A lock with an older form still reads as
  in sync.
- **The app catalogue** follows the stars and the favourite of a listed control. Showing and hiding one
  worked before ([D61](0061-app-catalogue.md)).

## Not decided

- The display texts and `St=`. The icon followed with [D145](0145-icons.md).
- The visualization password: it is a secret, and stays out of source. Whether the app asks for it followed with
  [D147](0147-house-settings.md).

## Evidence

Oracle sessions 120 and 121 ([oracle-sessions.md](../oracle-sessions.md)), *The app entry* in
[loxone-format.md](../loxone-format.md), and `tests/app_settings.rs`.
