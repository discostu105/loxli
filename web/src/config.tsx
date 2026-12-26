import { useMemo, useState } from 'react'
import { useLoad } from './api'
import { useAtlas } from './atlas'
import { count, things, type Draft, type Saving } from './changes'
import type { Wires } from './connection'
import { Adds, Connections, Delete } from './connections'
import { Day } from './daypic'
import { ChangedHere } from './history'
import { calledAlso } from './loxone'
import { byName, fold, kindOf, type House, type Why } from './model'
import { Moods } from './moods'
import { open as unsettled, type Outside } from './outside'
import type { BlockView } from './setting'
import { Settings } from './settings'
import { MENU } from './places'
import { stored } from './stored'
import { Program } from './system'
import { Icon, Link, Mark, Row, Section, Wait, type IconName } from './ui'
import { SwitchedBy, useWays } from './why'

// Config: the one section that changes the Miniserver's program.

export function ConfigHome({ draft, outside, saving }: { draft?: Draft; outside?: Outside; saving?: Saving }) {
  const n = count(draft) + (outside?.kept.length ?? 0)
  return (
    <>
      <div>
        <h1>Config</h1>
        <p className="m">Change what the house does. Everything else in loxli only shows the house and switches it.</p>
      </div>
      <div className={n ? 'card pad cdr open' : 'card pad cdr'}>
        <div>
          <b>{saving?.running ? saving.step : n ? `${things(n)} changed, not saved` : 'Nothing is unsaved'}</b>
          <p className="m">
            {n
              ? 'The house still runs the program as it was saved last.'
              : 'Changes collect in a draft. Nothing reaches the house until you save. A save restarts the program, and can be undone.'}
          </p>
          {unsettled(outside) && <p className="err">Something changed outside your draft. Look at it before you save.</p>}
        </div>
        {(n > 0 || unsettled(outside)) && (
          <Link to="/changes" className="btn pri sm">
            Review and save
          </Link>
        )}
      </div>
      <div className="card">
        {MENU.find((m) => m.id === 'config')!.parts!.slice(1).map(({ to, title, icon, sub }) => (
          <Row key={to} to={to} lead={<Icon name={icon} />} title={title} sub={sub} />
        ))}
      </div>
      <Program />
    </>
  )
}

/** As /api/blocks lists them. */
interface Block {
  uuid: string
  name: string
  /** What kind of block it is, in words */
  kind: string
  type: string
  group: Group
  room?: string
  /** What it is on */
  device?: string
  changed?: boolean
}

type Group = 'logic' | 'hardware' | 'place'
type Shelf = 'app' | Group

const SHELVES: [Shelf, string][] = [
  ['app', 'In the app'],
  ['logic', 'Logic blocks'],
  ['hardware', 'Devices, inputs, modes'],
  ['place', 'Rooms and categories'],
]

