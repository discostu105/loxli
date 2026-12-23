# Pairing devices over HTTP (research, December 2026)

Research notes for `loxli hw pair` and `loxli hw replace`. The protocol was read from the Loxone App (web bundle
17.3.12.11) on 2026-12-21. On 2026-12-23 both commands ran against a Miniserver (firmware 17.3.12.11) with a Tree
device, an RGBW dimmer. An **Air device has not been tried**.

## Commands

All below `jdev/sps/livelearn/`, except `createroom`. The search and the lists are in the endpoint list of
[architecture.md](../architecture.md).

| Command | Meaning |
|---|---|
| `create/{ms}\|{base}/{serial}/{json}` | Pair a device the running search found |
| `replace/{new serial}/{uuid}` | Put a found device in the place of a paired one, named by its **UUID** |
| `getoptions/lightgroup` | Light groups: JSON list of `uuid`, `name`, `roomUuid` |
| `getoptions/switchboard`, `heatswitchboard`, `wallboxswitchboard` | Switchboards by name |
| `createlightgroup/{name}/{json}` | New light group; the JSON holds `room` |
| `jdev/sps/createroom/{name}` | New room; answers its `uuid` |

- `{ms}` is the Miniserver's serial from the search result, written with colons (`50:4F:94:00:00:01`). Search
  and identify take it without colons. A result without a Miniserver serial gets the base alone.
- `replace` has neither base nor settings. The Miniserver has to know the new device from the search.
- The app has no command below `livelearn/` to unpair or delete a device.
- loxli does not send `createlightgroup` and `createroom`.

### Settings of `create`

Compact JSON. The app sends only the fields the device offers in `capabilities`, a bit mask in the search result:

| Bit | Capability | Field |
|---|---|---|
| 1 | place | `place` |
| 2 | switchboard | `switchboard`, the name; an unknown name is a new board |
| 4 | row | `row`, 1 to 100 |
| 8 | column | `column`, 1 to 100 |
| 16 | autoconfig | `autoconfig`: `true` makes the Miniserver create basic program blocks |
| 32 | light group | `groupID`, the UUID |
| 64 | room | `roomUuid`; the bit counts from firmware 16.2.11.8, before that every device takes a room |

- `name` is always sent; without one the app takes the name the device reports. `description` needs no capability.
- The app offers `autoconfig` switched on. loxli sends it only with `--autoconfig`.
- Names in the app allow letters, digits, spaces and a few signs, no slash and no double quotes.
- The app encrypts the whole command, so the JSON is not encoded by itself. loxli sends the command without that
  layer and percent-encodes the JSON and the `|`. The Miniserver decodes both (live).

### Order

1. `search/{base}/{client}`, then `results`, and a `keepalive` every 10 s.
2. `create` or `replace` **while the search runs**. The app neither stops nor restarts it.
3. The app drops the device from its results and reads the bases again. `stop` follows when the user leaves the
   screen.

loxli does the same for one device: search, one write without a retry, `stop`, then the device list for up to 60 s.

### Rights and answers

- Pairing and replacing need the right Device management; the search needs Expert mode as well.
- The app takes any code from 200 to 399 as a success. The value may be empty.
- 405: the serial is in use. 406: the base has no room for more devices. 500 for an Air device: it did not answer.
  403: the user lacks a right.
- Limits, unless the base reports its own: 128 devices on an Air base, 50 on a Tree branch.

### What may replace what

The app offers a device for replacement when both have the same type on the same Miniserver. Hardware versions
(`_V2`) count as the same type. So do some generations: the Air Keypad and the Air NFC Code Touch, their Tree
versions, the RGBW and the warm white Tree spots, the Touch Pure with and without CO2, and the presence sensors
and their smoke variants. loxli warns outside of these and leaves the decision to the user.

### Other technologies

From firmware 15.0.5.7 the app uses the same calls for every technology that `listtree/techs/-1` names. The search
target is then `{ms without colons}|{base}`. For `networkspeaker` and `treeturbo` it is the UUID of the base's
first caption. `loxli hw search` follows this. `hw pair` stays with Tree, Air and Link, the technologies `hw ls`
can check.

## What the Miniserver does (live, Tree)

- `create` and `replace` answer code 200 with an empty value, within a second. The program runs on, and the device
  is in the device list and online at once.
- `place`, `switchboard`, `row` and `column` become `Installation=`, `SwitchBoard=` with the board's UUID in
  `SwBU=`, `SwitchBoardRow=` and `SwitchBoardPos=`. The room goes into the `IoData` of the device and its I/O.
- The program file stays as it is. The change is a **custom change**, and it survives a program restart. Loading an
  uploaded program deletes it, and the device is unpaired again.

### A paired device

The custom change is the one of the element the device goes below, the caption of its Tree branch
(`<C Type="LoxCaption" CaptionType="3" …>`). It holds **the new device alone**, none of the others on the branch. The
device has new UUIDs and its `Online` and I/O children.

### A replaced device

The custom change is the one of the device. It is the `TreeDevice` with the new `Serial=`, its `IoData`, and **none of
its I/O**. UUID, name, room and wires stay.

### What Loxone Config makes of it

Read by loading the program from the Miniserver and saving it to a file.

- Paired: the device is the last child of the caption. Replaced: the device has the new serial. The I/O stays.
- `WF=` loses the bit `0x1000000`, on the device and on each child. `V=` is the program's.
- Loxone Config also numbers the new device: `BlinkPos=` and `IName=` of its `Online`. It writes `TId=` on every
  device it saves. The Miniserver never writes `TId=`, not even for a device whose `TId=` is in the program.

`loxli config merge` does the same, without the numbers and the `TId=`. Loxone Config adds them when it opens that
program, and changes nothing else about the device.

## What loxli does with it

| Command | Paired or replaced device |
|---|---|
| `loxli config merge` | Takes it over. A new serial goes into the source where `serial:` names the old one |
| `loxli config push` | Refuses until the merge, then uploads the device as part of the program |
| `loxli config upload`, `restore` | Warn, and delete it |
| `loxli logic adopt --uuid` | Works after the merge |

The fold is in `src/custom_changes.rs`. When anything else in the file differs from the program, the merge refuses.

For an Air device the same code expects the device in the custom change of its Air base (`LoxAIR`). That follows
from the Tree and was never recorded.

## A test without a spare device

A Tree device whose serial in the program is another one counts as unpaired. The search finds it without learn mode.
So one paired device is enough:

1. Save the way back: `loxli config download --extract --save-as before.zip`.
2. Copy the project. Change the device's `Serial=` in the copy's program file to a made-up one, upload that program
   and restart. The device is offline from here on, and its lamp or sensor does not work.
3. `loxli hw replace <made-up> <real> --yes`, or `loxli hw pair <real> --base <branch> --yes`.
4. In the copy: `loxli config merge`, then `loxli config push`. Compare the program with `before.Loxone`.
5. Upload `before.zip`, restart, and check with `loxli config sync` and `loxli hw ls`.

For the other direction, `/sys/custom/<uuid>.LoxCC` opens with
`loxli files get`, `python3 -m zipfile -c c.zip sps0.LoxCC` and `loxli config extract c.zip`.

## Open questions

- An Air device: the file its pairing is in, and how long it takes. loxli waits up to 60 s and sends no `keepalive`
  meanwhile.
- `--autoconfig` and `--light-group`: which program blocks the Miniserver creates, and where it keeps them.
- Whether two devices paired one after the other share one file. loxli takes over any number of new devices in it.
