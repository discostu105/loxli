# The connector database

`connectors::builtin` is the table of block types the compiler may create, with each port's index and
direction. The two older connector databases contradict each other, so Lox Logic builds its own from
evidence in real configs. This page has the sources, the admission rules, and the evidence behind
each admitted type.

## The knowledge sources

| Source | Shape | Trust |
|---|---|---|
| **Corpus evidence** (`loxl observe`) | per type/key: connector index from the port UUID, wired-as-sink / wired-as-source / `Def=` counts | ground truth for whatever it covers |
| lox-cli `docs/schemas/connector-map.json` (195 types) | `type → {c: [order], t: {key: I/O/P}}` | good ordering info; several corrupt entries (see findings) |
| lox-sim `block_signature` (237 types, extracted via [`tools/extract-sim-signature.py`](../tools/extract-sim-signature.py)) | (inputs, outputs, params) per type | best direction coverage; some simulator-internal key names diverge from XML keys; no index order |
| Loxone TechDoc, as scraped by lox-cli into `docs/schemas/loxone-block-types-full.json` | per type: connectors with direction, unit, canvas label, range, default (`%d` patterns for numbered ports) | weakest tier: never admits or decides a direction; the only source for **units**, generated into `src/port_meta.rs` by [`tools/extract-port-meta.py`](../tools/extract-port-meta.py), cross-checked against table and corpus on every run |
| Loxone knowledge-base pages (reference `kb-block-pages`) | per type: inputs, outputs, parameters by abbreviation, with summary and description | the source of the one-line **port descriptions** in `src/port_doc.rs`, checked by [`tools/check-port-docs.py`](../tools/check-port-docs.py); never admits or decides anything |

## Reproducing the run

```sh
tools/extract-sim-signature.py ~/repos/my/lox-cli > sim-signature.json
loxl observe corpus/*.Loxone \
    --crosscheck ~/repos/my/lox-cli/docs/schemas/connector-map.json \
    --crosscheck sim-signature.json \
    --crosscheck ~/repos/my/lox-cli/docs/schemas/loxone-block-types-full.json \
    > corpus-report.json
tools/extract-port-meta.py ~/repos/my/lox-cli/docs/schemas/loxone-block-types-full.json
```

The merged evidence (no identity data — types, keys, indexes, counts only)
is committed as [`data/connectors-observed.json`](data/connectors-observed.json)
and regenerated whenever the corpus grows.

## What the first cross-check found (6 real configs, 102 types)

- **connector-map.json**: 33 types comparable; after normalizing its `P`
  (param) to input-like, 3 direction conflicts remain — two of them corrupt
  legacy entries (`InputRef`/`OutputRef` store the *key name* as the
  direction), one real disagreement (below).
- **sim-signature**: 61 types comparable, exactly 1 direction conflict.
- **`Intercom.API`**: both legacy dbs call it an output; the corpus has
  wires *into* it. The corpus wins — legacy-db bug (or a mixed-direction
  API connector; either way not trustworthy).
- **Both legacy dbs are incomplete.** e.g. `Monoflop` materializes five
  connectors in every real instance (`InputTrigger`@0, `Reset`@1,
  `Remanence`@2, `Time`@3, `Q`@4); both dbs list only three
  (`InputTrigger`, `Q`, `Time`). Loxone Config writes a `<Co>` for every
  connector, so corpus instances reveal the complete table
  including index order — which no legacy db has at all.
- **`OutputAPI` is genuinely mixed** across types (20 sinks, 50 sources in
  the corpus) — it must be resolved per type, never by name.

## Admission rules for `connectors::builtin`

A type becomes mintable only if **all** hold:

1. **Complete, stable shape**: every instance in the corpus materializes
   the same key set, with identical connector indexes, contiguous from 0.
   (≥3 instances. There is no variadic growth: Loxone Config deletes
   unknown connectors on save.)
2. **Every port's direction resolved**, in order of preference:
   - corpus wire evidence (sink→Input, source→Output, `Def`-only→Param);
   - agreement of a legacy db, with zero corpus contradiction;
   - the **inert-flag rule**: a key that is never wired and never carries
     `Def` *anywhere in the corpus* (e.g. `Remanence`: 201 occurrences over
     11 types, zero evidence in any direction) is classified `Input`. This
     is negative evidence, not a guess-by-name: wiring *into* such a port
     stays possible, wiring *from* it is refused, and one observed
     counterexample evicts the classification.
3. **No unresolved key remains.** One undetermined port keeps the whole
   type out.

A fourth path can resolve what the corpus cannot: a **save in Loxone Config**
([oracle-wine.md](oracle-wine.md)). Loxone Config deletes unknown connectors on save, so a new minimal instance surviving an
open+save proves the shape, and a compiled wire sourced from a port
surviving the save proves that port is an output.

Physical hardware types (sensors, actors, Tree, Air and extension devices) are not admitted to this
table. They carry device bindings and live in the device tree, not on pages. Devices get their own
table of verified device types, with the same rule: the corpus shows one child shape per type and a
Loxone Config save keeps a minted instance (#320). Pairing stays in Loxone Config (see
[vision.md](vision.md)).

## Block versions

Every `<C>` carries a block version, `V=`, one per document: Loxone
Config writes all objects at its release's version on save. The table
is verified for the versions in `connectors::VERIFIED_BLOCK_VERSIONS`:
175 (17.0, 17.1), 178 (17.2) and 179 (17.3). A new release's version joins the list once Loxone Config
of that release has opened and saved every builtin type, and a real rebuild. Until then compile writes
its blocks at 175 and adopt refuses blocks of that version.

**A connector a version brought** names that version in the table (`PortSpec::since`). A block has it
from that version on: compile writes it into a document of that version, adopt expects it on a block of
that version, and `connectors::builtin_at` gives the connectors of one version. Binding it in a document
of an older version is a compile error.

| Type | Connector | Since | Index | Direction | Basis |
|---|---|---|---|---|---|
| `Intercom` | `Vol` | 179 | 8 | Param | `Def="50"` in a 17.3.11.12 save and in the Miniserver's save on firmware 17.3.12.11 |
| `EFM` | `OScpwr`, `OScfppwr` | 179 | 7, 8 | Input | a save of 17.3.11.12 and 17.3.12.11 and the Miniserver's save; never wired, never given a value (inert-flag rule) |
| `EFM` | `OScfp` | 179 | 18 | Input | as above |

