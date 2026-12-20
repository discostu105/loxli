import { useLoad } from './api'
import { useAtlas } from './atlas'
import { count, type Draft, type Saving } from './changes'
import { Day } from './daypic'
import { ChangedHere } from './history'
import { byName, kindOf, type Control, type House, type Why } from './model'
import { Moods } from './moods'
import { open as unsettled, type Outside } from './outside'
import { Settings } from './settings'
import { Program } from './system'
import { Icon, Link, Mark, Row, Section, Wait, type IconName } from './ui'
import { Places } from './views'
import { SwitchedBy, useWays } from './why'

// Config: the one section that changes the Miniserver's program.

const PARTS: [string, string, IconName, string][] = [
  ['/switches', 'Wall switches', 'switch', 'What each key does'],
  ['/automations', 'Automations', 'clock', 'What the house does by itself'],
  ['/config/controls', 'Lights and blinds', 'light', 'Moods, times and settings'],
  ['/logic', 'Logic', 'logic', 'The pages of Loxone Config'],
  ['/source', 'Source', 'code', 'The program as Lox Logic'],
  ['/changes', 'Changes', 'check', 'Your draft, the saves, and undo'],
]

/** The parts of Config, above each of their pages. */
export function ConfigTabs({ at, unsaved }: { at: string; unsaved: number }) {
  return (
    <nav className="ctabs" aria-label="Config">
      {[['/config', 'Overview'], ...PARTS].map(([to, title]) => (
        <Link key={to} to={to} current={to === at} className={to === at ? 'on' : ''}>
          {title}
          {to === '/changes' && unsaved > 0 && <em>{unsaved}</em>}
        </Link>
      ))}
    </nav>
  )
}

/** Whether the pages have settings for it. */
const hasSettings = (c: Control) => c.type === 'LightControllerV2' || c.type === 'Jalousie'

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
          <b>{saving?.running ? saving.step : n ? (n === 1 ? '1 change is not saved' : `${n} changes are not saved`) : 'Nothing is unsaved'}</b>
          <p className="m">
            {n
              ? 'The house still runs the program as it was saved last.'
              : 'Changes collect in a draft. Nothing reaches the house until you save. A save restarts the program, and can be undone.'}
          </p>
          {unsettled(outside) && <p className="err">Something changed outside loxli. Look at it before you save.</p>}
        </div>
        {(n > 0 || unsettled(outside)) && (
          <Link to="/changes" className="btn pri sm">
            Review and save
          </Link>
        )}
      </div>
      <div className="card">
        {PARTS.map(([to, title, icon, sub]) => (
          <Row key={to} to={to} lead={<Icon name={icon} />} title={title} sub={sub} />
        ))}
      </div>
      <Program />
    </>
  )
}

/** The lights and blinds, to open their settings. */
export function ConfigControls({ house }: { house: House }) {
  const atlas = useAtlas()
  const list = house.controls.filter(hasSettings).sort(byName)
  const rooms = house.rooms.filter((r) => list.some((c) => c.room === r.uuid)).sort(byName)
  const rows = (cs: Control[]) => (
    <div className="card">
      {cs.map((c) => (
        <Row key={c.uuid} to={`/config/${c.uuid}`} lead={<Icon name={kindOf(c)} />} title={c.name} sub={c.type === 'Jalousie' ? 'When it opens and closes' : 'Its moods'} end={atlas?.changed(c.uuid) && <Mark />} />
      ))}
    </div>
  )
  const homeless = list.filter((c) => !rooms.some((r) => r.uuid === c.room))
  return (
    <>
      <div>
        <h1>Lights and blinds</h1>
        <p className="m">The moods of a light, when a blind moves, and their settings. To switch one, open it in House.</p>
      </div>
      {!list.length && <p className="m">This house has no lights with moods and no blinds.</p>}
      <div className="cols">
        {rooms.map((r) => (
          <Section key={r.uuid} title={r.name}>
            {rows(list.filter((c) => c.room === r.uuid))}
          </Section>
        ))}
        {homeless.length > 0 && <Section title="No room">{rows(homeless)}</Section>}
      </div>
    </>
  )
}

/** What can be changed about one control. */
export function ControlConfig({ house, uuid, draft, busy, fresh }: { house: House; uuid: string; draft: number; busy: boolean; fresh: number }) {
  const c = house.controls.find((c) => c.uuid === uuid)
  const why = useLoad<Why>(c ? `why/${uuid}` : null, fresh)
  const edit = useWays(draft, busy)
  const changed = useAtlas()?.changed(uuid)
  if (!c) return <p className="m">This control does not exist.</p>
  const room = house.rooms.find((r) => r.uuid === c.room)
  const params = why.data?.wiring?.params ?? []
  const empty = !hasSettings(c) && why.data && !why.data.from.length && !params.length
  return (
    <>
      <div>
        <h1>{c.name}</h1>
        <p className="m sub">
          {room ? `${room.name} · ` : ''}
          <Link to={`/control/${uuid}`} className="lk">
            See it live
          </Link>
        </p>
        {changed && (
          <Link to="/changes" className="uns">
            <Mark />
            Changed, not saved yet
          </Link>
        )}
      </div>
      {c.type === 'LightControllerV2' && <Moods light={c} online={house.online && !house.restarting} draft={draft} busy={busy} />}
      {c.type === 'Jalousie' && <Day uuid={uuid} draft={draft} busy={busy} edit={edit} />}
      {hasSettings(c) && <Settings uuid={uuid} blind={c.type === 'Jalousie'} draft={draft} busy={busy} />}
      {empty && (
        <div className="card pad">
          <p>The pages have no settings for this. Ask the assistant, or change it where it is written:</p>
          <Places of={uuid} />
        </div>
      )}
      <div className="cols">
        {why.data?.wiring && <SwitchedBy why={why.data} uuid={uuid} house={house} edit={edit} />}
        {params.length > 0 && (
          <Section title="Settings in Loxone Config">
            <div className="card">
              {params.map((p) => (
                <div className="kv" key={p.key}>
                  <span className="m">{p.key}</span>
                  <span>{p.text}</span>
                </div>
              ))}
            </div>
          </Section>
        )}
        <ChangedHere uuid={uuid} again={`${draft} ${busy}`} />
      </div>
      {!why.data && <Wait error={why.error} />}
      {edit.dialog}
    </>
  )
}
