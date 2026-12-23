# Loxone Config feature map (research, December 2026)

What Loxone Config 17.3.12.11 can do, and what loxli 0.110.0 covers. Collected on 2026-12-21 to find out what
loxli needs before nobody has to open the Windows app. The block counts include the types added on 2026-12-22.

How it was collected:

- The app ran under Wine without a network, on example projects. Menus, ribbons, dialogs and property panels
  were opened and read on screen.
- Functions that need a Miniserver were grey. Their names come from the screen, their purpose from the app's text
  resources and changelog. They are marked °.
- Endpoints come from strings in `LoxoneConfig.exe` and from the Loxone App's web bundle (`/web/commonv2.agz` on
  the Miniserver, the same release). Endpoints marked "untested" were never called.

**loxli** column: **yes**, **part** (what is missing follows), **no**, or **skip** (not worth building, see
[What to leave out](#what-to-leave-out)).

## Program

| Loxone Config | loxli | |
|---|---|---|
| Place, wire, set and delete blocks | part | 132 of about 180 block types are covered, see [Blocks](#blocks). Any other block passes through unchanged and can be wired to |
| Pages, alignment, zoom | yes | Placement is automatic. `loxli logic render` draws a page |
| Block templates, block presets | yes | `template`, `defaults` |
| Edit by Type (bulk edit) | yes | `(a, b).X = value`, `defaults` |
| Search, search and replace | yes | `config find`, the text editor, `logic rename` |
| Undo, project backups | yes | git, `config log`, `config restore` |
| Simulation with date and time | part | `test` blocks. Climate, alarm, irrigation, energy flow and central lighting have no model |
| LIVE: values on every wire ° | part | `watch` and `stream` show controls, not the wires between blocks |
| Project Validation | part | `lint` finds dead blocks, unused inputs and broken references. Weak passwords and unused devices are missing |
| Operating modes, operating times, schedules | yes | `Mode`, calendar entries, `schedule` |
| Automatic rules, scenes | yes | `rule`, `scene` |
| Constants, memory flags, system variables | part | Constants and flags from source; system variables are referenced |
| Auto Configuration (blocks per room from the paired devices) | no | An assistant with the template library does this job |
| Start a project from nothing | no | Every compile needs a base file |

## Object settings

| Loxone Config | loxli | |
|---|---|---|
| Name, room, category, display name | yes | |
| Rooms and categories: create, rename, rating | yes | |
| Rooms and categories: icon, colour, area, group | yes | An icon of your own still needs Loxone Config |
| Use in user interface, rating, favourite, icon | yes | `Visu:`, `Rating:`, `UseFav:`, `Icon:` |
| **A new block shows up in the app** | part | 13 of 58 block types, see [New blocks in the app](#new-blocks-in-the-app) |
| Hint text, UI password | yes | `Hint:`, `VisuPwd:` |
| Permissions per object | part | NFC Code Touch access and push recipients only |
| Statistics | part | `Statistics:` on the types Loxone Config was seen to record. The intervals of a meter and *Delete statistics* are kept as they are |
| Logging, mail, call, track per object | part | `OutputRefLM` sends to a mailer, log file, tracker, caller or system message. The fields in an input's own pane stay as they are |
| Push notifications, trackers, mailers, loggers, system messages | yes | A caller, and a mailer with a server of its own, have to exist |
| Custom icons | no | |
| Project settings (location, time, currency, updates) | yes | With the login methods |

## Hardware

| Loxone Config | loxli | |
|---|---|---|
| Search devices (Tree, Air, Link, …) ° | part | `hw search` for Tree and Air |
| Identify a device ° | yes | `hw identify` |
| **Pair a device** ° | no | See [Pairing](#pairing) |
| **Replace a broken device** ° | no | See [Pairing](#pairing) |
| Device settings | part | From source for paired Tree and Air devices, the Relay and DI extensions and the Miniserver's own I/O |
| Plan devices before they exist | part | 4 of about 40 Tree kinds, no Air and Link kinds (#341, #359) |
| Device status ° | yes | `hw status`, `health` |
| Lighting groups | no | The app creates them over HTTP |
| 1-Wire, DALI, DMX, KNX, EnOcean, M-Bus, RS232, RS485, IR, Internorm | part | Existing inputs and outputs can be wired. No search, addressing or setup |
| Modbus, virtual inputs and outputs, UDP, HTTP | yes | With the range check and the receive timeout |
| MQTT | no | #206 |
| Network Periphery plugins (about 25) | part | MCP Server and Matter can be created, any other taken over |
| Audioserver setup, Intercom setup | no | Control works |
| Weather Server | yes | |

## Users and access

| Loxone Config | loxli | |
|---|---|---|
| List users and groups | yes | `user ls`, `user show`, `user groups` |
| NFC tags, access codes | yes | `access learn`, `user nfc`, `user code` |
| **Create, change, disable and delete users** | no | Documented HTTP API |
| Group membership, passwords, visualization password | no | Documented HTTP API |
| Create groups, group rights | no | No HTTP command found, so this goes through the program file |
| Import and export users, access controller CSV | no | |
| Managed tablets, Trusts | skip | |

## Miniserver

| Loxone Config | loxli | |
|---|---|---|
| Find Miniservers, connect, several Miniservers | yes | `discover`, `ctx` |
| Load and save the program | yes | `config pull`, `config push` |
| Take over changes made in the app | part | Users, moods, rules and block settings. Timers are named and refused |
| Firmware update | yes | `update install` |
| Download statistics | yes | `stats`, `history` |
| **System backup** ° | part | `backup create`, `verify`, `ls` and `extract` copy the SD card's files over FTP. Only the program has a tested way back (`config restore`) |
| Replace the Miniserver, format an SD card, reset the password | no | |
| Network settings (static IP, DNS) | no | Loxone Config allows it for one hour after a power cycle |
| Gateway and clients | no | #100 |

## Diagnostics

| Loxone Config | loxli | |
|---|---|---|
| System log, health, CPU, bus and LAN counters | yes | `log`, `health`, `status` |
| Message Center | yes | `messages`. Confirming is not tested on a Miniserver yet |
| Firewall ° | yes | `firewall`. Lifting a block is not tested on a Miniserver yet (#490) |
| Logins ° | no | `jdev/sys/tokenlist/…` (untested) |
| LOXONE Health Check, Tree, Air and Link diagnostics ° | no | `dev/sps/diagnosis/start`, `result`, `stop` (untested) |
| Protocol monitors (19: Modbus, HTTP, UDP, Tree, DALI, …) | no | |
| UDP Learn | no | |
| Techreport, Remote Support, LiveChat | skip | |

## Blocks

Counted by hand from the block menu, so take the totals as approximate. The second column counts what `loxli logic
types` lists, plus automatic rules. Three of them can only be taken over, because pairing the device creates the
block: Intercom, NFC Code Touch and Touch Flex.

| Menu | Covered | Missing |
|---|---|---|
| Access | 4 of 6 | Access Controller, Door Controller |
| Alarm Clock | 1 of 1 | |
| Analog | 12 of 13 | Step Converter |
| Buttons | 12 of 14 | EIB push-button, IR Controller |
| Central | 6 of 10 | Audio, Fan Coil, Heating and Cooling, HVAC |
| Climate | 9 of 17 | 2 and 3 Position Controller, Fan Coil Unit, Fan Coil Fresh Air, Intelligent Room Controller V1, Internorm Fan, Room Controller, Thermal Solar |
| Comparisons | 7 of 7 | |
| Controllers | 5 of 6 | Touch Pure Display |
| Counters and meters | 11 of 11 | |
| Energy | 7 of 9 | Energy Monitor, Power Supply & Backup |
| General | 6 of 16 | App, Command Recognition, Event and Session Database Connector, Miniserver Shortcut, Note, Scene, Sequence Controller, System Schematic, Webpage |
| Lighting | 1 of 5 | Constant Brightness, EIB Dimmer, Hotel Lighting, RGB |
| Logic | 11 of 11 | |
| Math | 13 of 13 | |
| Monitoring | 10 of 15 | AAL Smart Alarm, Emergency Alarm, Tablet, Touch & Grill, Wall Display |
| Multimedia | 0 of 4 | Audio Player, Fixed Group, Media Controller, Music Server Zone |
| Shading | 1 of 4 | Automatic Shading integrated, EIB Shading, Roof Window |
| Times | 13 of 13 | |
| Wellness | 0 of 3 | Pool, Sauna, Sauna with Evaporator |
| Window | 2 of 2 | |

## New blocks in the app

The app reads its controls from `LoxAPP3.json`, which Loxone Config writes when it saves to a Miniserver. `config push`
updates the file, and adds a new block of 68 types (`KNOWN` in `crates/loxone-config/src/catalogue.rs`).

What an entry looks like is not documented. The public configs have none, and Loxone Config writes the file only
while it saves to a Miniserver. The entries come from Loxone Config under Wine, saving to a stand-in for a Miniserver
on a network without a way out.

A few settings give no entry, because the program lacks something the entry holds or nobody has seen it. The app then
shows the block only after Loxone Config has saved the project once, and the push names it:

- An energy flow monitor with a meter for the rest. Loxone Config's dialog creates that meter. A monitor created
  from source has none.
- A custom intercom block on a Loxone Intercom or an Intercom XL.
- A Code Touch Air.
- An icon or display text of your own.

Changes to a block that the app already shows arrive for every type.

## Pairing

The Loxone App pairs devices itself, over the HTTP API that `hw search` already uses. It has done so since firmware
10.3.11.13, for any technology since 15.0.5.7. The search needs the user rights Device management and Expert mode, so
pairing probably does too. None of these calls were tested:

| Call | What it does |
|---|---|
| `jdev/sps/livelearn/create/{base}/{serial}/{json}` | Pair a found device |
| `jdev/sps/livelearn/replace/{new}/{old}` | Put a found device in the place of a paired one, by serial |
| `jdev/sps/livelearn/createlightgroup/{name}/{json}` | Create a lighting group |
| `jdev/sps/livelearn/getoptions/lightgroup`, `switchboard`, … | Values the JSON may use |
| `jdev/sps/createroom/{name}` | Create a room, answers with its UUID |

- The JSON takes `name`, `roomUuid` and `description`. Depending on the device it also takes `place`,
  `switchboard`, `row`, `column`, `autoconfig` and `groupID`.
- The `capabilities` number of a found device says which: 1 place, 2 switchboard, 4 row, 8 column,
  16 automatic configuration, 32 lighting group, 64 room.
- The app takes the technologies it can search from the Miniserver (`listtree`), so it is not limited to Tree and Air.

Open questions, to be answered with a spare device:

1. Where does the Miniserver keep the new device: in the program file, or as a custom change?
2. If it is a custom change, an upload deletes it. Can `config push` carry it into the upload, as it does for users?
3. Does the device have the same element that Loxone Config would write, so that the source can take it over?

## What is needed

Two different goals hide in "never open the Windows app again".

- **Run an existing house.** Seven gaps are left, in this order.
- **Replace the app for any project.** That adds the other block types, every device kind and all integrations.
  Block types are best added when a project needs one.

| | Gap | Why here | Size |
|---|---|---|---|
| 1 | Pair and replace devices (#319, #323) | The only thing that forces the app open when hardware breaks or is added. May make #322, #341 and #359 smaller, because the Miniserver writes the element | Spike, then medium |
| 2 | Show new blocks of every type in the app (#190) | A new gate or alarm clock runs, but nobody can see it | Medium: the stand-in Miniserver, then the types in batches |
| 3 | A tested way back from a backup to a new Miniserver or SD card. The backup itself exists | The worst moment to need a Windows PC | Medium |
| 4 | Create, change and delete users, group membership, passwords | Documented API, and the code for users exists | Small |
| 5 | The rest of the object settings from source: permissions, icons of your own, and the logging fields in an input's own pane (#253, #335) | Some blocks need them | Medium, in parts |
| 6 | The last block types a home uses (below) | Until then a new block of these types has to be drawn in the app | Small, one at a time |
| 7 | Health check, logins, a protocol monitor (#490) | For finding faults. The app shows some of it | Medium |

Of the 33 block types a home typically uses, 31 were added on 2026-12-22. Left are Audio Player and Step Converter:

- **Audio Player:** 29 blocks in the test corpus, but its connectors change their order between block versions 172 and
  174, and the block belongs to an Audioserver zone (`PID=`, `SPC=`, `SpCfg=`). It needs a design first.
- **Step Converter:** none in the corpus. Its connectors need a save with every one of them wired.

## What to leave out

- **Installer business:** project planning, parts list, Multiplicator projects, Techreport, Exosphere storage,
  printing, Remote Support, LiveChat.
- **Large buildings:** Trusts, managed tablets, hotel systems (FIAS, Fidelio), BACnet.
- **A drawing editor.** `docs/design-web.md` decided against one, and nothing found here changes that.

## What stays

loxli learns a block type from a file that Loxone Config saved. So developing loxli keeps needing the app under Wine,
even when nobody using loxli does.

Loxone Config 17.3 also has its own MCP server ("Config MCP"). An assistant can place and wire blocks in the open
project and run the simulation. It needs the app running, so it does not replace the work above.

## Not looked at

- The devices tree, the parts list dialog, a running simulation, a monitor window and the planning screens.
- Auto Configuration after its "Basic Functions" step.
- The full list of Air device kinds (over 45).
- Anything that needs a connection, beyond its name.