Loxone Config and the Miniserver add such a connector to an older block when they load it, at the index
above (the new port's UUID carries it). A compile does the same for a block the base still has in the
older shape. Where the base has the connector already, the block keeps the base's UUID for it.
`connectors::added_default` is the value they add it with (`Vol`: 50); a block that does not bind the
connector gets that value.

## Admitted types

Each table gives the ports and the evidence that admitted them.

### Gates, comparators, timers

| Type | Ports (index order) | Basis |
|---|---|---|
| `Formula` | Input1‑4 → AQ, TQ | 39 corpus instances; TQ direction from lox-sim agreement |
| `Monoflop` | InputTrigger, Reset, Remanence, Time(P), Q | 20 instances; Reset sink-evidenced; Remanence inert-flag |
| `PulseGen` | InputEnable, InputInvert, Remanence, TimeHigh(P), TimeLow(P), Q | 5 instances; InputInvert agreed by both dbs |
| `AnalogThresholdTrigger` | Input, Remanence, On(P), Off(P), PulseTime(P), Q, RisingEdge, FallingEdge | 4 instances; edge outputs from lox-sim agreement |
| `NotEqual`, `Greater`, `Less`, `LessEqual` | Input1, Input2, Q | comparator family: both dbs agree on the shape shared with live-verified `Equal` |

### Memory and push-buttons

New minimal instances survived a Loxone Config open and save (details in
[oracle-sessions.md](oracle-sessions.md)). `Memory.Q` is proven an output by a compiled wire from it that
survived the save.

| Type | Ports (index order) | Basis |
|---|---|---|
| `Memory` | Input, AQ, Q | 7 corpus instances; `Q` direction from a Loxone Config save |
| `PushButton` | InputTrigger, On, Reset, InputDisable, Remanence, Q, Qon, Qoff, OutputAPI | 5 instances; whole shape survives a save; `OutputAPI` is `Api` (see the public corpus below) |
| `PButtonT` | InputTrigger, Reset, InputDisable, Remanence, Time(P), Q, OutputAPI | 8 instances; same basis as PushButton |

Loxone Config adds visualization children (`IoData`, `Display`, `PSD`) and display attributes
(`Tp=`, `SpStates=`) to these types that the compiler never writes. That content is **owned by Loxone
Config**: rebuilds carry it verbatim from the base and adopt accepts it, so instances made in Loxone
Config adopt cleanly.

### AutoJalousie

78 corpus occurrences, 16 of them the
house's Config-17 instances with an **identical 49-key element order**.
The corpus-wide `index_conflict`s are older-generation configs plus
connectors added later by schema migration (their UUIDs, minted on the
house Miniserver, reuse index bytes — `Rdd`, `TargetPos`) — the element
order, not the UUID index byte, is the canonical order.

Directions: `EndUp`/`EndDown` corpus-sink ×70; 18 params carry `Def=` on
every instance with both legacy dbs agreeing; the 9 `Output*`/`TargetPos`
outputs agree across both legacy dbs with zero corpus contradiction; the
19 never-touched keys classify Input by the inert-flag rule.

`OutputAPI` forced a model extension: the house wires **into** it on 4
instances and **from** it on 12 (corpus: 12 sink / 36 source) — the API
connector is genuinely bidirectional. It is classified `PortDir::Api`:
valid as wire source *and* sink, never a `Def=` target. (PushButton/
PButtonT keep `OutputAPI` as Output — zero sink evidence there; one
observed counterexample flips them to Api.)

`FLG="1"` on incoming API wires (wire metadata written by the Miniserver or app) is inert stored
state: Loxone Config keeps it verbatim, never regenerates it and accepts its absence. It is carried
per (sink, source) pair like other content Loxone Config owns
([loxone-format.md](loxone-format.md); the probe is in [oracle-sessions.md](oracle-sessions.md)).

### The public corpus and `OutputAPI`

The public corpus ([`tools/fetch-corpus.py`](../tools/fetch-corpus.py), pinned in
`tools/corpus-manifest.json`) holds about 150 configs from `ControlList` Version 74 to 273: Loxone KB
sample files, LoxWiki attachments and GitHub projects. The files stay local and gitignored; most carry
no license. It covers 214 types. Its counterexamples set these `OutputAPI` directions:

- **`PushButton.OutputAPI` is `Api`**: 2 sink and 2 source wires.
- **`PButtonT.OutputAPI` is Input**: no evidence in any direction (20 occurrences) and absent from
  both legacy dbs, so the inert-flag rule applies.
- **`LightController2.OutputAPI` is `Api`**: six V161 instances in one config
  (`benjaminellmer/mc-hba`, `Loxone/HB_SS23.Loxone`) are API-linked: a wire from `OutputAPI` into the
  `AI` of an `OutputRef` titled "API Connector", plus the reverse `<In … Hidden="true"/>` into
  `OutputAPI` (the API-link shape of loxone-format.md).
- **`MeterAbsSt.OutputAPI` is `Api`**: one V172 instance (`eisber/lox-cli`,
  `UseCase-wallbox-charging-modes`) has the same API-link pair. MeterAbsUni and MeterAbsBi are `Api`
  on the same evidence.

### PulseAt and DayTimer

| Type | Ports (element order) | Basis |
|---|---|---|
| `PulseAt` | InputDisable, Remanence, Time(P), Q, OutputAPI | 16 modern instances (V254–V273, incl. the house) with an identical element order; `Q` corpus-source ×23; `Time` carries `Def=` on every instance, connector-map agrees `P` |
| `DayTimer` | InputTrigger, Reset, RtD, PulseTime(P), Remanence, Manual(P), Mode(P), AQ, Qon, Qoff, AQm, AQmt, OutputAPI | 13 modern instances; InputTrigger/Reset corpus-sink, AQ/Qon/Qoff corpus-source; AQm/AQmt both legacy dbs Output, zero contradiction; Manual/Mode/PulseTime connector-map `P`; RtD/Remanence inert-flag |

The DayTimer order is the **V259+ order**: the V259 schema migration
moved `PulseTime` from element position 6 to 3 while keeping its port
UUID (the house instance has index byte `06` at element position 3) —
which confirms that element order, not the UUID index byte, is canonical. A pre-V259 base needs the
ConfigVersion pin.

Both types keep logic from Loxone Config in element attributes and children, carried verbatim:
`Sec=`/`Typ=`/`AutP=` (PulseAt fire time and mode), the `<Entry>`
schedule children with their `N=` count, `Analog=`/`DefValue=`/`On=`/
`Off=` output behavior, `Modes=`/`UserModes=` operating-mode gating,
`Desc=`. Source writes `Sec=` as `At: HH:MM` on a block with `Typ="0"`; `Typ=` and the rest stay
carried. DayTimer schedules come from source with `schedule` claims ([language.md](language.md)).

### LightController2, Switch2Button, CentralShade, CentralLight, Code16

Over the 145-file corpus: per-instance element orders grouped into variants, directions
from the committed evidence db plus both legacy dbs. Shared result: the
house's Config-17 (V273) element order is uniform across every house
instance and canonical; corpus variants are older generations whose
divergence is pure schema migration — appended keys (`OutputAPI` on
Switch2Button, `OutOpen`/`OutClose` on CentralShade, `OutActive` on
CentralLight), one insertion (`I5`–`I8` into LightController2's V259
order), one param reorder (LightController2 pre-V259, the DayTimer
story), one swap (Switch2Button `On`/`Reset`). Every key resolved with
**zero direction conflicts** across all five types.

| Type | Keys | Basis |
|---|---|---|
| `LightController2` | 75 | The largest admitted type. 23 house instances, one identical order; 86 corpus occurrences. 17 corpus-sink inputs (`Sel1` ×47, `Brightness` ×19, `Move` ×15); 16 Def-on-every-instance params + 5 connector-map-agreed; `AQ1`–`AQ20`/`Scene`/`OutputReset`/`OutputResetAll` connector-map O (`AQ1` corpus-source ×131); `MoveOn` carries Def everywhere *plus* one sink wire — wire evidence precedes, Input still admits the Def; `OutputAPI` `Api` (see above) |
| `Switch2Button` | 9 | 49 occurrences; `InputTrigger` sink on every instance, `Q`/`Qon`/`Qoff` corpus-source ×16/×33/×15, `Time` Def everywhere, rest inert-flag |
| `CentralShade` | 18 | 11 occurrences; `EndUp`/`EndDown`/`AutoShade`/`Safety`/`Gesture` corpus-sink, classic inputs connector-map I, `OutputAPI` connector-map O, appended `OutOpen`/`OutClose` Output (wires from them survive a save; documented as outputs) |
| `CentralLight` | 24 | 9 occurrences; `Reset`/`On`/`Alarm` corpus-sink, rest connector-map I, `OutputAPI` connector-map O, appended `OutActive` Output (a wire from it survives a save) |
| `Code16` | 34 | The most stable shape in the corpus: one element order across V99–V273 (12 instances, 8 files, house included). `AI1`–`AI13` corpus-sink, `TQ1`/`AQ1`–`AQ13`/`TeQ` connector-map O mostly corpus-source, `Remanence` inert-flag |

Three kinds of content on these types are owned by Loxone Config and carried verbatim. Each name
appears on exactly one managed type:

- LightController2 instance attributes (`NameAI<n>`/`CapAI<n>` circuit
  names and capabilities, `PresM<n>` presence-mode membership, `COName`,
  `T5P`, `uuidSeqencing`/`uuidSeqenceIx`) and child subtrees
  (`<LightscenesC>` scene definitions, `<LSConfig>` scene behavior,
  `<HCL>` human-centric-lighting curve, `<SeqConf>` RGB sequences — the
  complete child inventory of all 45 corpus instances).
- `rec=` on CentralShade/CentralLight: the UUID list of controlled
  blocks, edited in the GUI's central dialog (the `Modes=` class).
- `Code=`/`Task=` on Code16, the PicoC program block. `Code` is also an attribute parameter:
  `Code: file("prog.c")` claims it from source, and an unclaimed program is carried verbatim. `Task=`
  stays with Loxone Config.

A connector with `Inv=` is owned by Loxone Config as a whole: its `<Co>` is written back verbatim
(flag, Def, wires), and the compiler refuses source wires and values on it
([decision 0020](decisions/0020-inv-connector-gui-owned.md)). Every LightController2 in
the house config has `Inv="true"` on an unwired `Remanence`, which is how Loxone Config stores the
ticked Remanenz checkbox.

The corpus also runs as a counterexample hunt:
`LOXL_CORPUS=corpus/web cargo test --release --test corpus` re-checks
every admitted classification (no Output observed as sink, no
Input/Param as source, no Def on Output/Api, no unlisted key
materialized) and re-verifies that whatever adopts rebuilds as a
semantic no-op, on every config in the corpus.

**Checked in Loxone Config:** new bare instances of all five types survive an open and save with
their exact connector sets. Loxone Config fills in the content it owns
(LightController2's default scenes, `IoData`, DayTimer's default
entries) rather than rejecting the block; central blocks are legal
with no `rec=`, Code16 with no `Code=`. Details in
[oracle-sessions.md](oracle-sessions.md).

### Timers, edges, multiplexer, flip-flop, State

These were chosen by demand: how many of lox-cli's 473 automation tasks need each type (counted, never
copied).

