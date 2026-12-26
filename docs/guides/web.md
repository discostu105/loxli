---
title: Web UI
layout: default
parent: Guides
nav_order: 2
---

# Web UI

> **Status: in progress.** You can see and switch the house, and change the moods of lights, wall switches, blinds and
> automations, edit the source, and ask the assistant for anything else.

```bash
loxli web serve      # open http://127.0.0.1:8480
```

The web UI works on phone and desktop. It has two parts, and it always shows which one you are in:

- **See and switch**: Home, Rooms, Activity, Energy and System. Here you look at the house and switch it. Nothing
  you do here changes the program.
- **Change the program**: Config. Only here you change what the Miniserver does. Its top bar is amber and says
  *You edit the draft, not the house*. The number next to Config counts what you changed and have not saved.

The pages to see and switch:

- **Home**: the operating mode, sunrise and sunset, what needs attention (smoke, stale air, devices with problems,
  messages of the Miniserver, low batteries, errors in its log, mistakes in the program), your pinned controls, the rooms, where
  the power goes now, and what switched just now. With the assistant on, it suggests questions to ask.
- **Rooms**: every control, with a switch in its row. Type to filter, show only what is on, and group by room,
  category or kind.
- **A room**: its lights, blinds and sensors, live, and its devices. Temperature, humidity and CO₂ sensors that record
  statistics show their day as small curves, one under the other.
- **A control**: three views. *Now* shows what it does and lets you switch it: the moods of a light, a dimmer's
  level, a blind's position. *History* shows what switched it and, with statistics, its values over a day or a month.
  *Why* shows what switched it last and what else can switch it. *Change in Config* opens its settings, and *Pin to
  Home* puts it on Home.
