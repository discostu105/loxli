# D146: Icon, color, area and group of rooms and categories

Status: accepted (2026-12-22), extends [D136](0136-rooms-and-categories.md) and [D145](0145-icons.md) (#324)

## Context

D136 creates rooms and categories from source. Their icon, accent color, area and category group stayed with Loxone
Config, so a new room still needed it for its look, and an entry with any of them could not go into the app catalogue.

## Decision

```text
werkstatt = Place("Werkstatt", Icon: "sofa-1", Color: "yellow", Area: 16.25)
garten = Category("Garten", Icon: "binders", Group: "irrigation", Color: "#0C2238")
```

- **`Icon`** takes the names of D145. It is the attribute `Icon=` of the object, not one of an app entry.
- **`Color`** (`BkColor=`) takes a word for each of the eight colors Loxone Config offers, or `"#RRGGBB"`. The words are
  ours: Loxone Config shows the colors without names. Black is refused, because a save drops it.
- **`Area`** (`Sqm=`, rooms only) takes square meters with up to three decimals.
- **`Group`** (`CatGroup=`, categories only) takes the names of the English *Category Group* list in lower case, and
  `"none"`.
- **The default is no attribute** where a save writes none: green, 0 and `"none"`. Leaving a setting out keeps what the
  config has, like every setting.
- **Adopt lifts what differs from a new room.** An icon of the user's own and a group the list does not have are
  carried, without a line in the source.
- **The drift fingerprint v21 compares all four.** A lock with the v20 form still reads as in sync.
- **The app catalogue** follows them. An object without an icon and the group `irrigation` are left to Loxone Config,
  because no real catalogue seen has one.

## Not decided

- The icon of an operating mode.
- `PGroup=`. No pane of Loxone Config 17.3 shows it.

## Evidence

Oracle session 127 ([oracle-sessions.md](../oracle-sessions.md)), *Creating a room or category* in
[loxone-format.md](../loxone-format.md), and `tests/rooms_categories.rs`.