| Type | Keys | Basis |
|---|---|---|
| `OnPulseDelay` | 6 | 14 corpus instances, one order (V70–V172). `InputTrigger` sink ×14, `Q` source ×14; `Delay`/`Time` carry Def on every instance *and* a sink wire → Input; `Reset`/`Remanence` inert-flag |
| `OffDelay`, `OnDelay` | 5 | one shared shape, 11 + 9 instances, one order each. `InputTrigger` sink on every instance, `Q` source; `Time` Def-only → Param |
| `StairwayLS` | 10 | 30 instances (V126–V151), one order — **not** the Config-17 order: a Loxone Config save reorders it and appends `OutputAPI`; the table is the saved order. `InputTrigger`/`Reset`/`TimeHigh` sink ×30, `InputDisable` sink ×8, `Q` source ×30; `On`/`TimeWarn`/`Remanence`/`WarnTime` Def-only → Param; `OutputAPI` connector-map O, confirmed by a wire from it that survives a save |
| `EdgeDetection` | 5 | 6 instances (V172), one order. `Input` sink ×6; `RisingEdge`/`FallingEdge` source ×4; `Edge` connector-map O; `PulseTime` Def-only → Param |
| `AnalogMultiplexer2` | 5 | 67 instances in two orders: V70–V172 `Input1, Input2, InputDisable, Select, AQ` and V174 `Select, Input1, Input2, InputDisable, AQ` (6 instances, identical key set). The table takes V174; a save keeps it. `Select` sink ×67, `AQ` source ×66. Behavior (lox-cli live report, [loxone-format.md](loxone-format.md)): `Select` is 1-based — 0 gives 0, 1 `Input1`, 2 `Input2` |
| `SRFlipFlop` | 5 | 3 instances (V126/V141), exactly the admission minimum. `InputS`/`InputR` sink, `Q` source; `InputTrigger`/`Remanence` inert-flag. The eval set's "flip-flop" maps here; `RSFlipFlop` has no corpus instance and stays out |
| `State` | 11 | 251 instances in four generations; the V175 shape (7 instances) adds `I5`–`I8` to the V161+ order. `I1`–`I4` sink, `AQ`/`TQ` source; `I5`–`I8` and `OutputAPI` inert-flag Input. The status texts (`<StateTexts>`) are GUI-owned, carried verbatim |

