# Pairing devices over HTTP (research, December 2026)

Research notes from 2026-12-21 for `loxli hw pair` and `loxli hw replace`. The protocol part was **read from the
Loxone App** (web bundle 17.3.12.11) and is **untested**: loxli has sent none of the pairing commands to a
Miniserver. Both commands were built from it and tested against a fake Miniserver only. The live test at the end
settles the open questions.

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
  layer and percent-encodes the JSON and the `|`. That the Miniserver decodes both is an assumption.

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

## Where does the Miniserver keep a paired device?

Unknown; the app does not show it. Tests in `src/config_push.rs` prove what `loxli config push` does in the cases A,
B and C, against a fake Miniserver:

| Case | `config push` | `config merge` |
|---|---|---|
| A. A custom change of its own (`/sys/custom/<uuid>.LoxCC`) | Refuses, names the device | Refuses until Loxone Config has saved the project |
| B. Inside the custom change of its base | Refuses, names the base and the device | As A |
| C. In the program file, written by the Miniserver | Refuses: the live config is not the `base` | Takes the device over and moves `base`; the next push keeps it |
| D. In another file, or in memory only | **Goes ahead and may lose the pairing** | Sees nothing |

Case D is why the command tells the user to save in Loxone Config first. If the test shows D, `config push` needs a
check of the device list against the program file.

- `loxli config upload` and `loxli config restore` do not refuse in cases A and B, they only warn.
- **Adopt:** `loxli logic adopt --uuid <device>` needs the device in a program file. That is so in case C, and in
  the others after Loxone Config has saved the project.
- **Lockfile:** a device that no declaration names is not in the lockfile. The first adopt adds it with its I/O.

## Live test

One spare Tree or Air device. The test pairs it, and step 9 removes it again. Pick a time when nobody else edits the
config or uses the app's device search.

`NEW` stands for the serial of the test device, `ROOM` for a room. Work in an empty directory outside any
repository: the files hold personal data. "In the project" means the directory with lox.toml.

### Before

1. Check that nothing is pending. In the project, run `loxli config sync`, then `loxli config push` without
   `--force`: it only stages.

   *Expected:* in sync, and no custom changes listed. If some are listed, save the project in Loxone Config first
   and run `loxli config merge`. Otherwise the way back in step 10 deletes them.

2. Take the snapshots. These commands only read.

   ```bash
   loxli config download --extract --save-as before.zip
   loxli files ls /sys/custom > custom-before.txt
   loxli files ls /prog > prog-before.txt
   loxli hw ls -o json > hw-before.json
   ```

3. Put the device into learn mode and search for it. For an Air device, use `air`.

   ```bash
   loxli hw search tree -o json > search.json
   ```

   *Expected:* `found` has `NEW` with its type and `capability_names`. Keep the file.

4. Look at what would be sent.

   ```bash
   loxli hw pair NEW --name "loxli test" --room "ROOM" --dry-run
   ```

   *Expected:* for each base a search, a `keepalive`, a `create` with the Miniserver's serial in colons, and a
   `stop`. Leave `--room` out if step 3 did not list `room`.

### Pair

5. Pair it and answer the question with `y`. Leave out `--autoconfig`, so that no program blocks appear.

   ```bash
   loxli hw pair NEW --name "loxli test" --room "ROOM"
   ```

   *Expected:* `✓  NEW (…) → paired as "loxli test" on …`.

   Note how long it took after the `y`, any warning, what the device's light does, and whether the program restarted
   (`loxli log --lines 40`). On an error:

   | It says | Meaning |
   |---|---|
   | code 403 | The user lacks a right, or the Miniserver refuses the call without the app's encryption |
   | code 400 or 404 | Probably the encoding: note the whole message |
   | code 405, 406 or 500 | See *Rights and answers* |
   | `is not in the device list` | Look in `loxli hw ls` and in the app before you try again |

### After

6. Take the same snapshots again and compare.

   ```bash
   loxli config download --extract --save-as after.zip
   loxli files ls /sys/custom > custom-after.txt
   loxli files ls /prog > prog-after.txt
   loxli hw ls -o json > hw-after.json
   diff custom-before.txt custom-after.txt
   diff prog-before.txt prog-after.txt
   diff hw-before.json hw-after.json
   cmp before.Loxone after.Loxone && echo "same program"
   ```

   *Expected:* one new device in `hw-after.json`. The other two tell the case:

   | `/sys/custom` | Program | Case |
   |---|---|---|
   | new `.LoxCC` file | same | A or B, see step 7 |
   | same | differs | C |
   | new file of another kind | same | D: note its name and size |
   | same | same | D: run `loxli reboot --yes`, then `loxli hw ls`, to see if the pairing survives |

7. Cases A and B: open each new file. `config extract` reads ZIPs, so wrap it first.

   ```bash
   loxli files get /sys/custom/<uuid>.LoxCC --save-as sps0.LoxCC
   python3 -m zipfile -c custom.zip sps0.LoxCC
   loxli config extract custom.zip
   ```

   *Expected:* `custom.Loxone` with one element. A `TreeDevice` or `LoxAIRDevice` is case A. A base (`LoxTree`,
   `LoxAIR`) with the device inside is case B. Note the attributes, and whether the I/O is below the device.

8. In the project, run `loxli config push` again, **without** `--force`.

   *Expected:* A and B name `loxli test` as a custom change. C stops because the live config changed since the base.
   A run that does not mention the device is case D: do not push.

### Undo

9. Remove the device in Loxone Config.

   1. Load the project from the Miniserver. The device should be below its base in the periphery tree. If it is
      missing, note that: a save would then delete the pairing.
   2. Save the project to the Miniserver, then run `loxli config download --extract --save-as saved.zip`. This is
      the program `logic adopt` works on.
   3. Delete the device in Loxone Config, save again, and reset the device as its manual says.
   4. In the project, run `loxli config merge --dry-run`, then `loxli config merge`. Loxone Config wrote a new
      program file, and `base` has to follow.

   *Expected:* `loxli hw ls` does not list `NEW`, `/sys/custom` looks as in `custom-before.txt`, and
   `loxli config sync` passes.

10. Only if Loxone Config cannot do that: go back to the program from step 2. This deletes every custom change and
    restarts the Miniserver.

    ```bash
    loxli config upload before.zip --force && loxli reboot --yes
    ```

`loxli hw replace OLD NEW` needs two devices of one type, so it is a test of its own with the same snapshots. Its
question is whether the UUID and the wires of the old device stay.

## Open questions

- Which case it is, A to D, and whether that differs between Tree and Air, and with `--autoconfig`.
- Whether the Miniserver accepts the commands without the app's encryption, with the `|` and the JSON
  percent-encoded.
- How long `create` takes. loxli waits up to 60 s and sends no `keepalive` meanwhile.
- Whether the program restarts, and what the device list shows during a restart.
