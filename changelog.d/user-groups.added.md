- **`loxli web`: create groups of users and say what their members may do**, under **System › Users**. The rights have
  plain names, and loxli warns about the powerful ones. Members change on the same page, at once. Not tried on a real
  Miniserver yet.
- **`loxli logic`** knows user groups in the source: `kinder = UserGroup("Kinder", Rights: "apps, own password")`.
  Existing groups change through an `extern`. `loxli logic diff` names the rights a change gives or takes.
- **`loxli config push`** and **`loxli web`** refuse a program that takes a right from the groups of loxli's own user
  that loxli needs, or after which nobody could change the program or manage users.