**Checked in Loxone Config:** all eight types survive an open and save with their exact connector
sets, order and UUIDs, in a wired chain with parameters on every block
([oracle-sessions.md](oracle-sessions.md)).

### The simple-logic batch (#316)

The most frequent page blocks of the public corpus that Lox Logic could only reference: virtual status,
wiping relay, arithmetic, averaging, rounding, counters, text pulses and analog memory. Each type has one
connector order across all its corpus instances, but the corpus holds them only in pre-17 generations (V70
to V174). Oracle session 38 minted all thirteen in that order and saved them in Loxone Config 17.2; session
39 minted them in the saved order and they came back unchanged.

| Type | Ports (element order) | Basis |
|---|---|---|
| `StateV` | I, AQ | 239 instances in 22 files, one order. `I` sink ×236; `AQ` never wired, all three legacy dbs Output |
| `WipingRelay` | InputTrigger, Remanence, TimeOn, Q | 68 instances, one order. `InputTrigger` sink ×68, `Q` source ×68; `TimeOn` Def on every instance *and* sink ×2 → Input; `Remanence` inert-flag. In no legacy db |
| `Mult`, `Add`, `Sub`, `Div` | Input1, Input2, AQ | 59 + 12 + 18 + 7 instances, one shared order. Inputs sink on every instance, `AQ` source |
| `Avg` | Input, Reset, Remanence, Time(P), Max, AQ | 18 instances (V109–V145) lack `Reset`; the newest (V151) has it, and the save keeps it. `Reset` both legacy dbs Input; `Max` Def everywhere plus sink ×2; `Time` Def-only; `Remanence` inert-flag |
| `Int` | Input, Mode, AQ | 5 instances. `Mode` never wired and never `Def` → inert-flag Input |
| `UpDownCounter` | Trigger, InputDir, Reset, OnValue, OffValue, Remanence(P), StartValue, Q, AQ | 9 instances (V126, V141) in another order: **the save reorders it**, keeping every UUID. `Trigger`/`Reset`/`OnValue` sink ×9, `Q` source; `Remanence` Def-only; `InputDir`/`OffValue`/`StartValue` inert-flag; `AQ` both legacy dbs Output |
| `HourCounter` | InputEnable, Reset, InputResetAll, Unit(P), Maintenance, Q, AQ, AQl, AQr, AQs, OutputAPI | 3 instances (V137, one file). **The save appends `OutputAPI`.** `InputEnable`/`InputResetAll` sink, `Maintenance` Def plus sink, `Unit` Def-only, `Q`/`AQ`/`AQr` source, `AQl` both legacy dbs Output; `Reset` both dbs Input; `AQs` and `OutputAPI` are in no db and never wired → inert-flag Input |
| `Counter` | Trigger, Reset, Remanence, EndValue, Mode, Q, AQ | 6 instances (V99). `Trigger`/`Reset` sink, `EndValue` Def plus sink, `Q`/`AQ` source; `Remanence`/`Mode` inert-flag |
| `PulseBy` | Text, Time(P), Pulse | 15 instances (V172, V174). `Text` sink, `Pulse` source, `Time` Def-only |
| `AMemory` | Input, Trigger, Reset, Remanence, AQ | 38 instances. `Input`/`Trigger` sink ×38, `Reset` sink ×7, `AQ` source; `Remanence` inert-flag |

Content Loxone Config owns on these types, carried verbatim: `Tx=`, `NTXT=` and `linkC=` on `StateV`
(`Analog=`, `StatsType=` and the display children are carried for every type), and `WTA=` on `PulseBy`, which holds
a search pattern (corpus values such as `*10001*`). The block takes up to four patterns, and where the
others are stored is unknown, so the search patterns stay with Loxone Config.

### The everyday batch: logic, buttons, dimmer

Fourteen types a home uses that Lox Logic could only reference. The corpus holds few of them, all in block
versions before 175, so oracle session 101 decided each shape. A bare block of the type saved in Loxone
Config 17.3 came back with its complete connector list. Session 102 minted all fourteen in that order,
and they came back unchanged.

