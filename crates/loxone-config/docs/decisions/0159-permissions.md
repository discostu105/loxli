# D159: Permissions on blocks, rooms and categories from source

Status: accepted (2026-12-23), extends [D83](0083-access-recipients-sets.md)

## Context

Who sees a block in the app was set in Loxone Config only: on the block (*Berechtigte Benutzer / Gruppen*), or on its room
and category in the dialog of a user or group. A block from source had no permission of its own, and a room from source
([D136](0136-rooms-and-categories.md)) could not be opened to a group.

## Decision

`permissions <name> … end` is a sixth named set. It lists users and groups, and `<object>.permissions = <name>` claims it.

- **The words follow the dialog.** No word is *Interner & Externer Zugriff*, which Loxone Config also picks when a right is
  added. `internal`, `external` and `denied` are the others.
- **A set owns every UI right on what claims it** (`ACT=`, `DENY=`), as `recipients` does. The schedule of an access right
  (`TIM=`) in the same entry stays.
- **Rooms and categories take the same claim.** The rights go on their permission group. That is a detail of the file, and
  the source does not show it.
- **An entry that allows nothing** (*Kein Zugriff*) is not written and not removed. It has no effect a set could state.
- **The groups *Full access* and *Nobody* are errors**, because the dialog does not offer them.
- **A `Notification` is refused** with a pointer to `recipients`. Both would own the same `ACT=`.
- **Decompile and adopt lift managed blocks only.** Most permissions of a house are on rooms and categories. Lifting them
  would put a set for each into every adopted file.
- **The diff names the kind of a right** (`"Licht" denied`), so a change from one kind to another shows up as one.

## Alternatives

- **Setting it on the group** (`group familie … rooms: (…)`), as the dialog for rooms does. Users and groups stay with the
  Miniserver ([D70](0070-users-stay-miniserver.md)), and a block's file would not say who sees it.
- **`permissions` as an argument of the block.** A list of users with their kinds does not fit in an argument, and several
  blocks could not share one.
- **Extending `recipients`.** Its members have no kinds, and a notification has no room.

## Evidence

Oracle session 138 ([oracle-sessions.md](../oracle-sessions.md)) and `tests/access.rs`. On a Miniserver (firmware
17.3.12.11), 20 blocks with rights on the block, its room, its category, a user and a group did what
[loxone-format.md](../loxone-format.md) says under *UI rights*, also after a second push changed eight of them.
