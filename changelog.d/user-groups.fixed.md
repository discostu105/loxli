- **`loxli user`, `loxli web`** tell again which groups make someone an administrator. loxli looked at the wrong rights: a
  group with **LOXONE Config** counted as an ordinary one, and a group with **FTP** as one of administrators. So the
  warning before the last administrator goes was missing or came for nothing. For a group with **FTP** or **Miniserver
  Backup**, loxli now warns that its members can read the program and with it the hashes of all passwords.