| Type | Ports (element order) | Basis |
|---|---|---|
| `Xor` | I1, I2, Q | 1 instance: `I1`/`I2` sink, `Q` source |
| `Add4` | Input1–4, AQ | 2 instances: every input sink, `AQ` source |
| `Average` | Input1–4, AQ | no instance; the legacy dbs agree |
| `Minmax` | Reset, Input1–4, AQmin, AQmax | 2 instances: `Input1`–`Input3` sink, `AQmax` source; the rest legacy dbs |
| `TimeMinmax` | Input, Reset, Remanence, AQmin, AQmax | no instance; legacy dbs, `Remanence` inert-flag |
| `OnOffDelay` | InputTrigger, Reset, Remanence, TimeOn(P), TimeOff(P), Q | 2 instances: `InputTrigger` sink, `Q` source, both times Def-only |
| `AnalogScaler` | Input, Src1(P), Dst1(P), Src2(P), Dst2(P), AQ | 11 instances: `Input` sink ×11, `AQ` source ×11, the four values Def-only |
| `AnalogStepper` | Trigger, Reset, Dir(P), Step(P), Max(P), Remanence, AQ | no instance; legacy dbs, `Remanence` inert-flag |
| `LongClick` | InputTrigger, Reset, Max, Remanence, Time, V1–4(P), Q1–4, AQ | 6 instances: `InputTrigger` sink ×6, `Reset`, `Max` and `Time` sink ×2, `Q1`–`Q4` source |
| `MultiClick` | InputTrigger, Reset, Remanence, Max(P), Time, V1–4(P), Q1–4, AQ | 6 instances: `InputTrigger` sink ×6, `Time` ×2, `Reset` ×1, `Q1`–`Q4` source |
| `Heatcurve` | Input, Outer, InputDisable, Min(P), Max(P), Transconductance(P), Translate(P), AQ, Qe | no instance; the legacy dbs agree |
| `Radio` | InputTrigger 1–8, InputTriggerP, InputTriggerM, InputSel, Reset, InputDisable, Remanence, Max(P), Mode(P), Q1–8, AQ, OutputAPI | 40 instances in 27 files: `InputSel` sink ×27, `InputTrigger 1`–`4` and `Reset` sink, `Max` Def-only ×40, `AQ` ×32 and `Q1`–`Q8` source |
| `Radio2` | as `Radio` with 16 inputs and outputs | 1 instance, plus the shape of `Radio` |
| `PushDimmer` | InputTrigger 1, InputTriggerP, InputTriggerM, Reset, InputDisable, Pos, Min(P), Max(P), Remanence, Switchtime(P), Step(P), Steptime(P), Wrap(P), NoLast(P), AQ, Q, OutputAPI | 2 instances: `Pos` sink ×2, `Reset` ×1, `AQ` source ×2, times and limits Def-only |

The names of a `Radio`'s outputs are the attributes `T1=` to `T8=`, and `T9=` names the *All off* button; on a
`Radio2` they are `T1=` to `T16=` and `T17=`. Lox Logic writes them as `Name1:` … and `OffName:`.

### The home batch: gate, windows, presence, climate, pulse meters

Eleven more types a home uses. Oracle session 101 gave their shapes, session 103 minted all eleven, and they came
back unchanged. Every direction not named in the table is one the legacy dbs agree on and Loxone's
documentation confirms; a connector no source knows is an input that carries no value (inert-flag rule).

| Type | Ports | Basis |
|---|---|---|
| `AlarmClock` | 26: 9 inputs, 8 parameters, 8 outputs, OutputAPI | 4 instances: `PrepTime` sink, `QTp` source ×4, times Def-only ×4; `VIN1`, `RtD`, `Reset`, `Remanence` inert-flag |
| `Door` | 28: 12 inputs, 9 parameters, 6 outputs, OutputAPI | 1 instance: `Trigger`, `IsOpen`, `IsClosed` sink, `OutputOpen`/`OutputClose` source; `EndOpen`, `EndClose` documented as inputs; `Remanence` inert-flag |
| `WindowsMonitor` | 17: 8 inputs, 8 outputs, OutputAPI | 3 instances: `W` sink ×2, `HI1`, `HI2` sink, `TQo` source ×2; `Remanence` inert-flag |
| `JoinWindowSensor` | W, Wt, Wl, AQ, Q | 3 instances: `W`, `Wt` sink, `AQ` source ×3 |
| `PresenceDetector` | 19: 8 inputs, 2 parameters, 8 outputs, OutputAPI | 14 instances: `InputActivate`, `InputReset`, `DeviceActivate`, `DeviceTrigger`, `ParamTOn` sink, `OutputPresence` ×11, `OutputOff`, `OutputDevOnTime`, `OutputDevActiveTime` source |
| `AcControl` | 25: 13 inputs, 5 parameters, 6 outputs, OutputAPI | 32 instances: `on`, `off`, `inTempCurr`, `inWin`, `inLoadS`, `SilentMode` sink, all outputs but `tempCurr` source |
| `Ventilation` | 30: 13 inputs, 11 parameters, 5 outputs, OutputAPI | no instance; the legacy dbs and the documentation agree |
| `PVProductionForecast` | Off, Period(P), Ppwr, Pp, Ptd, Pnd, Ready, OutputAPI | no instance; the legacy dbs and the documentation agree |
| `MeterPUni`, `MeterPBi`, `MeterPSt` | 16, 29 and 31, as the `MeterAbs…` types plus the pulse inputs and pulses per unit | no instance; the documentation and the shape of the `MeterAbs…` types agree |

The settings Lox Logic writes on them, from session 104:

| Type | Attribute | Values |
|---|---|---|
| `Door` | `CtrlType=` | *Connection Type*: 0 *Direct*, 1 *Separate Controller*. Another value shows blank |
| `AlarmClock` | `NeedsAck=` | *Acknowledgement required*: `"true"`, absent when not ticked |
| `JoinWindowSensor` | `PosW=`, `PosT=` | *Sensor position*, one field for both. `PosT="1"`: open contact at the handle side bottom, tilt contact at the handle side top. `PosT="2"`: tilt contact at the hinge side top. `PosW="1"` with it: open contact at the handle side top. Without `PosT=` the field is blank |
| `Ventilation` | `Exh=`, `ACR=` | *Extract / Supply permitted* (`"true"` or `"false"`, always written) and *Maximum Air Exchange* in m³/h |
| `PVProductionForecast` | `Pwr=` | *Max PV power* in kWp |
| `AcControl` | `SilM=`, `DefFan=`, `DefAir=` | *Silent Mode Fan Speed*, *Default Fan Speed* and *Default Airflow*: the position in the list of names, *Auto* is 1 |

Settings that stay with Loxone Config: the alarm times and the Touch Nightlight of an `AlarmClock` (`Dev=`), the
blocks a `WindowsMonitor` watches (`iObj=`), the sensors of a `PresenceDetector` (`DEVS=`), the energy costs of a
`Ventilation` (`cC="17"` is *Expensive*), the names and the default temperature of an `AcControl`, and the
statistics of the meters.

**A wire into a hidden connector is lost.** Loxone Config shows some parameters only at certain settings. A save
drops a wire into one that is hidden and keeps a value on it. On these types that holds for `PulseHigh` and
`PulseLow` of a `Door` with *Direct*, and for the five Touch Nightlight parameters of an `AlarmClock` that has none.
`loxl compile` refuses such a wire (`connectors::hidden_ports`).

