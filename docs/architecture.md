---
title: Architecture
layout: default
nav_order: 5
---

# Architecture
{: .no_toc }

## Table of contents
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Overview

`loxli` is a single static Rust binary, built from a Cargo workspace:

- **`loxli`** (the root package): the CLI, the TUI, the MCP server, contexts and config, risk levels and
  confirmations, scenes, output formatting.
- **[`loxone-client`](https://github.com/discostu105/loxli/tree/main/crates/loxone-client)**
  (`crates/loxone-client`): everything that talks to a Miniserver — HTTP, token auth, the WebSocket state stream,
  FTP, statistics. It takes a `Connection` (host, credentials, token and cache paths), reads no config files and
  is published on [crates.io](https://crates.io/crates/loxone-client).
- **[`loxone-config`](https://github.com/discostu105/loxli/tree/main/crates/loxone-config)** (`crates/loxone-config`):
  Loxone config as code. It holds a lossless `.Loxone` XML layer, the UUID model, the `.loxl` language and compiler,
  the lockfile and the semantic diff. It never touches the network and is published on
  [crates.io](https://crates.io/crates/loxone-config). Its CLI runs as the `loxl` binary and as `loxli logic`. The
  logic diffs, `loxli config show/wiring/find/lint/history` and the TUI's wiring view are built on it.

TLS is rustls (no OpenSSL). Certificate verification is off unless `verify_ssl: true` is set, since Miniservers use
self-signed certificates.

## Source structure

The source files and the rules between them (front-ends share layers, never each other) are listed in
[AGENTS.md](https://github.com/discostu105/loxli/blob/main/AGENTS.md#source-files).

## Control resolution

`LoxClient::resolve_with_room` resolves names to control UUIDs against the structure cache:

1. Alias lookup (from config)
2. Exact UUID match
3. Bracket room qualifier (`"Name [Room]"`)
4. `--room` flag filtering
5. Case-insensitive substring match

Among several matches, a single exact name wins (`Zentral` over `Jalousie Zentral`). Otherwise an ambiguous match is
an error that lists the candidates.

## Structure cache

The Miniserver's `LoxApp3.json` (~150KB) is cached per context (`~/.lox/contexts/<name>/cache/structure.json`) with a
24-hour TTL. Every command that needs control UUIDs loads it first.

```bash
loxli cache info      # where it is, how old
loxli cache refresh   # force re-fetch
```

## The live program

The program the Miniserver runs is the newest program file in `/prog` (`live_program.rs`). Mostly that is a
program ZIP. A new firmware saves the program on its first start as a bare `.LoxCC` and runs that file from then
on; loxli puts it into a program ZIP with the other files of the newest ZIP, so `config pull`, `sync`, `merge`,
`push` and `download` read one form. `loxli config ls` marks such a file. The facts are in
[loxone-format.md](../crates/loxone-config/docs/loxone-format.md), *Program files on the Miniserver*.

## Backups

`loxli backup create` (`src/backup/`) lists the directories and then reads one file after the other, all on one FTP
session (`loxone_client::ftp::FileSession`).

- An answer the Miniserver gives to one request, such as `550`, concerns that file or directory. A listing that is
  refused ends the backup, because nobody would know what is missing. A file that is refused twice is recorded.
- A dropped connection, `421` or `530` ends the backup.
- The archive is written as `.<name>.<pid>.partial`, read back, and gets its name only then.
- `manifest.json` in the archive has every file with size and SHA-256, the empty directories, and what is missing and
  why. Its `format_version` goes up when an older loxli could not read it.
- A backup may come from someone else. `verify`, `ls` and `extract` limit what it can unpack to, refuse paths that lead
  out of the directory or have control characters, and print its texts without control characters. `extract` gives a file
  its name only after its SHA-256 was checked.

What a backup is good for is in the guide [Miniserver Backup](guides/miniserver-backup.md).

## Automatic rules

Automatic rules (autopilot) are made in the Loxone app. There is no API to run or edit them.

- The structure file's `autopilot` key holds one container for all rules. The rules themselves are
  `AutopilotRule` objects in the program file, so `loxli autopilot ls` reads them through the `loxli config` sources.
- The container's two states arrive only in the WebSocket's initial state dump. HTTP answers 404.
- `changed` is the unix time of the last rule change, not of the last run.
- `history` is text: recent runs separated by `|`, each `YYYY-MM-DD HH:MM:SS <rule uuid> <rule name>` in local time.
- A rule or mood saved in the app lands in the Miniserver's custom changes, not in a new program file. `Download`
  in `config_push.rs` puts it into the download, so that the rest of loxli sees it as saved by Loxone Config. An upload discards
  it, so compare `loxli autopilot changed` with the time of the download the upload is based on.
- A block changed in the app goes into the download the same way: name, settings, room, parameters and switching times
  (`fold_settings` in `custom_changes.rs`). It takes only what it knows, and what a compile carries
  (`loxone_config::logic::carries_attr`) or the comparison sees. A block with anything else stays a custom change.
- `loxli config merge` then writes the change into the source (`merge_rules` in loxone-config).

## Application firewall

`loxone_client::firewall`. No Loxone document describes it. The paths come from Loxone Config 17.3.12.11.

- `GET /jdev/sys/firewallstatus` answers with plain JSON, without the `LL` envelope. Seen on firmware 17.3.12.11.
- `mode` was `enforce` there. Loxone Config also knows `detect`, and the answer counts `wouldMeasures`, so there
  seems to be a mode that only counts.
- A client has a `ref` (`ref:0:` and 32 hex digits), its address as `key`, and a `measure`: `allow`, `delay`,
  `tooMany` or `block`. `idle` counts seconds. The `…Remaining` fields are read as seconds too, which is not checked.
- `GET /jdev/sys/firewall/unblock/<ref>`, `unblock/all` and `endlockdown` change something. loxli
  reads the status again after each. `unblock/<ref>` works (live, 17.3.12.11). `unblock/all` and `endlockdown` are not
  tested.
- Ten failed logins from one address blocked it for about a minute, with HTTP 403. The user name was blocked too, as a
  client of its own with the key `name:<user>`. Lifting one block leaves the other.

## System messages

The messages the app shows under *System status* (`loxone_client::messages`, `src/messages.rs`).

- The structure file's `messageCenter` key holds the center: a UUID, a name and the state `changed`
  (reference `structure-file-1700`, *messageCenter*). The document names no command and no message format.
- `GET /jdev/sps/io/<center>/getEntries/2` answers all messages, past ones included. Seen on firmware 17.3.12.11.
  Times are Unix seconds, and titles can come in different languages.
- A message is open while `setHistoricAt` and `confirmedAt` are both null.
- `GET /jdev/sps/io/<center>/action/<message>/<action>` runs an action, as the Loxone app does. Confirming a
  message this way works (live, 17.3.12.11); other actions are not tested. Action 1005 is
  "Confirm", 1003 "OK", 2009 "Stop monitoring this device".
- An answer with Code 200 is no proof, so loxli reads the messages again after an action.
- The app also sends `readEntry/<message>` and `deleteEntry/<message>`. loxli uses neither.

## Mixed sync/async runtime

CLI commands use `reqwest::blocking`. `main()` runs on tokio because the WebSocket sessions (token auth, `stream`,
`otel`, TUI) are async; the blocking client has its own thread pool, so both coexist.

## Token authentication

1. Fetch the Miniserver's RSA public key over HTTP
2. Send an RSA-encrypted AES session key over WebSocket (`keyexchange`)
3. `getkey2`, then hash the credentials with HMAC (SHA-1 or SHA-256, as the Miniserver reports)
4. `getjwt`, encrypted: the token is stored per context in `token.json` (mode 0600), valid ~20 days

WebSocket sessions reuse the stored token (`authwithtoken`) and only request a new one when it is missing, expired
or rejected. HTTP requests use Basic Auth.

`loxli token check`, `refresh` and `revoke` open a WebSocket, log in with the token and send `checktoken`,
`refreshjwt` or `killtoken` with the token itself, encrypted (reference `communicating-1700`, *Tokens*):

- Before a login the Miniserver answers 400 to these commands.
- The first encrypted command of a session starts with `salt/<salt>/`, every later one with
  `nextSalt/<last salt>/<new salt>/`. A second `salt/` is answered with 401.
- A hash of the token needs a key of `getkey`. The key a token came with is not one: over HTTP the Miniserver
  answers 401 to such a hash and logs an authentication error.
- `refreshjwt` answers with a new token. `killtoken` gets no answer on firmware 17.3: the Miniserver closes the
  connection and refuses the token from then on. So `revoke` logs in once more and reports the token revoked
  only when that login is refused with 401.

## User data layout

```
~/.lox/
  config.yaml          # flat (one Miniserver) or multi-context
  tui.yaml             # loxli tui preferences
  contexts/<name>/     # multi-context: per-context data
    cache/structure.json
    token.json
    scenes/*.yaml
  cache/structure.json # flat mode keeps these directly in ~/.lox/
  token.json
  scenes/*.yaml
```

Project-local (auto-discovered by walking up from cwd):

```
./project/.lox/
  config.yaml          # connection settings
  .gitignore           # excludes secrets and cache
  cache/
  scenes/
```

## Loxone interfaces used

```
GET /data/LoxApp3.json              → full structure (controls, rooms, categories, globalStates)
GET /jdev/sps/io/{uuid}/{cmd}       → send command → JSON response
GET /dev/sps/io/{uuid}/all          → XML: all state outputs for a control
GET /dev/sps/io/{name}/state        → input state by name
GET /dev/sys/heap, /dev/sps/state, /dev/cfg/version, /data/status  → status info
GET /jdev/sys/lastcpu, numtasks, contextswitches, sdtest           → diagnostics
GET /jdev/sys/ints, comints, contextswitchesi                      → additional diagnostics
GET /jdev/cfg/ip, mac, mask, gateway, dns1, dns2, dhcp, ntp       → network config
GET /jdev/bus/packetssent, packetsreceived, ..., parityerrors      → CAN bus stats
GET /jdev/lan/txp, txe, txc, txu, rxp, rxo, eof, exh, nob        → LAN stats
GET /jdev/sys/firewallstatus        → application firewall: status
GET /jdev/sys/firewall/unblock/{ref|all}, endlockdown → lift a block, end a lockdown (the last untested)
GET /jdev/sys/date, /jdev/sys/time                                 → system clock
GET /jdev/sps/LoxAPPversion3        → structure file version check
GET /binstatisticdata/{uuid}/{period} → binary statistics (u32 ts + f64[] values)
GET /dev/sps/getStatistic/{uuid}/raw/{fromUtc}/{toUtc}/all/{group}[/{output}] → Statistics V2 (u32 unix ts + f64[])
GET /dev/sps/getStatistic/{uuid}/diff/{fromUtc}/{toUtc}/{hour|day|month|year}/{group} → what a counter counted per
                                      hour, day, …; nothing recorded at all → XML with Code="400" (HTTP 200)
GET /data/weatheru.bin              → binary weather data (108-byte entries)
GET /dev/fsget/{path}, /dev/fslist/{path} → filesystem access: read a file, list a directory
GET /jdev/sps/getuserlist2, getuser/{uuid}, getgrouplist → users and groups
GET /jdev/sps/addusernfc, removeusernfc, updateuseraccesscode → a user's NFC tags and access code
GET /jdev/sps/addoredituser/{json}  → create a user, or change the fields given
GET /jdev/sps/deleteuser/{uuid}     → delete a user (one of ten restarted the Miniserver)
GET /jdev/sps/assignusertogroup, removeuserfromgroup/{user}/{group} → group membership
GET /jdev/sps/updateuserpwdh, updateuservisupwdh/{uuid}/{hash} → passwords, hashed with the salt from
                                      /jdev/sys/getkey2/{name} or getvisusalt/{name} (the visualization password is untested)
GET /jdev/sys/reboot                → reboot Miniserver
GET /jdev/sps/restart, /jdev/sps/state → restart the program (loads sps_new.zip), PLC state (5 = running)
GET /jdev/sys/updatetolatestrelease → firmware update
GET /jdev/sps/livelearn/listtree/techs/{-1|ms/tech[/devs]} → device search: technologies, bases, paired devices
GET /jdev/sps/livelearn/search/{base}/{id}, keepalive, results, stop → device search (keepalive every 10 s)
GET /jdev/sps/livelearn/identify/{base}/{serial|0}, identifystop    → let a device flash
GET /jdev/sps/livelearn/create/{ms}|{base}/{serial}/{json}          → pair a found device (tested with Tree, sent once)
GET /jdev/sps/livelearn/replace/{new serial}/{uuid of the old one}  → replace a paired device (tested with Tree, sent once)
GET /jdev/sps/livelearn/getoptions/lightgroup                       → light groups to pair into (untested)
WSS /ws/rfc6455                     → WebSocket: token auth key exchange, state streaming
WSS jdev/sys/checktoken, refreshjwt, killtoken → token management (encrypted, after authwithtoken)
FTP /prog, /sys/custom              → config download and upload, custom changes
FTP /                               → `loxli backup create`: lists and reads every directory, read-only
UDP :7070                           → Miniserver discovery (broadcast)
HTTP :7091/zone/{n}/{cmd}           → Music server API (unofficial)
```
