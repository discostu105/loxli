- **`loxli config push`** keeps the rights the source gives a user whom the app changed since the last save. The upload
  carried the user as the app had it, without these rights. The source can also name a user made in the app or with
  `loxli user add` right away.
- **`loxli config sync`** passes after a mere restart of the Miniserver, which moves the change time of the automatic
  rules, as `loxli config push` does.
- **`loxli config push`** no longer refuses right after `loxli user password set`. The Miniserver itself records two
  edit times a second apart.