### The energy and message batch: loads, status, spot prices, mail, call

Six more types, whose settings are mostly tables. Oracle session 101 gave their shapes, session 105 minted all six and
they came back unchanged. Every direction not named in the table is one the legacy dbs agree on and Loxone's
documentation confirms.

| Type | Ports | Basis |
|---|---|---|
| `StatusMonitor` | Stat, 12 outputs, API | 2 instances: `Stat` sink ×2 |
| `LoadShed` | 37: 16 inputs, 3 parameters, 17 outputs, OutputAPI | 3 instances: `cP` ×3, `EV` ×2, `Sl1`–`Sl3` sink, `AQl1`–`AQl3` source. `aPPeak` from block version 179 on |
| `EnergyManager2` | 37: 19 inputs, 3 parameters, 14 outputs, API | 3 instances: `Gpwr`, `Ppwr` ×3, `IL1`–`IL3` sink, `OL1`–`OL3` source |
| `SpotOpt` | 43: 26 inputs, 6 parameters, 10 outputs, OutputAPI | 8 instances: `Tr` ×6, `Var1`, `Var2` sink, `Act`, `Uc`, `Min`, `Avg`, `Low`, `vLow` source |
| `MailGen` | Trigger, I1–I8, UserID, Td, Tu, OutputAPI | no instance; the legacy dbs and the documentation agree |
| `CallGen` | as `MailGen`, plus the keys Q0–Q9 | no instance; the legacy dbs and the documentation agree |

Three of them keep a table in child elements, one per terminal (`src/rows.rs`). The order of the elements is the
order of the table, which is the priority: the first load of an energy manager is served first, the first load of a load
manager is shed first, and the first state of a status monitor wins. The index names the terminal, counted from 0.

| Type | Row | Attributes |
|---|---|---|
| `StatusMonitor` | 11 `<State>` | `Id=`, `Na=` name, `OIdx=` terminal, `Val=` value, `Cl=` color (`141,255,112` when new) |
| `LoadShed` | 12 `<Load>` | `ioIdx=` terminal (absent on the first), `nm=` name, `pwr=` kW (always written), `minP=` kW, `maxOff=` and `minOn=` s, `an="true"` for an analog load, `anc="true"` when *Type* was set by hand |
| `EnergyManager2` | 12 `<Load>` | `Id=`, `Na=` name, `Ncu="true"` when it was set by hand, `An=`/`Anc=` the same for *Type*, `OIdx=` terminal, `MDay=` and `MinRt=` s, `SwPwr=` and `MaxPwr=` kW, `RT=` preparation time in s (60 when new), `tpR=` |

- A number that is 0 is left out, except `pwr=` and `Val=`.
- Without the mark for *set by hand* Loxone Config fills the cell from the connected object. Such a cell is not a
  setting: decompile leaves it out.
- `tpR=` is *Min run-time until*: 0 sunset, 1 dusk, 2 sunrise, 3 dawn, 4 to 27 for 01:00 to 24:00.

The other settings, from the pane of each type:

| Type | Attribute | Values |
|---|---|---|
| `LoadShed` | `opMode=` | *Working mode*: 0 overload protection, 1 peak load manager, 2 both |
| `LoadShed` | `pmI=`, `pmLd=` | *Averaging interval* in ms, 900000 when a peak mode is chosen, and *Load shedding delay* in % |
| `SpotOpt` | `Mod=`, `EpxM=`, `Int=` | prices relative to now (0), absolute (1) or from the spot market (2); the market area (`AT`); 0 for 60 min, 2 for 15 min |
| `SpotOpt` | `Fm=`, `Un=` | the formula on the price, `I1` when new, and the unit |
| `MailGen` | `Rcp=`, `Sbj=`, `Msg=` | recipients, subject, message |
| `CallGen` | `Tel=`, `Msg=`, `Lng=` | phone number, message, and the language: absent for the standard one, 1 German, 3 English, 4 Czech, 5 Spanish, 6 French, 7 Dutch, 8 Swedish, 9 Danish, 10 Norwegian, 11 Finnish, 12 Portuguese, 13 Hungarian, 14 Italian, 15 Turkish, 16 Polish, 17 Russian, 18 Ukrainian |

Settings that stay with Loxone Config: the mail server of a `MailGen` (`Mlr=`), the icons of an energy manager's loads,
the objects a `StatusMonitor` sums up (`Objects=`), and the time a `SpotOpt` fetches the prices at (`Sec=`).

### The control and value batch: limits, controllers, bits, switches, texts

Twenty-seven small types from the *Function Blocks* menu. The corpus holds eleven of them. A bare block saved in Loxone
Config 17.3 gave each shape. Then oracle session 106 wired every input, parameter and output of every type, and the
save kept all wires: Loxone Config drops a wire into an output, so this proves each direction.

