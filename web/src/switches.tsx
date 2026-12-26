import { useEffect, useState, type CSSProperties } from 'react'
import { load, send, useLoad } from './api'
import { Dialog } from './dialog'
import { sourcePath, type Lines } from './files'
import { address, choose, commandText, differ, flexOf, full, inUse, partLines, partName, parts, pick, POINTS, reach, spoken, upper, wanted } from './keys'
import type { Chosen, Flex, Key, Panel, Part, Switches, Target, Tile } from './keys'
import { FindKey } from './pressed'
import { go, useHash } from './router'
import { Icon, Link, Mark, Section, Wait } from './ui'

interface Props {
  draft: number
  busy: boolean
}

interface Drawn {
  panel: Panel
  busy: boolean
  open: (p: Part) => void
}

/** What a part does, as far as there is room. */
function Does({ part }: { part: Part }) {
  return (
    <>
      {partLines(part).map((l, i) => (
        <span className={l === 'Nothing' ? 'm nil' : 'm'} key={i}>
          {l}
        </span>
      ))}
    </>
  )
}

/**
 * A Touch or Touch Pure as it hangs on the wall: its five touch points.
 *
 * Loxone numbers them 1 top left, 2 top right, 3 the large one in the middle,
 * 4 bottom left and 5 bottom right. Its documentation says so in three places:
 * "Switch Standard" (the middle for the light, the left ones for shading up and
 * down, the right ones for music), "Touch Pure Tree" (touch point 1 opens a
 * blind and 4 closes it, 3 is for the light) and the audio player (2 is
 * louder, 5 is quieter).
 */
function Touch({ panel, busy, open }: Drawn) {
  return (
    <div className="wall" role="group" aria-label={`${panel.name}, as it looks`}>
      <div className="tch">
        {panel.keys
          .filter((k) => k.at)
          .map((k) => (
            <button key={k.uuid} className={`zn z${k.at}`} disabled={busy} aria-label={`${upper(POINTS[k.at!])}, ${spoken({ panel, key: k })}`} onClick={() => open({ panel, key: k })}>
              <b>{k.name}</b>
              <Does part={{ panel, key: k }} />
            </button>
          ))}
      </div>
    </div>
  )
}

/** Inputs with a push button each: a rocker for every one. */
function Rockers({ panel, busy, open }: Drawn) {
  return (
    <div className="wall rks" role="group" aria-label={`${panel.name}, a push button for each input`}>
      {panel.keys.map((k) => (
        <button key={k.uuid} className="zn rk" disabled={busy} aria-label={spoken({ panel, key: k })} onClick={() => open({ panel, key: k })}>
          <i aria-hidden="true" />
          <span>
            <b>{k.name}</b>
            <Does part={{ panel, key: k }} />
          </span>
        </button>
      ))}
    </div>
  )
}