/** Everything that has settings, to open them. */
export function ConfigBlocks({ house, again }: { house: House; again: string }) {
  const { data, error } = useLoad<{ blocks: Block[] }>('blocks', again)
  const atlas = useAtlas()
  const [query, setQuery] = useState('')
  const [shelf, setShelf] = useState<Shelf>((stored('shelf') as Shelf) ?? 'app')
  const controls = useMemo(() => new Map(house.controls.map((c) => [c.uuid, c])), [house.controls])
  const pick = (s: Shelf) => {
    stored('shelf', s)
    setShelf(s)
  }
  const on = (b: Block): Shelf => (controls.has(b.uuid) ? 'app' : b.group)
  const words = fold(query).split(/\s+/).filter(Boolean)
  const found = (data?.blocks ?? []).filter((b) => words.every((w) => fold(`${b.name} ${b.kind} ${b.room ?? ''} ${b.device ?? ''} ${calledAlso(b.type)}`).includes(w)))
  // a device has so many inputs and outputs that they only show when somebody looks for them
  const part = (b: Block) => !words.length && atlas !== undefined && ![undefined, b.uuid].includes(atlas.deviceOf(b.uuid)?.uuid)
  const here = found.filter((b) => on(b) === shelf && !part(b)).sort((a, b) => byName(a, b) || a.kind.localeCompare(b.kind))
  const place = (b: Block) => (b.group === 'place' ? `${b.kind === 'Room' ? 'Rooms' : 'Categories'}` : (b.room ?? 'No room'))
  const groups = [...new Set(here.map(place))].sort((a, b) => Number(a === 'No room') - Number(b === 'No room') || a.localeCompare(b, undefined, { numeric: true }))
  const more = words.length ? SHELVES.map(([s, title]) => ({ s, title, n: found.filter((b) => on(b) === s).length })).filter((x) => x.s !== shelf && x.n) : []
  const icon = (b: Block): IconName => {
    const c = controls.get(b.uuid)
    return c ? kindOf(c) : b.group === 'logic' ? 'logic' : b.group === 'place' ? 'room' : 'device'
  }
  return (
    <>
      <div className="chd2">
        <div>
          <h1>Blocks</h1>
          <p className="m">What the program is made of: settings, connections, and who sees it in the app.</p>
        </div>
        <div className="acts">
          <Link to="/config/new" className="btn sm">
            <Icon name="plus" />
            New block
          </Link>
        </div>
      </div>
      <div className="lgf">
        <input id="flt" className="field" value={query} placeholder="Filter by name, room or kind" aria-label="Filter the blocks" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setQuery('')} />
      </div>
      <div className="chips" role="group" aria-label="Which blocks">
        {SHELVES.map(([s, title]) => (
          <button key={s} className={s === shelf ? 'chip on' : 'chip'} aria-pressed={s === shelf} onClick={() => pick(s)}>
            {title}
          </button>
        ))}
      </div>
      {!data && <Wait error={error} />}
      {data && !here.length && !more.length && <p className="m">Nothing matches.</p>}
      {more.length > 0 && (
        <p className="m">
          {here.length ? 'Also found: ' : 'Nothing here matches. Found: '}
          {more.map(({ s, title, n }, i) => (
            <span key={s}>
              {i > 0 && ', '}
              <button className="lk" onClick={() => pick(s)}>
                {n} in {title}
              </button>
            </span>
          ))}
        </p>
      )}
      <div className="cols">
        {groups.map((g) => (
          <Section key={g} title={g}>
            <div className="card">
              {here
                .filter((b) => place(b) === g)
                .map((b) => (
                  <Row key={b.uuid} to={`/config/${b.uuid}`} lead={<Icon name={icon(b)} />} title={b.name || b.kind} sub={b.group === 'place' ? undefined : [b.kind, b.device !== b.name && b.device].filter(Boolean).join(', ')} end={b.changed && <Mark />} />
                ))}
            </div>
          </Section>
        ))}
      </div>
    </>
  )
}