| Type | Ports (element order) | In the corpus |
|---|---|---|
| `AMinmax` | Input, Min(P), Max(P), AQ | 2: `Input`, `Min`, `Max` sink, `AQ` source |
| `AnalogMultiplexer` | Select(P), Input1–4, InputDisable, AQ | 7: `Select` ×7, `Input1`, `Input2` ×5, `AQ` ×7 |
| `AnalogComparator` | Input1, Input2, On(P), Off(P), Q | 2: both inputs, `Q` |
| `AnalogDiffTrigger` | Input, Remanence, On(P), Delta(P), Q, Qon, Qoff | – |
| `AnalogWatchdog` | Input, InputDisable, Remanence, Threshold(P), Threshold2(P), Q | – |
| `PWM` | Input, InputEnable, PT(P), Q | – |
| `Validator` | inval, enable, mintime(P), minval(P), maxval(P), delay(P), outval, error | – |
| `PushButton2` | InputTriggerOn, InputTriggerOff, Reset, InputDisable, Remanence, Q, OutputAPI | 1: both triggers, `Q` |
| `PushButtonSel` | InputTrigger, InputPos, Reset, InputDisable, Min(P), Max(P), Step(P), Remanence, Repeat(P), Def(P), AQ, OutputAPI | – |
| `PushButton2Sel` | InputTrigger 1, InputTrigger 2, then as `PushButtonSel` | – |
| `StepSel` | InputTrigger 1–16, InputTriggerP, InputTriggerM, InputSel, Reset, InputDisable, Remanence, Max(P), Mode(P), Q1–16, AQ, OutputAPI | 3: `InputSel` ×2, `InputTrigger 2`, `Reset`, `AQ` ×2 |
| `MultiFuncSW` | InputTrigger, On, Reset, InputDisable, TimeHigh(P), TimeWarn(P), Remanence, TimeTrigger(P), WarnTime(P), Q, OutputAPI | 2: `InputTrigger`, `TimeHigh`, `Q` ×2 |
| `PI` | Input, InputAuto, InputReset, Target(P), P(P), I(P), Remanence, SampleTime(P), Trigger(P), MV(P), Min(P), Max(P), AQ | – |
| `PID` | as `PI`, with D(P) after `I` | – |
| `Ramp` | InputEnable, InputSelect, InputStop, Remanence, StartValue(P), Rate(P), Level1(P), Level2(P), AQ | – |
| `DewPoint` | Temp, Humid, Baro, Off(P), DewP | – |
| `BinDecoder` | Input, Q1–32 | 1: `Input`, `Q1`, `Q2` |
| `BinEncoder` | Input1–32, Value | – |
| `Shift` | Trigger, InputData, InputDir, Bit(P), Q | – |
| `Sequencer` | InputTrigger, InputPos, Reset, InputDisable, Remanence, Max(P), Def(P), Q1–8, AQ | 8: `InputTrigger`, `Reset` ×8, `InputPos` ×3, every output |
| `FlipFlop` | InputS, InputR, Remanence, Q | – |
| `RSFlipFlop` | InputS, InputTrigger, InputR, Remanence, Q | – |
| `Mod` | Input1(P), Input2(P), AQ, AQ2 | – |
| `RandomGen` | InputEnable, Remanence, TimeOn(P), TimeOff(P), Q | – |
| `Rand` | Input, InputEnable, Minimum(P), Maximum(P), Factor(P), AQ | – |
| `RetOnDelay` | InputTrigger, Reset, Remanence, Time(P), Q | – |
| `TextGenerator` | Trigger, I1–8, UserID, Td(P), Tu(P), TQ, TQ1–4, OutputAPI | 3: `Trigger` ×3, `I1` ×2, `TQ` ×3 |

- A key can say the opposite of what the port does. *Display connections* on the block names each one:
  `InputEnable` is *Off / Lock* on `PWM` and `Ramp`, *Enable* on `RandomGen`, and *Disable periphery control* on `Rand`.
- `TextGenerator` keeps its texts in `Text=`, `Text2=` to `Text5=`. They belong to the outputs `Txt`, `Txt1` to `Txt4`.
  Lox Logic names them after the output: `Text:`, `Text1:` to `Text4:`.
- `StepSel` names its outputs like a `Radio2`: `T1=` to `T16=`, and `T17=` for *all off*.
- A save writes `Fix="false"` on a `Ramp`. No pane shows it, so it is carried.
- Not included: `2Point` and `3Point`, because a type name in Lox Logic cannot start with a digit, and
  `SequenceController`, whose sequences are tables of their own.

### The house batch: windows, charging, ventilation, heating, alarms, central blocks

Seventeen types. The corpus holds eight of them, most with few wires. A bare block saved in Loxone Config 17.3 gave
each shape. Then oracle session 107 wired every input, parameter and output of every type, and the save kept all
wires, which proves each direction.

| Type | In the app | Ports | In the corpus |
|---|---|---|---|
| `RoofWindow` | Window | 24: 12 inputs, 5 parameters, 6 outputs, OutputAPI | – |
| `Wallbox` | Wallbox | 62: 32 inputs, 3 parameters, 26 outputs, OutputAPI | 2: `allow`, `prio`, `user` sink, 6 outputs source |
| `WBEM` | Wallbox Manager | 9 | 1: `Pmax`, `Peco` sink, `Cp` source |
| `ToiletFan` | Toilet Ventilation Controller | 10 | 2: `Trigger`, `Move` sink, both outputs source |
| `MailBox` | Mail and Parcel Box | 13 | – |
| `Ping` | Ping | 5 | 5: `Online` source |
| `AlarmChain` | Alarm Chain | 26 | 2: `Alarm`, `Text1`, `Confirm` sink, `Level1–4`, `OutEmgService` source |
| `EdgeWipingRelay` | Edge-Triggered Wiping Relay | 7 | – |
| `Leaf` | Leaf Ventilation | 30 | – |
| `Wind` | Wind Gauge | 8 | – |
| `Heatmixer` | Mixing Valve Controller | 19 | 3: `Input`, `Temp`, `Time`, `Sample` sink, `AQ`, `Q1`, `Q2` source |
| `Heatmixer2` | Flow Temperature Calculator | 23 | 1, not wired |
| `CentralAlarm` | Burglar Alarm Central | 11 | – |
| `CentralGate` | Garage / Gate Central | 10 | – |
| `CentralPresence` | Presence Central | 8 | – |
| `CentralRoofwindow` | Window Central | 12 | – |
| `HvacAC` | AC Central Controller | 11 | 1, not wired |

`loxl types <Type>` lists the ports of each in element order.

Settings, from the pane of each type:

| Type | Attribute | In the app |
|---|---|---|
| `Wallbox` | `P1=`, `P2=` | *Minimum* and *Maximum charging power* in kW |
| `Wallbox` | `PwrN=`, `Un1=`, `Un2=` | name and unit of the power, unit of the energy |
| `Leaf` | `Exh=` | *Extract / Supply permitted*, written either way |
| `Ping` | `Addr=`, `WaitAfterRestart=` | address, start delay in seconds |
| `AlarmChain` | `AT=`, `EST=` | the alarm text and the text for the emergency service |
| `Heatmixer2` | `Cool=` | *Controller type*: absent for cooling, 1 heating, 2 inherited from the heating controller in `HVAC=` |

- `HvacAC` swaps its limits: the key `TempLimitC` is *Temperature Limit Heating* and `TempLimitH` the one for cooling.
- `Wallbox` has three inputs that no list in Loxone Config shows: `ocppAuth`, `sessStop` and `rebootDev`. The save
  keeps their wires. They have no description.
- Members (`rec=`) in Lox Logic: `Alarm` for a `CentralAlarm`, `Door` for a `CentralGate`, `PresenceDetector` for a
  `CentralPresence`, `RoofWindow` for a `CentralRoofwindow`. An `HvacAC` has no list: each `AcControl` names it.
