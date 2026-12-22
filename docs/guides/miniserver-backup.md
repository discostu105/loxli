---
title: Miniserver Backup
layout: default
parent: Guides
nav_order: 5
---

# Miniserver Backup
{: .no_toc }

Keep a copy of the files on the Miniserver's SD card, for the day the card or the Miniserver dies.
{: .fs-5 .fw-300 }

## Table of contents
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Which backup for what

| Command | Keeps | Use it for |
|:--------|:------|:-----------|
| [`loxli config pull`](config-versioning.md) | The program, in git, with its history | Going back to an old version of the program |
| `loxli backup create` | The program and everything else on the card | Having the files when the card is gone |

{: .warning }
loxli puts back only the program. There is no command that restores a whole backup, and nobody has tested copying
the other files onto a Miniserver. [What each part is good for](#what-each-part-is-good-for) has the details.

## Make a backup

```bash
loxli backup create --dry-run          # what it would read, and how much
loxli backup create                    # miniserver-<serial>-<time>.zip in the current directory
loxli backup create --save-as ~/backups/   # the same name in another directory
loxli backup verify miniserver-504F94AABBCC-20261201-020304.zip
```

- It only reads. It uses one FTP connection and reads one file after the other. A Gen 2 with 1,400 files (150 MB)
  takes about half a minute.
- It needs an administrator. FTP sends the password in plain text, so run it in the same LAN.
- The ZIP holds password hashes, tokens and keys. Only your user can read it. It is not encrypted, so encrypt it before
  you copy it to a cloud storage or a repository.
- It never replaces a file, so a nightly job adds a ZIP every night. Delete old ones yourself.

These stay out:

- The firmware: `/update`.
- The web interface: `/web` and `/updateweb`.
- In `/sys`: the languages (`sys_DEU.zip` and so on), `IconLibrary.zip`, `licenses.txt` and `licenses-mscompact.txt`.
- Temporary files: `/temp`.
- `/sys/remoteconnect/sshconnectkeyRc`, a key the Miniserver never sends.

By their names and sizes, all but the last two are parts of the firmware. Nobody has tested that a firmware
install brings each of them back. `--all` reads everything. It takes `/web/stats` and `/web/data` only if their
file names or sizes differ from `/stats` and `/data`.

`--exclude /log` leaves out more, and you can repeat it. `/prog` and `/sys/config.xml` cannot be left out.

### When something goes wrong

| What happens | Result |
|:-------------|:-------|
| The connection drops, or a directory cannot be listed | An error, and no ZIP |
| A log or statistics file changes while it is read | It is read again. If it still changes, the backup has the last content and a warning names the file |
| A file vanishes before it is read | A warning names the file, and the manifest lists it under `unreadable` |
| A file is still there but cannot be read, or `/sys/config.xml` changes while it is read, or the newest program does not open | The ZIP is kept with what it has, and the command exits with 1 |

If you kill loxli during a backup, a file `.miniserver-….zip.<number>.partial` stays behind. Delete it.

### Every night

```bash
# Crontab entry
30 2 * * * /usr/local/bin/loxli -q backup create --save-as /srv/backups/
```

`-q` prints only warnings and errors. The directory has to exist.

## Look into a backup

```bash
loxli backup verify FILE               # exit code 1 if something is wrong
loxli backup ls FILE                   # directories and sizes
loxli backup ls FILE /prog             # the files in a directory
loxli backup extract FILE              # everything, into a directory named like the ZIP
loxli backup extract FILE /prog --to restore   # one directory
```

`verify` compares every file with its SHA-256 in the manifest and opens the newest program. It exits with 1 if a file
that was still on the Miniserver could not be read, and warns if there was no `/sys/config.xml`. This finds a damaged
ZIP. It does not find a forged one, because the manifest is in the same ZIP.

It is a normal ZIP: the Miniserver's files are under `files/`, and `manifest.json` lists them with size and SHA-256,
the firmware, the serial number, and what is missing and why.

## What each part is good for

The backup does not have the firmware. Set up the new card or Miniserver the way Loxone describes it first.

| Part | What it is good for | Putting it back |
|:-----|:--------------------|:----------------|
| `/prog` | The program: logic, devices, users and visualization as of the last save | [`loxli config restore`](config-versioning.md#restore-a-previous-version) from git, or `loxli config upload` with a ZIP from `/prog`. Not tested on an empty card |
| `/sys/custom` | What the app changed since then: users, light moods, rules. Empty when there is nothing | Not tested. Loading an uploaded program deletes these files |
| `/sys/config.xml` | Looking up settings of the Miniserver | Not tested |
| `/sys/cert`, `/sys/trusts` | Certificates and trusted Miniservers | Not tested. They may be tied to the old Miniserver |
| `/sys/tokens.xml` | Logins with a token | Not tested |
| `/stats` | The recorded statistics | Not tested |
| `/log` | Finding out what happened before the failure | Not needed |
| The rest | Not known. The backup has it in case it is needed | Not tested |

{: .note }
After a firmware update the newest program in `/prog` is a bare `.LoxCC`, and `loxli config upload` takes only ZIPs. loxli
makes a ZIP of it only while the Miniserver runs, with `loxli config pull` or `loxli config download`. So run
`loxli config pull` as well.

Loxone Config has a System Backup of its own. loxli neither reads nor writes that format.
