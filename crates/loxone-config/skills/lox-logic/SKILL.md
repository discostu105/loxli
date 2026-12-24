---
name: lox-logic
description: Author and change Loxone Miniserver logic as source code with the Lox Logic toolchain — .loxl modules compiled against a base .Loxone config with a UUID-pinning lockfile. Use when asked to add, change, review or explain automations (blocks, wires, parameters, schedules, Automatic Designer rules, light moods, virtual inputs) in a Loxone config, or to work in a directory with a lox.toml.
---

# Loxone logic with Lox Logic

The `.Loxone` file is a build artifact. You write `.loxl` modules, and `loxli logic compile` turns them into
a new config against the current one. The lockfile pins every UUID the compiler created.

Read the full guide before writing a module: `crates/loxone-config/docs/agents.md` in the loxli
repository (https://github.com/discostu105/loxli/blob/main/crates/loxone-config/docs/agents.md). It has
the writing tips and the error table. The language spec is `crates/loxone-config/docs/language.md`.

## Never

- Edit a `.Loxone` file, or a `*.lock.json` beyond its documented operations. Both corrupt identity in
  ways Loxone Config will not report.
- Upload to a Miniserver. Compiling produces a file; pushing it is the human's step.
- Invent block types or port names. `loxli logic types` lists the types the compiler can create
  (`loxli logic types --search delay`), `loxli logic types <Type>` their ports. An extern's ports are whatever
  the base config has; the error lists them.
- Commit a real config. `loxli logic scan <file|dir>` exits 1 when one carries personal data.
- Guess past `NoMatch` / `AmbiguousMatch`. Ask which object is meant.

## The loop

```sh
loxli logic decompile current.Loxone                   # what exists, by page (read-only view)
loxli logic templates                                  # ready-made, tested templates
loxli logic types Monoflop                             # a type's ports before using it
$EDITOR pages/<page>.loxl                              # declare blocks, wires, parameters
loxli logic check --json pages/                        # types, ports, directions; no base needed
loxli logic lint                                       # advisory findings by kind; --fix writes unit suffixes
loxli logic compile                                    # in a project; else --base --module --lock --out
loxli logic diff --summary current.Loxone out.Loxone   # show this to the human
loxli logic test                                       # the module's `test … end` blocks, simulated
loxli logic test --filter <name> --trace               # a failing test cycle by cycle
```

`loxli logic diff --summary` names every added block, changed parameter and wire by title and port. Its
first line is a commit subject. Show it before anyone pushes.

## A module

```text
extern sonne = VirtualIn(iname: "VI3")            # existing object: reference it
party = VirtualIn("Partymodus")                    # new app switch (Virtual Inputs folder)
warm = GreaterEqual("Warm", In1: sonne.Q, In2: 28)
licht = warm.Q and party.Q                         # named signal: an And named licht
extern jal = AutoJalousie(title: "Beschattung Süd")
jal.AutoShade <- licht.Q                           # wire onto an extern

test "warm und Party"
    sonne.Q = 30
    party.Q = on
    tick 5min
    expect licht.Q == on
end
```

- A managed block's argument list is its whole input side: `Port: x.Q` wires, anything else sets the
  parameter.
- `name = <expression>` (`and`/`or`/`not`, comparisons, `+ - * /`) is a named signal. Its top block
  is `name` (`name.Q`; arithmetic is a Formula, `name.AQ`). Reference it in tests instead of an inline
  expression's synthetic slug. Deleting it needs `removed name`. `name = a.Q` alone is refused.
  `name.title = "…"` on the next line labels its top block (default: the expression text).
- A template instance is named by itself: `flur.Q` is its primary block (the only block, or the one
  `template t(…) -> <block>` names), `flur.taster.Q` any other block. Never write the lock key
  `flur_taster`. A set goes in by a set parameter: `template raum(stimmungen: moods = standard)`.
- `defaults <Type>(Port: value, …)` gives every managed block of the type the values it does not bind
  itself. Values only, one per type. Look for it at the top of a file before repeating a value.
- Tiles, schedules, light moods, access rights, notification recipients and permissions are named sets:
  `access bewohner … end` declares one, `tuer.access = bewohner` claims it for one block, and many
  blocks may claim one set. A set owns what it lists: users missing from an `access` set lose access,
  recipients missing from a `recipients` set get no message, users missing from a `permissions` set lose their
  right on the block, room or category.
- Write time values with their unit (`Delay: 3h`, `Time: 500ms`). `loxli logic lint` names bare ones
  (`unit-suffix`), and `loxli logic lint --fix` writes the units without changing the compiled config.
- A new block gets Loxone Config's defaults on the ports you leave out (`loxli logic types <Type>`). An
  existing block has 0 there: `loxli logic lint` reports it (`implicit-zero`), `--fix` writes `Port: 0`.
- Deleting a block needs `removed <slug>`; renaming a slug needs `loxli logic rename` or
  `moved <old> -> <new>`. Without them the compile refuses, on purpose.
  An empty page goes with `removed page "<Title>"`.
- To take over logic drawn in Loxone Config, use `loxli logic adopt`, then check with
  `loxli logic diff --exit-code` that nothing changed. The decompile view is for reading and does not compile.

## When the compiler refuses

Read the message: it names the line, the object and usually the fix. The "Errors and remedies" table
in `docs/agents.md` maps each refusal to its remedy. Never work around a refusal by editing XML.