- These need Loxone Config to be complete: a device for `Leaf` and `MailBox`, the fuses of a `WBEM` (`<root>`), the
  charging modes of a `Wallbox` (`<Modes>`), and the heating controller of a `Heatmixer2` (`HVAC=`). Lox Logic keeps
  them.
- The window type of a `RoofWindow` is no setting, because Loxone Config 17.3 loses it
  ([loxone-format.md](loxone-format.md)).

### VirtualIn

`Q`, `Qm` — both Output. 175 corpus instances from Config 3.x to 17;
the 113 that carry connectors all have exactly `[Q, Qm]` in that order,
and both are wire sources wherever wired. VirtualIn is the first
admitted type that is not a page block: a minted one goes into the
`VirtualInCaption` folder (`connectors::container_type`), with its
input-dialog attributes carried per type (`connectors::carried_attrs`)
and `Analog`/`MinVal`/`MaxVal`/`DefVal` as attribute parameters.
Checked in Loxone Config (digital and analog, wired to page blocks): connectors, UUIDs and wires come
back identical.

### Alarms, irrigation, room controller, energy, meters, access

Alarm, SmokeAlarm, Irrigation, HeatIRoomController2, EFM, MeterDig,
MeterAbsUni, MeterAbsBi, MeterAbsSt, NfcCodeTouch, Intercom,
TpfController. Each connector's direction comes from the corpus where a
wire proves it; otherwise from the legacy map, provided no corpus wire
contradicts it; an input never wired and never given a `Def` stays
Input. A save in Loxone Config does not count as evidence here, since 17.2.8 keeps a wire drawn the wrong
way. The internals the
GUI writes (zones, timers, `statGrp`, meter attributes such as `PwrN`,
`StatsType`) are carried per type, not modelled. NfcCodeTouch, Intercom
and TpfController are adopt-only: Loxone Config creates them when it
pairs the device.

### Virtual and Modbus devices

The devices (VirtualHttpIn, VirtualUdpIn, VirtualOut, ModbusServer)
have no connectors. ModbusDev has one, `AQ` (Input, never wired in the
corpus). The I/O: VirtualHttpInCmd and VirtualUdpInCmd `[AQ, Q]`,
VirtualTextIn `[TQ]`, ModbusASensor and ModbusSensor `[Q, Qe]`, all
Output. VirtualOutCmd and ModbusAActor `[I]`, Input. These are the
connector sets of every corpus instance that carries connectors, and
corpus wires prove the directions. The table lives in
`src/periphery.rs` together with the settings each type binds and the
folder or device it goes into. Checked in Loxone Config.

## Tree devices

`tree_kinds.rs` is the table of Tree devices a declaration can create (`kind:`,
[D102](decisions/0102-created-tree-devices.md)). The element of a Tree device holds its I/Os, so a kind
is admitted as a whole element, not port by port:

1. Every corpus instance of its `TreeType` has the same I/O: types, designations (`IName`), sub-types and
   connector keys. At least three instances.
2. Nothing in it is specific to one installation, apart from UUIDs, titles and the settings a
   declaration states.
3. A config with one created by the compiler opens and saves in Loxone Config with an empty semantic
   diff, and the created element stays byte for byte.

| Kind (`TId`) | `TreeType` | Corpus instances (configs) | I/O | Saved |
|---|---|---|---|---|
| `TouchTree` | 32771 | 14 (7) | Online, `I1`–`I5`, `AI1`–`AI3`, `Q1` | sessions 54, 55 |
| `PresenceSensorTree` | 32794 | 12 (6) | Online, `I1`–`I3`, `AI1`–`AI3`, `AQ1`, `AQ2` | sessions 54, 55 |
| `CorridorLightTree` (LED Ceiling Light RGBW) | 32774 | 7 (3) | Online, `I1`, `AI1`, `AQ1` | sessions 54, 55 |
| `ValveTree` (Valve Actuator) | 32769 | 7 (2) | Online, `AQ1`, `I1`–`I4` | sessions 54, 55 |

The table holds each element in the form a save writes, with the English default titles. The format
facts are in [loxone-format.md](loxone-format.md#tree-devices-created-offline).

Not admitted:

- LED Spot RGBW Tree (32790, 22 instances): all from one installation's two configs, and the title of
  its output follows the device's title.
- Nano 2 Relay Tree (32793, 5 instances): its `ApiActor` carries an `AiT` that differs per instance,
  and a configuration blob.
- Any kind with fewer than three corpus instances or more than one I/O shape.

## Growing the table

Add configs to the corpus (any installation helps, since one house uses few types), run the command
above again, and apply the rules. The final gate is [implementation.md's workflow](implementation.md):
compile the new entry and pass the config through Loxone Config.

## Admit a type yourself

The builtin table refuses to mint what nobody has verified. If a block
type you need is missing, this is the path — your own configs are the
corpus:

1. **Gather evidence.** Run `loxl observe your.Loxone` on every config
   you have (older downloads and backups count). Each instance of the
   type contributes: its connector key set with indexes, wire
   directions (a `<Co>` receiving an `<In>` is a sink; a wire's source
   side is an output), and `Def=`-only keys (parameters).

2. **Apply the admission rules** (above): identical, contiguous key
   sets across instances; every key's direction resolved by wires, by
   legacy-db agreement, or by the inert-flag rule; no key left
   undetermined. One unresolved key keeps the type out — that is the
   rule, not a formality: a guessed direction becomes an invented wire
   in someone's house.

3. **Add the entry** to `connectors::builtin` in `src/connectors.rs`
   (key set in index order, direction per key), mirroring an existing
   entry of the same family.

4. **Close the loop with a Loxone Config save.** Mint a minimal instance
   (`t = YourType("Oracle Probe")` on a test page of a copy of a real
   config), compile, and run
   `scripts/oracle.sh run compiled.Loxone`. Loxone Config deletes unknown connectors on save, so the block surviving
   open+save with its exact connector set is the proof. An undecided
   port direction is settled the same way: compile a wire *sourced*
   from it; survival proves output.

5. **PR both**: the table entry and a sentence of evidence (instance
   count, which rule resolved each contested key, save result). The
   evidence sentence is what makes the next person trust the entry.

Physical hardware types go to the device type table instead (see the admission rules).
