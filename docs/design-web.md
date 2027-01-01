# Design: `loxli web`

`loxli web serve` is a web UI for a Loxone house: to see what happens in it, to switch things, and to change how it
behaves. The user guide is [guides/web.md](guides/web.md). This page says what it is for, how it is structured, what
was decided and why, and [what comes next](#roadmap). [`design-web-mockups.html`](design-web-mockups.html) is a
clickable mockup of the structure, with example data.

## What it is for

People think in rooms, buttons, lights and moods. Blocks and wires are how Loxone implements that. So the pages show
the house first, and logic and source are another view of the same thing.

Every page answers one of three questions:

1. **What is happening?** Live values, what switched, where the power goes. You can switch things from here.
2. **Is it healthy, and why did that happen?** The Miniserver, its devices, and the cause of every event.
3. **What should it do?** What a wall switch does, what color a mood has, when a blind closes.

The first two only read the house and switch it. The third changes the Miniserver's program, and that is kept apart:
see [Structure](#structure).

The phone comes first. Everything that matters works there.

loxli does not replace the Loxone app. It switches what its pages show, with the same risk rules as `loxli tui`.
It is to replace Loxone Config, so it also makes backups, installs firmware and restarts the Miniserver.

## Structure

The navigation has two groups. A person always knows which one they are in.

| Group | Section | What it holds |
|:------|:--------|:--------------|
| See and switch | **Home** | What needs attention, pinned controls, the rooms, energy now, what just happened |
| | **Rooms** | Every control, by room, category or type, with its live value. A room and a control open from here |
| | **Activity** | What switched and what caused it |
| | **Energy** | Where the power comes from and where it goes, now and over time |
| | **System** | *Miniserver*: its messages, firmware and backups, whom it keeps out, bus and network, the log. *Devices*, by connection, room or function or as a table, also adding and replacing one. *Users* |
| Change the program | **Config** | *Overview*, *Wall switches*, *Automations*, *Blocks* with their settings and connections, *Pages* of Loxone Config, *Source*, *Changes* with the draft and the saves |

The rules that keep the two apart:

- **Only Config changes the program.** No other page has an editor. A control has a *Change in Config* button that
  opens its settings there.
- **Config looks different.** Its top bar is tinted in the color of unsaved changes and says that you edit the
  draft, not the house.
- **Switching is not changing.** Turning a light on is instant and belongs to the first group. It never touches the
  draft.
- **Pairing a device or changing a user is not a change to the draft.** The Miniserver does it at once, so it belongs to
  System. Taking it over into the program happens on Changes, like everything from outside.
  Replacing an Intercom or a 1-Wire device is the exception: the Miniserver has no search for them, so their new number
  is a change to the draft. The button stands on the same page of the device, and says so before.
  What a group of users may do is the other exception: it is in the program and nowhere else. The members of the group
  are on the same page and change at once. Each part says which it is.
- **The draft follows you.** While something is unsaved, a bar says so on every page, and leads to Config.
- **Activity and System link, they do not edit.** A save shows in the activity. The program's mistakes show on Home.
  Both lead into Config.

A control has three views: **Now** (its state, and the means to switch it), **History** (its values and events) and
**Why** (what caused the last change, what else can switch it, what it switches).

Finding the way:

- **One list of places.** `web/src/places.ts` has every page of the menu with its name, its icon and what it is for.
  The menu, the path at the top, Config's overview and the search all read it, so a page has one name.
- **The menu shows where you are.** On a wide screen, the pages of System and Config stand below their section while
  it is open. On a phone all six sections are the tab bar. System shows its pages as tabs, and Config lists them on
  its overview, because seven tabs do not fit.
- **The path shows what is above a page**, such as *Rooms › Kitchen*. On a phone it is only the page above. When the
  heading scrolls out of sight, the bar shows it. A page of the menu has no Back on a phone if nothing is above it.
- **The search finds places, not only things.** It knows what a page is for, the words of Loxone Config, and German
  words: *Sicherung* finds the backups. In Config it opens the settings of a thing, elsewhere the thing itself, and
  offers the other. Empty, it lists what was looked at last in this browser.
- **The words of the user.** `web/src/loxone.ts` has the German names, those of Loxone Config and everyday words for
  each kind of block. The search, the list of blocks and *New block* find a kind by any of them, and settings show
  their short name from Loxone Config.
- **What is not saved shows where it is.** A setting, a block, a key and an automation have the same small pen until
  the save.
- **Nothing is chosen for somebody.** A new automation has no command until somebody picks one: a blind that opens in
  the evening because *open* stood first in a list is worse than one more tap.
- **Nothing moves under a finger.** What loads late on Home keeps its place from the start.

Desktop keys follow `loxli tui` where a browser allows it: the number keys go to the sections, `Ctrl K` finds
something, `/` filters, `?` lists them all.

## Principles

| Principle | What follows |
|:----------|:-------------|
| The source is the truth | All changes end up in the Lox Logic project. There is no second way to write. |
| One draft, one save | A save restarts the program, so changes collect until somebody saves them. |
| Code decides what is risky | The compiled difference tells, never the language model. |
| Confirm little | Harmless things go through. Doors, alarms, access and heating always ask. |
| Undo instead of fear | Every save is a commit and can be taken back with one tap. |
| Never overwrite silently | Changes from Loxone Config, the app or git are found before a save. |

## Decisions

| Decision | Why | Rejected |
|:---------|:----|:---------|
| No drawing of blocks and wires | It would take most of the work, and is hard on a phone. A block is created and connected in forms, and the assistant does more at once | A copy of Loxone Config |
| The house is the first page | A first mockup opened on logic and diffs, and felt like a tool for reviewing code | Pages of Loxone Config, or diffs, as the start |
| Config is its own section | It must be clear whether a page changes the Miniserver's program or only reads and switches the house | Editors on the pages of rooms and controls, which is how it was until v0.110 |
| The pages switch controls | The terminal UI does, and looking at a light without being able to switch it sends people to another app | Leaving all switching to the Loxone app |
| Switching uses the risk rules of `actions.rs` | The CLI, the TUI and the MCP server already agree on them | Rules of its own |
| Pins are kept in the browser | They are a convenience of one person on one device | Pins on the server, for everybody |
| Needs a Lox Logic project to change things | One place to write to. Without a project, loxli shows the house | Writing to the Miniserver's program directly |
| Own assistant loop, in Rust, with any model behind an OpenAI-compatible API | One binary, and only tools that we define. It has no shell | Claude Code as a child process |
| The assistant may apply changes, within limits the server checks | Asking for every harmless change is annoying | A branch per conversation, which only a person merges |
| Asks Loxone for a new firmware only on a click | The question carries the serial number of the Miniserver | Looking every day, and a hint on Home |
| One password, inside the home network | It is for one household | Users and roles of its own |
| Records activity for 30 days | The Miniserver forgets its history when its program restarts | Asking the Miniserver only |
| Finds a pressed key from what it switched | The stream reports the states of controls, not key presses. A control's history names the key | Watching the inputs, which only works for inputs shown in the app |
| A key that switches nothing leads to a helper block, the key finder | Only lighting controllers, blinds and room controllers keep a history. A lighting controller without lamps is the smallest of them | Showing every free input in the app (hundreds on a real house); a push button as helper (no history) |
| React pages compiled into the binary | One file to install | A separate web server |
| English pages | The project is public | |

## How it works

- **Server** (`src/web/`): axum, behind the cargo feature `web`. It holds one connection to the Miniserver (`hub.rs`)
  and passes on new values as server-sent events.
- **Pages** (`web/`): React and TypeScript, built into `src/web/dist/`.
- **Switching** (`act.rs`): one control, one action. What `actions.rs` calls risky, and a switch named like a door or
  an alarm, is refused until the page has asked.
- **Draft** (`workspace.rs`): the changed files. Every change must compile before it gets into the draft.
- **Blocks** (`wiring.rs`, `create.rs`): connects, creates and deletes blocks by changing the source. A change that does
  anything else to the program is refused. What can be created comes from `loxone_config::kinds`, its words from
  `kind_words.rs`.
- **Hardware** (`hardware_tree.rs`): the tree of `loxli hw tree`, by connection, room or function. The page filters it and
  makes the table and the CSV from it.
- **Devices** (`pairing.rs`): one search or pairing at a time, in the background. The page asks how far it is. A search
  that no page asks about ends, and so does one during a save. The rules for pairing are those of `loxli hw`.
- **Users** (`users.rs`): the rules, and what would lock somebody out, are those of `loxli user`. Passwords and codes go to
  the Miniserver and nowhere else, and the assistant has no tool for users. The source follows a new name when the change
  is taken over (`people.rs`).
- **Groups** (`groups.rs`): their rights, name and push messages change in the source. Who is in a group is up to
  `users.rs`. `push_users.rs` refuses a program that takes loxli's own rights, here and in `loxli config push`.
- **The Miniserver itself** (`notices.rs`, `upkeep.rs`): messages, blocked logins, backups, firmware and restarts happen at
  once and are not part of the draft. A backup, an update or a restart is one job in the background, which goes on when
  the page closes. Nothing is saved while it runs. The question before an update or a restart comes from the server.
- **Save** (`save.rs`): look for changes from outside, compile, upload, restart, check, commit, push to the git server.
- **Files of a program block** (`workspace.rs`): a draft loads `file("…")` only from the folder of the source, or what the
  source on disk names already. Whoever can edit in the browser cannot read the server's files.
- **Assistant** (`ai/`): its tools edit a copy of the draft. `redact.rs` hides secrets from the model.
- **A simulated day** (`simulate.rs`): the program before and after a change runs through the simulator of
  loxone-config: a week by the clock, and each key or sensor behind the change. Only what differs is shown.
- **History** (`history.rs`): a save records what it changed, in the words of the Changes page. Older saves are read
  from the git history in the background.
- **A blind's day** (`day.rs`, `sun.rs`): the times that move a blind, from its wires. Sunrise and sunset are computed
  on the server; the place of the house never reaches the browser.
- **A pressed key** (`pressed.rs`): the hub keeps the latest history entries and inputs that turned on. The page asks
  every second while it waits.
- **The key finder** (`finder.rs`): a `LightController2` titled "Key finder" with two moods, so each pulse on
  `NextMood` changes the mood and writes a history entry. The hub reads its history and keeps it out of the house's
  controls and the activity. The switches view leaves out the wires to it.
- **Trying moods** (`tryout.rs`): the server remembers what the lamps did and puts them back, even if the phone is gone.
  Set lamps mean that no mood is active. If one is, somebody chose it since, and the lamps stay.

## Roadmap

In this order. When a step is done, remove it here and describe it in the [guide](guides/web.md). When plans change,
change them here.

1. **Do from the search.** `on kitchen` switches, as the palette of the terminal UI does. Mark several controls on
   Rooms and switch them at once.
2. **The day as a picture.** One lane per room: when its lights were on, its blinds closed, somebody there. The same
   picture shows the recorded past, the simulated rest of the day, and a draft against what is. Dragging over it shows
   the house at that time. This needs recorded values, not only activity.
3. **System in parts.** Devices as a grid by signal and battery, bus and network as their own view.
4. **What looks wrong, beyond the wiring.** What only a look at the day shows, such as a blind that opens two minutes
   before it closes.
5. **Suggestions.** A quiet list, such as "this motion sensor has not seen anything for 12 days". No notifications,
   and no changes that nobody asked for. This needs a few weeks of recorded activity.
6. **Other households.** Make a Lox Logic project from a Miniserver that has none, in the browser.

Small things, whenever they fit:

- Switch the operating mode at once. Planned days in the calendar go through a save; `jdev/sps/calendarcreateentry` would
  switch without a restart, but nobody has looked at the custom change it leaves behind
- On Logic: compare before and after with a slider, and change the values of a block
- Logic and source next to each other on wide screens
- A read-only mode that switches nothing

Not planned: users and roles of its own, and a full replacement of the Loxone app. Several
Miniservers may come as a read-only overview, as Sites in the terminal UI.