/** A Touch Pure Flex as it looks: its tiles where the program file has them, on its picture of the face. */
function Tiles({ panel, flex, busy, open }: Drawn & { flex: Flex }) {
  const tiled = parts(panel).filter((p) => p.tile)
  const pc = (n: number) => `${(100 * n) / flex.size}%`
  return (
    <div className="wall" role="group" aria-label={`${panel.name}, as it looks`}>
      <div className="flx">
        {flex.picture && <span className="pic" style={{ '--pic': `url(/api/switches/${flex.uuid}/face)` } as CSSProperties} aria-hidden="true" />}
        {tiled.map((p, i) => {
          const t = p.tile!
          const used = partLines(p)[0] !== 'Nothing'
          return (
            <button
              key={t.index}
              className={used ? 'spot on' : 'spot'}
              style={{ left: pc(t.x), top: pc(t.y), width: pc(t.w), height: pc(t.h) }}
              disabled={busy}
              aria-label={spoken(p)}
              onClick={() => open(p)}
            >
              <span className="nob">{i + 1}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
}

/** `view`: only show them. A tap leads to the switch in Config. */
export function Panels({ panels, all, busy, view }: { panels: Panel[]; all: Switches; busy: boolean; view?: boolean }) {
  const [open, setOpen] = useState<Part>()
  const pick = view ? (x: Part) => go(`/switches#${x.panel.id}`) : setOpen
  // a link may ask for a switch, a key or a tile
  const hash = useHash()
  const asked = wanted(panels, hash)
  const id = asked?.panel.id
  useEffect(() => {
    if (!asked || view) return
    document.getElementById(asked.panel.id)?.scrollIntoView({ block: 'center' })
    const part = asked.key || asked.tile
    if (part && busy) return
    if (part) setOpen(asked)
    go(location.pathname, true)
    // the part is the same as long as the link is
  }, [id, hash, busy])
  return (
    <>
      {panels.map((p) => {
        const flex = flexOf(p)
        const drawn = { panel: p, busy, open: pick }
        const every = parts(p)
        // what the drawing has no room for: every part of a panel with tiles, and the keys that have no place
        const rows = flex ? every : p.face?.kind === 'touch' ? every.filter((x) => !x.key?.at) : p.face ? [] : every
        const tiles = every.filter((x) => x.tile)
        return (
          <div className="card" key={p.id} id={p.id}>
            <div className="pn">
              <Icon name="switch" />
              <b>
                {p.name}
                {parts(p).some((x) => all.changed?.includes(address(x).slice(1))) && <Mark />}
              </b>
            </div>
            {flex && <Tiles {...drawn} flex={flex} />}
            {p.face?.kind === 'touch' && <Touch {...drawn} />}
            {p.face?.kind === 'buttons' && <Rockers {...drawn} />}
            {rows.map((x) => (
              <button key={x.key?.uuid ?? x.tile!.index} className="row ky" disabled={busy} onClick={() => pick(x)}>
                {x.tile && (
                  <span className="nob" aria-hidden="true">
                    {tiles.indexOf(x) + 1}
                  </span>
                )}
                <div>
                  <b>
                    {partName(x)}
                    {all.changed?.includes(address(x).slice(1)) && <Mark />}
                  </b>
                  <Does part={x} />
                </div>
                {!view && <Icon name="pen" />}
              </button>
            ))}
          </div>
        )
      })}
      {open && <Editor key={open.key?.uuid ?? open.tile?.index} part={open} all={all} close={() => setOpen(undefined)} />}
    </>
  )
}

/** The wall switches of the house. */
export function SwitchesPage({ draft, busy }: Props) {
  const { data, error } = useLoad<Switches>('switches', draft)
  const used = data?.panels.filter(inUse) ?? []
  const free = data?.panels.filter((p) => !inUse(p)) ?? []
  const rooms = [...new Set(used.map((p) => p.room ?? ''))]
  // a link to a switch that is folded away opens the fold
  const folded = !!wanted(free, useHash())
  return (
    <>
      <div>
        <h1>Wall switches</h1>
        <p className="m">What each key does. Tap one to change it, or press it on the wall.</p>
      </div>
      {!!data?.panels.length && <FindKey />}
      {!data && <Wait error={error} />}
      {data && !used.length && <p className="m">No wall switch is in use.</p>}
      <div className="cols">
        {rooms.map((r) => (
          <Section key={r} title={r || 'No room'}>
            <Panels panels={used.filter((p) => (p.room ?? '') === r)} all={data!} busy={busy} />
          </Section>
        ))}
      </div>
      {free.length > 0 && (
        <details className="fold" ref={(el) => void (el && folded && (el.open = true))}>
          <summary>Not in use ({free.length})</summary>
          <div className="cols">
            {free.map((p) => (
              <Section key={p.id} title={p.room ?? 'No room'}>
                <Panels panels={[p]} all={data!} busy={busy} />
              </Section>
            ))}
          </div>
        </details>
      )}
    </>
  )
}

/** The wall switches of a room. */
export function RoomSwitches({ room, draft, busy }: Props & { room: string }) {
  const { data } = useLoad<Switches>('switches', draft)
  const here = data?.panels.filter((p) => p.room === room && inUse(p)) ?? []
  if (!data || !here.length) return null
  return (
    <Section
      title="Wall switches"
      end={
        <Link to="/switches" className="lk">
          Change in Config
        </Link>
      }
    >
      <Panels panels={here} all={data} busy={busy} view />
    </Section>
  )
}

/** Open the source of an object. */
async function showSource(uuid: string): Promise<void> {
  const { place } = await load<{ place: { file: string; ranges: Lines[] } | null }>(`source/${uuid}`)
  if (!place) throw new Error('The source does not mention this.')
  go(sourcePath(place.file, place.ranges[0]))
}

interface Act {
  target: string
  action: string
  editable: boolean
  does: string
  name: string
}

/** What a tile does itself: a command for a tap and for each arrow, and the blocks it is for. */
function TileFunctions({ flex, tile, all, room, chosen, set }: { flex: Flex; tile: Tile; all: Switches; room: string | null; chosen: Chosen[]; set: (c: Chosen[]) => void }) {
  const put = (i: number, c: Chosen) => set(chosen.map((x, n) => (n === i ? c : x)))
  return (
    <div className="card">
      {tile.functions.map((f, i) => {
        const now = chosen[i]
        const command = all.commands.find((c) => c.command === now.command)
        const fit = reach(command, flex.linked)
        // what it is for is known, and cannot be picked
        const names = now.command === f.command && (flex.fixed ? fit.length !== 1 : !command?.types.length) ? f.names : []
        return (
          <div className="ctl" key={f.slot}>
            <label className="lab">
              {f.title}
              <select className="field" value={now.command ?? ''} disabled={!!flex.fixed} onChange={(e) => put(i, choose(now, e.target.value || null, all.commands, flex.linked))}>
                <option value="">Nothing</option>
                {all.commands.map((c) => (
                  <option key={c.command} value={c.command}>
                    {upper(commandText(c))}
                  </option>
                ))}
                {now.command && !command && <option value={now.command}>{now.command}</option>}
              </select>
            </label>
            {fit.length > 1 && !flex.fixed && (
              <fieldset className="for">
                <legend className="m s">For these. Without a tick, for all of them.</legend>
                {fit.map((l) => (
                  <label className="chk" key={l.uuid}>
                    <input
                      type="checkbox"
                      checked={now.to.includes(l.uuid)}
                      onChange={(e) => put(i, { ...now, to: e.target.checked ? [...now.to, l.uuid] : now.to.filter((u) => u !== l.uuid) })}
                    />
                    {full(l, room)}
                  </label>
                ))}
              </fieldset>
            )}
            {fit.length === 1 && <p className="m s">For {full(fit[0], room)}.</p>}
            {command && command.types.length > 0 && !fit.length && <p className="m s">This panel reaches nothing of that kind. The source links a block to its API connector.</p>}
            {names.length > 0 && <p className="m s">For {names.join(', ')}.</p>}
          </div>
        )
      })}
      {flex.fixed && <p className="m s none">{flex.fixed}</p>}
      {!flex.fixed && flex.shared.length > 0 && <p className="m s none">{flex.shared.join(' and ')} has the same tiles in the source, and changes too.</p>}
      {!flex.fixed && <p className="m s none">Where a tile is and what it shows change in Loxone Config, other commands in the source.</p>}
    </div>
  )
}

/** Change what a key does. */
export function KeyEditor({ panel, k, all, close }: { panel: Panel; k: Key; all: Switches; close: () => void }) {
  const part = parts(panel).find((p) => p.key?.uuid === k.uuid) ?? { panel, key: k }
  return <Editor part={part} all={all} close={close} />
}

function Editor({ part, all, close }: { part: Part; all: Switches; close: () => void }) {
  const { panel, key: k, tile } = part
  const { targets } = all
  const flex = flexOf(panel)
  const [acts, setActs] = useState<Act[]>(k?.acts.map((a) => ({ ...a, name: full(a, panel.room) })) ?? [])
  const [chosen, setChosen] = useState<Chosen[]>(tile?.functions.map(({ slot, command, to }) => ({ slot, command, to })) ?? [])
  const [adding, setAdding] = useState(false)
  const [query, setQuery] = useState('')
  const [lost, setLost] = useState('')
  const find = (uuid: string) => targets.find((t) => t.uuid === uuid)
  const set = (i: number, action: string) => setActs(acts.map((a, n) => (n === i ? { ...a, action } : a)))
  const add = (t: Target) => {
    const free = t.actions.find((a) => !acts.some((x) => x.target === t.uuid && x.action === a.id))
    if (free) setActs([...acts, { target: t.uuid, action: free.id, editable: true, does: free.does, name: full(t, panel.room) }])
    setAdding(false)
    setQuery('')
  }
  // what the panel does itself is above, with the tile
  const logic = k?.logic.filter((l) => !(l.tile && tile)) ?? []
  const done = async () => {
    const functions = tile && flex && !flex.fixed ? differ(tile, chosen) : []
    if (functions.length) await send('PUT', `switches/${flex!.uuid}/tiles/${tile!.index}`, functions)
    if (k)
      await send(
        'PUT',
        `switches/${k.uuid}`,
        acts.map(({ target, action }) => ({ target, action })),
      )
  }
  if (adding)
    return (
      <Dialog key="pick" title="What should it control?" close={() => setAdding(false)}>
        <input className="field" value={query} placeholder="Find a light or blind" aria-label="Find a light or blind" onChange={(e) => setQuery(e.target.value)} />
        <div className="card">
          {pick(targets, query, panel.room).map((t) => (
            <button type="button" className="row" key={t.uuid} onClick={() => add(t)}>
              <Icon name={t.kind === 'central' ? 'room' : t.kind} />
              <div>
                <b>{t.name}</b>
                {t.room && <span className="m">{t.room}</span>}
              </div>
              <Icon name="plus" />
            </button>
          ))}
        </div>
      </Dialog>
    )
  return (
    <Dialog title={`${panel.name}, ${partName(part)}`} close={close} done={done}>
      {tile && flex && (
        <>
          <h3 className="lab">The panel itself</h3>
          <TileFunctions flex={flex} tile={tile} all={all} room={panel.room} chosen={chosen} set={setChosen} />
          {k && <h3 className="lab">The program, when it is tapped</h3>}
        </>
      )}
      {k && (
        <div className="card">
          {acts.map((a, i) => {
            const t = find(a.target)
            const now = t?.actions.find((x) => x.id === a.action)
            return (
              <div className="ctl" key={`${a.target} ${i}`}>
                <div className="lh">
                  <Icon name={!t || t.kind === 'central' ? 'room' : t.kind} />
                  <b>{a.name}</b>
                  {a.editable && (
                    <button type="button" className="ib" aria-label={`Remove ${a.name}`} onClick={() => setActs(acts.toSpliced(i, 1))}>
                      <Icon name="close" />
                    </button>
                  )}
                </div>
                {a.editable && t ? (
                  <select className="field" value={a.action} aria-label={`What ${a.name} does`} onChange={(e) => set(i, e.target.value)}>
                    {!now && <option value={a.action}>{a.does}</option>}
                    {t.actions.map((x) => (
                      <option key={x.id} value={x.id} disabled={x.id !== a.action && acts.some((y) => y.target === a.target && y.action === x.id)}>
                        {upper(x.does)}
                      </option>
                    ))}
                  </select>
                ) : (
                  <p className="m s">{upper(a.does)}. Connected in Loxone Config or through logic, so it cannot change here.</p>
                )}
                {now?.also.map(([when, does]) => (
                  <p className="m s" key={when}>
                    {when}: {does}
                  </p>
                ))}
              </div>
            )
          })}
          {!acts.length && <p className="m none">{tile ? 'The program does nothing with this tile.' : 'This key controls nothing.'}</p>}
        </div>
      )}
      {k && (
        <button type="button" className="btn" onClick={() => setAdding(true)}>
          <Icon name="plus" />
          Add something
        </button>
      )}
      {logic.length > 0 && (
        <div className="card">
          <p className="m s none">Also goes through logic. Change this in the source.</p>
          {logic.map((l, i) => (
            <button type="button" className="row" key={i} onClick={() => showSource(l.uuid).then(close, (e: Error) => setLost(e.message))}>
              <Icon name="code" />
              <div>
                <b>{l.name}</b>
              </div>
            </button>
          ))}
        </div>
      )}
      {lost && <p className="err">{lost}</p>}
    </Dialog>
  )
}