/** What can be changed about one block. */
export function BlockConfig({ house, uuid, draft, busy, fresh }: { house: House; uuid: string; draft: number; busy: boolean; fresh: number }) {
  const { data, error } = useLoad<BlockView>(`settings/${uuid}`, draft)
  const c = house.controls.find((c) => c.uuid === uuid)
  const wires = useLoad<Wires>(`connections/${uuid}`, draft)
  const why = useLoad<Why>(c ? `why/${uuid}` : null, fresh)
  const edit = useWays(draft, busy)
  const atlas = useAtlas()
  if (!data) return <Wait error={error} />
  const device = atlas?.deviceOf(uuid)
  const live = c ? `/control/${uuid}` : device ? `/device/${device.uuid}` : house.rooms.some((r) => r.uuid === uuid) ? `/room/${uuid}` : undefined
  return (
    <>
      <div>
        <h1>{data.title || data.kind}</h1>
        <p className="m sub">
          {[data.kind, data.room, device && device.uuid !== uuid && device.title].filter((x) => x && x !== data.title).join(' · ')}
          {live && (
            <>
              {' · '}
              <Link to={live} className="lk">
                {c ? 'See it live' : device ? 'Open the device' : 'Open the room'}
              </Link>
            </>
          )}
        </p>
        {data.purpose && (
          <p className="m">
            {data.purpose}{' '}
            {data.docs && (
              <a className="lk" href={data.docs} target="_blank" rel="noreferrer">
                Loxone explains it
              </a>
            )}
          </p>
        )}
        {atlas?.changed(uuid) && (
          <Link to="/changes" className="uns">
            <Mark />
            Changed, not saved yet
          </Link>
        )}
      </div>
      {c?.type === 'LightControllerV2' && <Moods light={c} online={house.online && !house.restarting} draft={draft} busy={busy} />}
      {c?.type === 'Jalousie' && <Day uuid={uuid} draft={draft} busy={busy} edit={edit} />}
      {data.type === 'Place' && <InRoom room={data.title} house={house} again={`${draft} ${busy}`} />}
      <Settings data={data} busy={busy}>
        {wires.data ? <Connections data={data} wires={wires.data} draft={draft} busy={busy} /> : wires.error && <Wait error={wires.error} />}
      </Settings>
      <div className="cols">
        {why.data?.wiring && <SwitchedBy why={why.data} uuid={uuid} house={house} edit={edit} />}
        {device?.uuid === uuid && <Parts of={uuid} parts={device.parts} />}
        {wires.data && <Adds data={data} wires={wires.data} />}
        <ChangedHere uuid={uuid} again={`${draft} ${busy}`} />
      </div>
      {wires.data && <Delete data={data} wires={wires.data} busy={busy} />}
      {edit.dialog}
    </>
  )
}

/** So many things of a room are listed on its page. */
const IN_ROOM = 12

/** What is in a room, to change it. What the app shows comes first. */
function InRoom({ room, house, again }: { room: string; house: House; again: string }) {
  const { data } = useLoad<{ blocks: Block[] }>('blocks', again)
  const [all, setAll] = useState(false)
  const atlas = useAtlas()
  const own = (data?.blocks ?? []).filter((b) => b.room === room && b.group !== 'place' && [undefined, b.uuid].includes(atlas?.deviceOf(b.uuid)?.uuid))
  if (!own.length) return null
  const app = new Set(house.controls.map((c) => c.uuid))
  const rank = (b: Block) => (app.has(b.uuid) ? 0 : b.group === 'logic' ? 1 : 2)
  const list = own.sort((a, b) => rank(a) - rank(b) || byName(a, b))
  return (
    <Section title="In this room">
      <div className="card">
        {(all || list.length <= IN_ROOM + 1 ? list : list.slice(0, IN_ROOM)).map((b) => {
          const c = house.controls.find((c) => c.uuid === b.uuid)
          const icon = c ? kindOf(c) : b.group === 'logic' ? 'logic' : 'device'
          return <Row key={b.uuid} to={`/config/${b.uuid}`} lead={<Icon name={icon} />} title={b.name || b.kind} sub={b.kind} end={b.changed && <Mark />} />
        })}
        {!all && list.length > IN_ROOM + 1 && (
          <button className="more" onClick={() => setAll(true)}>
            {list.length - IN_ROOM} more
          </button>
        )}
      </div>
    </Section>
  )
}

/** The inputs and outputs of a device. */
function Parts({ of, parts }: { of: string; parts: string[] }) {
  const { data } = useLoad<{ blocks: Block[] }>(parts.length ? 'blocks' : null, of)
  const own = data?.blocks.filter((b) => parts.includes(b.uuid)) ?? []
  if (!own.length) return null
  return (
    <Section title="Inputs and outputs">
      <div className="card">
        {own.map((b) => (
          <Row key={b.uuid} to={`/config/${b.uuid}`} lead={<Icon name="device" />} title={b.name || b.kind} sub={b.kind} end={b.changed && <Mark />} />
        ))}
      </div>
    </Section>
  )
}
