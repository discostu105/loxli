# Changing blocks from the app (research, December 2026)

Research notes for `loxli config merge`. The commands were read from the Loxone App (web bundle 17.3.12.11) and tried on a
Miniserver (firmware 17.3.12.11) on 2026-12-23. What they write into the program is in
[loxone-format.md](../../crates/loxone-config/docs/loxone-format.md) (*Blocks changed in the app*).

## Switching times

Both commands go to the block's UUID and replace all times of the block:

| Block | Command |
|---|---|
| `DayTimer` | `jdev/sps/io/{uuid}/set/{count}/{mode};{from};{to};{activate}[;{value}]/…` |
| `HeatIRoomController2` | `jdev/sps/io/{uuid}/set/{count}/{mode};{from};{to};{temperature};{activate}/…` |

- `{mode}` is the `Mode=` number of the day: 0 holiday, 3 to 9 Monday to Sunday.
- `{from}` and `{to}` are minutes of the day. `{activate}` is 0 or 1.
- The room controller has a timer of its own in the structure file (`UUIDTimer=`). That UUID answers 404.
- The room controller does not store times with temperature 0 (Eco).

**Only for a block that has days.** A Miniserver restarted by itself, for about 90 seconds, after times were set on
`DayTimer`s without `Modes=`. The entry list of an alarm clock (`entryList/put`) was changed right before, so it is not
proven which one it was. Neither was repeated. On a timer with days the command worked every time.

## Settings

The app's settings editor writes a block's fields by number. Seen on a `Memory`, a `PulseAt` and a `PushButton`:

| Number | Field |
|---|---|
| 100, 101, 112 | name, displayed name, hint |
| 102 | statistics |
| 200, 201 | shown in the app, visualization password |
| 202, 203 | category, room (UUID) |
| 206, 207, 208 | rating, favourite, icon (path in the icon library) |
| 400 and up | parameters in the order of the connectors. A wired one is locked |

Each change is a custom change of the block, at once and without a restart. Loading an
uploaded program deletes it.

The downloaded ZIP does not have it: its program, `LoxAPP3.json` and `permissions.bin` are the ones last uploaded.
`/data/LoxApp3.json` shows the new name and room at once.
