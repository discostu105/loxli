- **`loxli user add`, `edit` and `rm`** create, change and delete the Miniserver's users: name, groups, state and
  validity. loxli refuses to lock out its own user or the last administrator. Not yet tested on a real Miniserver
- **`loxli user group add/rm`** puts a user in a group or takes them out. A group that makes the user an
  administrator is named as such before you confirm
- **`loxli user password set` and `user visu-password set`** set a new password from a hidden prompt or stdin. Only a
  hash goes to the Miniserver, and no log shows it