- **Activity**: everything that switched, what caused it, and what was saved.
- **Energy**: where the power comes from and where it goes, as a picture, [over a day, a week or 30 days](#energy), and
  every meter. A house without solar, grid or battery meters does not have this page.
- **System**: what the Miniserver reports, how it is (firmware, program, CPU, memory, SD card, clock), devices that are
  offline, have a low battery or a weak radio signal, new errors on the bus and network, and the [log](#system). It is
  also where you [make a backup, install firmware](#backups-firmware-and-restarts) and let somebody in again. **Devices** is a
  tab of it: which ones work and which do not, what a device switches and what uses its sensors. *Make it flash*
  helps to find it, and it is where you [add or replace one](#devices).

Config has these pages:

- **Overview**: what you changed and have not saved, whether somebody else changed the program, and
  [what looks wrong in it](#system).
- **Wall switches**: what each key does.
- **Automations**: what the house does by itself.
- **Blocks**: every light, blind, sensor, device, room and logic block with [its settings](#changing-settings) and
  [connections](#connecting-blocks), the moods of a light, and when a blind moves. [*New block*](#creating-a-block)
  creates one.
- **Pages**: the pages of Loxone Config, to look at. Tap a block to see its wires and settings. A wire lights up
  when its value is on, as far as the app shows that value. Your unsaved changes are marked.
- **Source**: the program as Lox Logic.
- **Changes**: what you changed and have not saved, what that does over a day, and [the saves](#what-was-saved).
  *Source* compares all changed files with what they were. F7 goes to the next change.

In Config, *Settings*, *Page* and *Source* at the top show the same thing in another way: as you use it, on its page
of Loxone Config, or as Lox Logic. Select another block, or put the cursor somewhere else in the source, and they
follow.

### Finding your way

- **The menu**: on a wide screen on the left, on a phone at the bottom. When System or Config is open, its pages are
  below it. On a phone they are tabs in System, and a list on the Overview of Config.
- **The path** at the top says where a page is, such as *Rooms › Kitchen*. Tap a part to go there.
- **The search** at the bottom finds rooms, controls, devices, blocks, pages and lines of source. It also finds what
  you want to do: type *backup*, *add user* or *new automation*. The words of Loxone Config and German ones work too, such
  as *periphery* or *Sicherung*. A block is also found by what kind it is: *Treppenlicht* or *staircase light*. In
  Config a thing opens with its settings, elsewhere as it is now. The button in its row opens the other one. Before
  you type, the search lists what you looked at last.

What you changed and have not saved has a small pen, in lists and on the switches. **Changes** links to its block and its lines.

## Switching the house

Lights, dimmers, blinds and plain switches switch at once. A short note shows the `loxli` command that does the
same, to copy. A door opener, a gate, an alarm or anything named like one asks first. These are the rules of the
command line and the terminal UI.

Pinned controls are remembered by the browser, so each phone has its own.

On a keyboard: `1` to `6` open the six sections and `/` goes to the search. On a control, `n`, `c` and `w` show Now,
History and Why, and `e` opens it in Config. `Ctrl+K` goes to the search from everywhere, and `?` lists all keys.

## Changing moods

Open a light to change its moods. This needs a Lox Logic project in a git repository (see [Source](#source)).

1. Tap a mood and set its name, brightness and colors. Nothing happens in the house yet, unless you turn on
   **Try it on the lamps**.
2. Tap **Review** to see all your changes, in words and as source.
3. Tap **Save**. loxli uploads the project, as `loxli config push` does, and restarts the program of the Miniserver.
   Then it commits the change, and pushes it if the branch has a remote.

With **Try it on the lamps**, the real lamps follow what you set. They go back when you close the mood, or when loxli
has not heard from your phone for 45 seconds. If somebody switches the light meanwhile, it stays as they want it.

**Undo** takes a save back, and is a save itself. It works until something else changes the same file.

Unsaved changes are in `web/draft.json` in the data directory. They survive a restart of loxli.

When a change may be about doors, alarms, access or heating, **Save** asks once more.

Save refuses when the project has uncommitted changes. If the upload fails, the source stays as it was and you keep your changes.

## Changing wall switches

**Wall switches** shows the switches of the house and what their keys do, and so does each room. A switch is drawn
as it looks on the wall when the program file tells what it is:

- A Touch or Touch Pure, with its five touch points.
- A Touch Pure Flex, with its tiles on the picture of its face from Loxone Config. The tiles are numbered, and the
  list below says what each one does.
- Digital inputs, with a push button each.

Any other switch is a list of its keys. Tap a key, a touch point or a tile to give it something else to do: pick a
light, blind or switch, and what happens to it. A key can do several things at once.

You can also find a key by pressing it. Tap **Find a key** and press the key on the wall. A few seconds later its
editor opens. loxli waits for two minutes.

- The Miniserver does not report a key press. It reports what switched, and its history says which key did it. It
  keeps a history for lights, blinds and room controllers. So loxli notices a key that switches one of those.
- A key that does nothing yet, or only switches a switch or push button, is not noticed. The page says how many
  such keys there are. Pick them from the drawing or the list, or add the key finder (below).
- A key whose input is shown in the app (*Use* in Loxone Config) is always noticed.
- When something switched and no key did it, or the key works through logic, loxli names what switched. Its page
  lists the keys that lead to it.

**The key finder** makes those keys findable. Tap **Make them findable** while loxli waits, then save.

- It is a lighting controller without lamps, called "Key finder", in its own file `key_finder.loxl`. Every key that
  nothing else reports leads to its *next mood* input. A press changes its mood, and its history names the key.
- The Loxone app shows it as a light. loxli's pages do not list it, and a key that leads only to it still counts
  as doing nothing.
- A key that gets a function later keeps its wire to the key finder. That does no harm. *Make them findable*
  brings the list up to date: new keys join, and keys that are found without it leave.
- Do not rename it: loxli knows it by its name.
- **Remove the key finder** takes it out again. This save cannot be undone under History, so use that button.

A tile of a Touch Pure Flex also has what the panel does by itself, without the program: a command for a tap, and
one each for the arrow up and the arrow down. Pick a command and the blinds or lights it is for. loxli offers the
commands it knows (toggle, open or close a blind, the next mood of a light) and those that a tile of your panels
already has. It writes the change into the source as `tiles`.

Some things stay as they are:

- A connection drawn in Loxone Config is not in the source. Add it there first (`loxli logic adopt`).
- What goes through logic (and, or, timers) changes in the source. loxli shows where.
- Where a tile is, its picture and its text change in Loxone Config.
- Other commands of a tile, and what a panel can reach, change in the source (`tiles`).
- The tiles of a Touch Pure Flex Air change in Loxone Config.

Panels that have the same `tiles` in the source change together, and the tile says so.

loxli compiles every change and refuses it when anything else would change too.

A link opens a key or a tile, ready to change: `/switches#<uuid of the key>`. The uuid is the one of the key's
input in the program, which for a tile is its touch area. `/switches#<uuid of the panel>/<number of the tile>`
opens a tile by the number the source has for it, and `/switches#<uuid of the panel>` shows a switch.

## Changing settings

**Blocks** lists everything that has settings: what the app shows, logic blocks, devices with their inputs and
outputs, operating modes, rooms and categories. Type to filter by name, room or kind. The inputs and outputs of a
device show when you search for them, and on the page of the device. The page of a room lists what is in it.

The page of a block says what it does and has its settings in groups:

- **Settings**: what this kind of block has, such as run times, limits and temperatures. Those you rarely need are
  under *More settings*. Tap one to change it. Each says what it means, its unit, its default, and the short name that
  Loxone Config has for it. When another setting makes yours useless, such as a light that goes off earlier anyway, it
  says so.
- **Name and room**: its name, room and category. A device takes its inputs and outputs along to another room, except
  those that are in a room of their own.
- **In the app**: whether the app shows it, its icon, and who sees it (below).
- **Recording**: whether the Miniserver records statistics, and how often.

A setting that logic decides says so and changes in the source. What has no pen can only change in Loxone Config,
because the source of the project does not have it.

Blocks often come from the same template, such as all blinds. Then loxli asks whether to change all of them or only
this one. For only this one, it adds a parameter to the template and leaves the others as they are.

loxli compiles every change and refuses it when anything else would change too.

### Who sees a block

**Who sees it** gives users and groups the right to a block, everywhere, only at home, only away from home, or never.

- One right is enough: on the block, its room or its category, for a user or for a group they are in.
- *Never* is stronger than all of them. The page lists these people under *Not*.
- Without any right, the app does not show the block. The groups with full access see everything.
- A room and a category have the same, for all that is in them.

Users and their groups change under [Users](#users).

### Connecting blocks

The page of a block shows its **Inputs**, which it reacts to, and its **Outputs**, which it passes on, with the block
at the other end of each connection.

- **Connect** asks for three things: the input or output, the other block, and its output or input. The usual output is
  picked already.
- The cross takes a connection off.
- An input that has a value says so. A connection replaces the value.
- An input that something is connected to already says so too. The new connection joins the old one.

A connection without a cross is written in a template, calculated in the source, or drawn in Loxone Config. The line
below it says which. Change it there.

### Creating a block

**New block** lists around 150 kinds in plain words, the ones people use most first. Search for what it should do, such
as *mail* or *timer*. Then loxli asks for:

- Its name, its room and its category.
- What it cannot do without, such as the address of a web request.
- The page of Loxone Config that shows it. The page where most of the room is comes first. The page makes no difference
  to what the block does.
- What it belongs to, for a kind that is part of something else, such as a command of a virtual output. The page of the
  virtual output has a shorter way, **Add to it**.

Then the page of the new block opens, to connect it and to change its settings. Tree and Air devices are
[added on the page Devices](#devices). An Extension cannot be created here.

### Deleting a block

**Delete** is at the end of the page of a block. loxli first lists what goes with it, such as the commands of a virtual
output, and what is no longer connected. Something that a rule, a template or the assistant's logic still needs stays,
and loxli says what needs it.

All of this collects in the draft like every other change. The house keeps running the old program until you save, and
**Changes** lists each new block, each deleted one and each connection.

### When a blind opens and closes

The page of a blind shows its day as a picture: midnight to midnight, with night and daylight, and each time at
which the program opens or closes it. Drag a time to another one, or tap it and type the time. The list below the
picture has the same times for the keyboard. loxli then asks you to confirm, and says what else moves at that time.

A time is on the picture when the wiring tells it for certain:

- A daily pulse or a schedule (`schedule`) is connected straight to the blind's input for opening or closing.
- Or to such an input of a central block that has the blind as a member.
- A pulse at sunrise or sunset is drawn at today's time. It changes under **Automations**.

Everything else that moves the blind is named below the picture, with a link to where it changes: the sun automatic,
rules, keys, and pulses or timers that logic can hold back. A schedule with different times on weekdays and at the
weekend shows one day of the week at a time.

Sunrise and sunset are calculated from the place of the house in the program file and today's date. The place stays
on the server; the browser gets the two times only, and shows them on its own clock. Without a place the picture has
no sunrise and sunset.

## Changing automations

**Automations** lists:

- The rules of the project (`rule`). Switch one on or off, change when it runs and what it does, delete it, or make a
  new one. A condition loxli has no words for stays as it is.
- Rules made in the Loxone app. They change there.
- The times of schedules (`schedule`) and of daily pulses.
- Operating modes: which one is on, and on which days the calendar switches one on. *Plan days for a mode* adds days,
  such as a vacation. The mode in the first line of Home leads here.

A rule can control lights, blinds and switches that the app shows. Type a room to add all its lights or blinds at once.
What you say for the first blind counts for the others, until you change one. The first rule of a house must come from
the app.

## What a change does over a day

Before you save, **Changes** shows under *Over a day* what the house would do differently. loxli runs the program
before and after your changes through a simulated week and compares them:

- **By the clock.** A week with nobody home, for schedules and timers. Days that differ in the same way go together:
  *Monday to Friday*.
- **A key or a sensor.** loxli presses each key that leads to what you changed, at 20:00, and turns each motion
  sensor or contact on for a minute.

For each light, blind or switch that differs you see two bars, now and before, with the times in words: *on
06:00–07:30, 16:00–23:00*. A blind's bar is as dark as the blind is closed. The mark is the moment of the press.

The simulation is not the house, and says where it ends:

- Rules, the app and what people do by hand are not part of it. A changed rule is named under *Not simulated*.
- Sensors that measure something read 0. It is dark all day, and no wind blows.
- The simulator only knows blocks whose behavior Loxone documents. Where it stops, *Not simulated* names the block
  and the reason.
- A change that only shows in a case loxli did not try shows nothing. *What was simulated* lists the cases.

## The assistant

Type what you wish for into the search at the bottom, or tap the speech bubble. German and English work:

- *Make the kitchen light warmer in the evening*
- *Why did the hall light go on last night?*
- *Turn the kitchen to dimmed*

The assistant reads the house and its source, and prepares the change. Questions work without a project, changes need
one.

### Asking

The assistant also answers questions, from what the house says now:

- *What is on in the living room?* The current values.
- *How does the hall light work? Where is the blind schedule?* It reads the source and explains it.
- *What happened last night?* What switched and why, and the Miniserver's log.
- *What was changed last week?* The saves, with what each changed, and what was changed in the Loxone app since.
- *How cold was the bathroom last night?* Values over a day or a month, for things that record statistics.
- *Is a device offline?* Firmware, memory and CPU of the Miniserver, and devices that are offline, missing or replaced.

The log needs a Miniserver user with administrator rights.

While it works, you can close the page. You cannot change anything else yourself once it starts changing the source.
**Stop** ends it, and no change is prepared. loxli keeps conversations for 30 days, in `web/chats/` in the data directory.

### Applying changes

Below the answer you see what would be different, and its source. A moment later, what it does
[over a day](#what-a-change-does-over-a-day) follows. It comes from the simulator, not from the language model.
**Apply** saves it, as **Save** on **Changes** does:
it restarts the program of the Miniserver. **Undo** takes it back, before and after.

The assistant can also apply a change without you looking at it first:

- Say so: *make the hall warmer and apply it*, or afterwards *yes, apply it*.
- Turn on **Apply at once** above the text field. It holds for this browser.

loxli still waits for your OK when:

- the change may be about doors, alarms, access or heating
- you have other unsaved changes, which would be saved with it
- it would overwrite what somebody changed on the Miniserver

### Switching things

Ask, and the assistant switches it at once: moods and lamps of lights, blinds, switches, push buttons, and the
temperature of a room. A change of the source works only after you applied it, so apply it before you try it out.

It refuses what could do harm, which you do in the Loxone app:

- doors, gates, alarms and intercoms
- what the app asks a password for
- what the `confirm:` list of your config names
- switches and push buttons that sound like doors, pumps, water, heating or a pool cover

### Setting it up

It needs a language model behind an OpenAI-compatible API:

```bash
export LOX_WEB_AI_URL=https://gateway.example/v1     # without /chat/completions
export LOX_WEB_AI_MODEL=openrouter/anthropic/…
export LOX_WEB_AI_KEY=…
loxli web serve
```

To speak instead of typing, also name a model that takes sound, such as `openrouter/google/gemini-3.5-flash-lite`, in
`LOX_WEB_AI_SPEECH_MODEL`. The microphone needs HTTPS, or `localhost`.

loxli sends the key as the virtual key of a [Bifrost](https://docs.getbifrost.ai) gateway (`x-bf-vk`). For other
services, set `LOX_WEB_AI_AUTH=bearer`. Without a key there is no assistant.

### What the language model sees

The model for speech gets your recordings, and the names of rooms and devices. loxli does not keep recordings.

The assistant's model gets what it asks for: names of rooms and devices, their values, what switched them, and source files.

loxli hides the following, and the assistant cannot change it:

- users, groups, and who may open which door
- addresses, keys, passwords, serial numbers, and the location of the house. So it cannot replace a device either
- all texts in C programs

loxli recognizes keys and passwords by their names and looks. A password that looks like a plain word, in a place that
does not say so, is not recognized. Do not keep such a thing in the source.

The assistant has no tool to reach another computer. A name or comment in the house that tries to give it orders can at
worst switch something harmless, or apply a change that is not about doors, alarms, access or heating. You can undo that.

### Traces, metrics and logs

loxli can send traces of the assistant to [Arize Phoenix](https://arize.com/docs/phoenix), or to another OTLP service:
each question, what the model and the tools did, tokens, times and errors. It also traces saves, speech, and each
request that changes something.

```bash
export OTEL_EXPORTER_OTLP_ENDPOINT=http://phoenix.example:6006
export OTEL_EXPORTER_OTLP_HEADERS=authorization=Bearer%20…
export OTEL_RESOURCE_ATTRIBUTES=openinference.project.name=lox-web
export OTEL_METRICS_EXPORTER=none OTEL_LOGS_EXPORTER=none   # Phoenix takes traces only
export LOX_WEB_TRACE_CONTENT=true     # also what you and the assistant say
```

With an OpenTelemetry Collector or another service that takes all three, leave out the two `none`. loxli then also
sends:

- **Metrics:** request times by route, the assistant's turns, time to the first word, tokens and cost by model,
  failed model calls, tool times, saves, lost connections to the Miniserver, and the state changes it sends.
- **Logs:** the warnings and errors that loxli prints.

Without `LOX_WEB_TRACE_CONTENT`, traces and logs hold no conversations and no names from the house. With it, loxli hides
in them what it hides from the language model. Recordings are never sent there.

## What was saved

**Changes** lists the saves by day, each with what it changed. Tap a save to read it in full. *Source* shows its files
before and after, and **Undo this save** takes it back. This is a save too: the program restarts, so loxli asks first.

- The page of a control lists the saves that changed it, under *What changed here*. That covers its moods and settings,
  and the keys and automations that switch it.
- **Activity** shows the saves among what switched.

loxli keeps what each save changed in `web/saves.jsonl` in the data directory. A save without that, such as one from
another computer or an older loxli, is read from the git history: loxli compiles the source before and after it, which
takes a moment. If that does not work, the save shows its source only.

## Changes from outside

Somebody can also change the house in Loxone Config, in the app, or on another computer. loxli looks for that when you
open **Changes**, when you tap **Check**, and before every save. Until you settle it, you cannot save.

| Changed | What loxli does |
|:--------|:--------------|
| On the git server | Brings it in. Your unsaved changes go on top. |
| On the git server, in the same lines as yours | Asks: **Take over** their lines or **Keep mine** |
| In Loxone Config, where your project says nothing | **Take over** makes it part of the project |
| In Loxone Config, where your project says something else | Asks: **Take over** changes your source, **Keep mine** lets your next save overwrite the change |
| In the app or with loxli: new, changed or deleted users, and their groups | Shows what changed. **Take over** saves it into the program, and into your source where it names them |
| In the app or with loxli: a device was paired or replaced | Shows it. **Take over** saves it into the program |
| In the app: anything else, such as moods and automatic rules | Lists it. Load the project in Loxone Config, save it there, and check again |

**Take over** is only there when loxli can write the change as source: moods, and titles and values of blocks outside
templates. loxli asks once more before it overwrites something, and when a change may be about doors, alarms, access or
heating.

Two cases need git by hand:

- Both this computer and the git server have commits that the other lacks. loxli forces nothing. Bring them together
  with `git pull --rebase` and `git push`.
- The project builds on a program file (`base` in `lox.toml`) that this computer lacks. loxli gets it from the
  Miniserver if that still runs it. Otherwise, copy the file from the computer that saved last.

A save refuses when it would delete a change to users that is not taken over yet, such as a new access code.

## Opening it from your phone

Other devices need a password:

```bash
LOX_WEB_PASSWORD=… loxli web serve --listen 0.0.0.0:8480
```

loxli speaks plain HTTP. For anything beyond a trusted home network, put a reverse proxy with HTTPS in front of it,
and do not open it to the internet. Restarting loxli logs everyone out.

## Source

In a directory with a `lox.toml`, or with `--project DIR`, the source is your project's files. Otherwise loxli
downloads the program from the Miniserver and decompiles it.

**Source** shows the files on the left and the open file on the right. `Ctrl+P` finds a file, `Ctrl+Shift+F` searches
all of them. A click on a line number puts the line into the address, to link to it. Files with unsaved changes have a
dot.

### Editing it

You can edit the files of a project, and its C programs. To add, rename or delete a file, use an editor on a computer.

What you type is stored as a draft after a pause. Nothing happens in the house until you save it on **Changes**,
together with what you changed on other pages. Below the text you see how far it is:

| It says | Your text is |
|:--------|:-------------|
| Storing… | in this browser |
| Not saved yet | in the draft |
| Saved | what the Miniserver runs |
| Not stored | in this browser only. loxli tries again |
| Changed somewhere else | in this browser only. Choose **Take theirs** or **Keep mine** |

loxli marks mistakes while you type. A draft with a mistake is kept, but you cannot save it, or change things on other
pages, until you fix it. loxli does not check C programs, except for brackets without a partner.

| Key | What it does |
|:----|:-------------|
| `Ctrl+Space` | Suggests blocks, inputs, names and rooms |
| `F12` or `Ctrl`+click | Goes to where a name comes from |
| `Shift+F12` | Finds where a name is used |
| `F2` | Renames it everywhere. This leaves a `moved` line, which you can delete after saving |
| `F8` | Goes to the next mistake |
| `Ctrl+F` | Finds and replaces |
| `Ctrl+/` | Turns lines into comments |
| `Shift+Alt+F` | Formats the file |
| `Ctrl+S` | Stores the draft now |

**⋯** has the same for phones, and discards the changes of one file. Bars next to the line numbers show what changed.

## Devices

**System › Devices** adds and replaces Tree and Air devices. It uses the Miniserver's device search, so loxli's user
needs the rights Device management and Expert mode. It also [replaces an Intercom or a 1-Wire
device](#an-intercom-or-a-1-wire-device).

**Add a device** searches, by cable (Tree) or by radio (Air), for devices that are not paired yet.

1. Pick the device in the list. *Make it flash* shows which one it is.
2. Give it a name. loxli also asks for the room, the place and the switchboard, if the device takes them.
3. **Pair**. The Miniserver works with it at once.
4. **Take it over** into your program. Until then nothing can be saved, because a save would undo the pairing.
5. Connect it on its page in Config.

**Replace it**, on the page of a device, puts a new device in the place of a broken one. Name, room and connections
stay. The old one no longer works with this Miniserver. When the new one is another kind of device, loxli says so and
asks first.

When a device does not answer, its page says what to check first, such as the battery or the cable, and since when
the Miniserver reports it.

When a device does not show up:

- A Tree device needs its cable and power. One that is paired with another Miniserver does not show up.
- An Air device has to be in pairing mode: its status light flashes red, green and orange. With a battery, take the
  battery out and put it in again, and hold the pairing button for 5 seconds if it has one. Without a battery, switch
  its power off for 10 seconds. Pairing mode starts about 2 minutes after the power is back.

A search ends after 5 minutes, when you leave the page, or when somebody saves. The Miniserver runs one search at a
time, so it also ends a search in the Loxone app.

### An Intercom or a 1-Wire device

No search finds these. **Replace it** asks for the number of the new device instead, and for an Intercom also for its
address in the network. The number is on the device. This is a change of your program: it is in the draft, and counts
once you save.

If a 1-Wire sensor has no number on it, Loxone Config can find it with *1-Wire Learn*. loxli cannot do that yet.
Replacing these devices has not been tried on a Miniserver yet.

Pairing was tested with Tree devices. An Air device has not been tried yet. `loxli hw` does the same in the
[terminal](../../COMMANDS.md#pairing-and-replacing-a-device), and has two more options: the light group, and basic
blocks that the Miniserver creates for the device.

## Users

**System › Users** shows who may use the house, in the app and at the door. loxli's user needs the right to manage users.
Only an administrator can change administrators.

**Add a user** asks for a name, a password, the groups, and whether they get in at any time or only for a time. The page
of a user changes:

| | |
|:--|:--|
| **Rename** | They log in with the new name from then on. Your source follows when you take it over |
| **Access** | At any time, only for a time, or not at all. A disabled user keeps everything and can come back |
| **Groups** | What the members of a group see and use. See [Groups](#groups) |
| **Passwords** | The one to log in, and the visualization password for secured blocks. loxli never shows them |
| **NFC tags** | Hold the tag to a Code Touch, or type its ID |
| **Access code** | 2 to 8 digits, for a Code Touch |
| **Delete** | With their password, tags, code, groups and rights. This cannot be undone |

The Miniserver changes a user at once, without a save. **Take them over** then puts the change into your program. Until
then nothing can be saved, because a save would undo it.

loxli asks before it changes who gets in and what somebody may do. It refuses what would lock you out:

- to disable, limit, rename or delete the user it connects as, or to change their password
- to disable, limit or delete the last administrator

In our tests one of ten deletions restarted the Miniserver, and the user was still there. Look again a minute later. To
keep somebody out, disabling is enough.

Not tried on a real Miniserver yet: setting a visualization password, removing an access code, and taking over a deleted
user.

[`loxli user`](../../COMMANDS.md#creating-changing-and-deleting-users) does the same in the terminal.

### Groups

Below the users are the groups. What a group may do, all its members may do. The page of a group has two parts, which
work differently:

- **Members** change at once on the Miniserver, like everything about a user.
- **What members may do** is part of your program. A change waits in the draft until you save, and the save asks again.

The rights are those of Loxone Config in plain words, from *Use the app and the website* to *Make backups of the
Miniserver*. The end of the page lists the names Loxone Config uses. loxli warns about the rights to manage users, to
change the program, and to read files or backups with the hashes of all passwords.

- Two rights bring others along, as in Loxone Config: who changes the program may also update the Miniserver and make
  backups, and who manages users may change their own password.
- **What members never may** is stronger than any other group. Somebody in two groups may do what either allows, but
  nothing that one of them forbids.
- **Add a group** starts with the right to use the app. Save it, then add the members.
- **Delete** works for a group made with loxli, once nobody is in it. Loxone Config deletes the others.
- Full access comes with every Miniserver and cannot be changed.
- A group inside another one, and *Multi-Factor Authentication*, are set in Loxone Config.

loxli refuses a change that would take a right it needs from its own user, or after which nobody could change the
program or manage users. The assistant cannot change groups.

Not tried on a real Miniserver yet.

## System

**System** asks the Miniserver every few seconds while it is open. CPU and memory show as a line since you opened the
page. Bus and network show only errors that are new since then. Lost buffers are left out: they are routine when the
network is busy.

The log is the Miniserver's own: starts, errors, devices that went offline, failed logins. Type to find lines, or show
only warnings or errors. Lines that say the same, apart from numbers, show as one with how often they came; untick
*Same lines as one* to see each. It needs a user with administrator rights. Without them, the log stays empty and Home does
not count its errors.

**What looks wrong in the program**, on the overview of Config, lists what `loxli config lint` finds: logic that gets signals but switches
nothing, a blind whose motor nothing moves, references to what is gone, inputs nobody uses, a name twice in a room.
Home names only the first kinds, the ones worth a look; the rest are small and stay there.

Home points out what is worth a look: the two errors in the log of the last 24 hours that came most often, batteries under 20 %, weak radio, a busy
Miniserver, a full memory, an SD card with errors, a clock that is more than a minute off, and open messages.

### Messages

These are the messages the Loxone app shows under *System status*. **Confirm** says that you have seen one: it changes
nothing in the house, and the message goes when its cause is gone. Some offer more, such as not to monitor a device any
longer. loxli asks before it does that. [`loxli messages`](../../COMMANDS.md#system-messages-loxli-messages) does the same in the terminal.

### Blocked logins

After wrong passwords the Miniserver keeps an address, and separately a user name, out for a while. **Let in** ends that
at once. The section is missing on a firmware without the firewall.

### Backups, firmware and restarts

- **Make a backup** copies the files of the Miniserver into a ZIP: the program, users, statistics and logs. The house
  keeps working. Saving waits until it is done, or until you stop it.
  - loxli keeps the ZIPs in `web/backups` of its data directory until you delete them. **Download** one to have it on
    another device too.
  - When a file cannot be read, loxli keeps the rest and says that the backup is not complete, also in its name.
  - A backup holds keys and the hashes of passwords, and it is not encrypted.
  - It is for having the files when the SD card fails. loxli puts back only the program, see
    [Back up the Miniserver](miniserver-backup.md).
- **Check for new firmware** asks Loxone. That tells Loxone the serial number and the firmware of your Miniserver, so
  loxli asks only when you click.
- **Install** has the Miniserver download and install it. The page shows how far it is. For some minutes, switches,
  automations and the app do not work, and there is no way back to the old firmware. Make a backup first.
  - A new firmware can save the program again in its own form. loxli then shows that as a
    [change from outside](#changes-from-outside).
  - Before a new main version, look for a newer loxli.
- **Restart** starts the Miniserver anew.

An update and a restart go on when you close the page. Nothing can be changed or saved until the program runs again.

## Energy

**Energy now** on Home and the Energy page show what the house uses, what the solar panels make, what goes to or comes from the grid, the
battery, and the three meters that use the most. It comes from the Energy Flow Monitor, or from meters named like PV,
grid or battery. A house without them does not show it.

**Over time** on the Energy page shows a day, 7 days or 30 days, and the arrows go back to earlier ones:

- **On top**: what the house used, and how much of it was own power (from the panels or the battery) and how much came
  from the grid. Below: what solar made, what went to the grid, and what went into and out of the battery.
- **A day** is a curve: where the power of the house came from every 15 minutes, and what solar made.
- **7 and 30 days** are a bar per day, own power against the grid. Click a bar to open that day.
- Point at the chart, or use the arrow keys, for the exact values. *Show as a table* lists them all.

The values come from the statistics of the meters on the Miniserver, so they go back as far as those do. A meter
without statistics is named below the chart: give it
[`Statistics:`](../../crates/loxone-config/docs/language.md#statistics). What the house used is worked out from the
grid, solar and battery meters. Without a grid meter it is what the house's own meter counted, and own power is not
shown.

## Activity

The Miniserver remembers about 20 events per control, and forgets them when its program restarts. `loxli web serve`
records them while it runs and keeps 30 days in `web/activity.jsonl` in the data directory. Only you can read
the file. Door access events are left out.
