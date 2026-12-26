# D162: User groups from source, without their members

Status: accepted (2026-12-26), narrows [D70](0070-users-stay-miniserver.md)

## Context

Rights on blocks, rooms and categories come from source ([D159](0159-permissions.md)), but the group they name had to
be made in Loxone Config: the Miniserver has no known command that creates one. [D70](0070-users-stay-miniserver.md)
kept users, groups and credentials out of the source.

## Decision

- **A group is an object of the source, like a room**: `kinder = UserGroup("Kinder", Rights: "apps")`. The source has
  its name, its display name, its rights on the Miniserver and the push switch.
- **Its members are not.** `User=`, `UserGroups=` and the date of the last edit stay as the base has them. The app and
  `loxli user group` change them, so the reasons of D70 still hold for them, and for users and credentials.
- **Rights are lists of words**, `Rights` and `Denies`, as `MultiFactorMethods` is. A word Lox Logic does not know is an
  error. A bit of the file without a word stays.
- **`config` includes `update` and `backup`, and `users` includes `own password`**, as in Loxone Config. The source does
  not repeat them. A group may deny `own password` and keep `users`.
- **The compile writes only what changed.** It leaves the entries of a group alone whose rights are the base's. The
  groups inside a changed one get their new effective mask.
- **The compile refuses** a built-in group, a second group with a title, removing a group that has members or is in
  another one, and new rights for a group inside another one.
- **Existing groups are named by title.** An `extern` can take the same settings (`familie.Rights = "apps"`), and
  removing the statement gives the group back what it had. `adopt --uuid` takes the whole group over. Bulk `adopt`
  leaves them.

## Alternatives

- **A switch per right** (`Apps: on, Ftp: off`). Three states times eleven rights are a long declaration, and a new
  right in Loxone Config would be a new setting.
- **Adoption only, as for rooms.** Adopting needs an entry in the lockfile, and the web UI's draft holds the source
  alone. A group would be the one thing on the *Users* page that cannot be changed there.
- **Members in source.** The app changes them outside the program file, and an upload would undo it.

## Evidence

A session with Loxone Config 17.3.12.11, see *User groups* in [oracle-sessions.md](../oracle-sessions.md).
`tests/user_groups.rs`. No group was uploaded to a Miniserver yet.
