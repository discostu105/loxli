import { useAtlas } from './atlas'
import { useEffect, useState } from 'react'
import { canSwitch, Operate, Quick } from './act'
import { useLoad } from './api'
import { togglePin, usePins } from './pins'
import { useHash } from './router'
import {
  alerts,
  byName,
  cause,
  closed,
  color,
  inRoom,
  isOn,
  kindOf,
  rooms,
  state,
  temperature,
  today,
  onSince,
  type Activity,
  type Control,
  type Device,
  type House,
  type Kind,
  type Why,
} from './model'
import { RoomDevices } from './devices'
import { CurveSection, RoomClimate } from './curve'
import { EnergyNow } from './energy'
import { useLint } from './system'
import { useTick } from './tick'
import { Because, Effects, SwitchedBy, Unreachable, useWays } from './why'
import { SaveEvent, useSaves } from './history'
import { timeline, type Happened } from './saves'
import { causeIcon } from './causes'
import { stored } from './stored'
import { RoomSwitches } from './switches'
import { clock, day, when } from './time'
import { BlindTile, ControlRow, Icon, Lamp, Link, Row, Section, Wait, Window, Mark } from './ui'

interface Page {
  house: House
  /** Changes with every new activity */
  fresh: number
  /** Changes with the draft */
  draft: number
  /** A save is running */
  busy: boolean
}

// ── Activity ──────────────────────────────────────────────────────────────────

function Events({ list, house, named }: { list: (Activity | Happened)[]; house: House; named: boolean }) {
  return (
    <div className="card">
      {list.map((h) => {
        if ('save' in h) return <SaveEvent key={h.save.commit} save={h.save} />
        const a = 'event' in h ? h.event : h
        const c = house.controls.find((c) => c.uuid === a.control)
        const what = [a.what, ...(a.impacts ?? [])].join('. ')
        return (
          <Row
            key={`${a.control} ${a.ts} ${a.what} ${a.trigger}`}
            className="ev"
            to={c ? `/control/${c.uuid}#why-${a.ts}` : undefined}
            lead={<Icon name={causeIcon(a)} />}
            title={named ? (c?.name ?? 'Removed control') : what}
            sub={named ? `${what}. ${cause(a)}` : cause(a)}
            end={<span className="m tn">{clock(a.ts)}</span>}
          />
        )
      })}
    </div>
  )
}

/** As many events as the server sends at once. */
const EVENTS = 300

// outside of the page: it scrolls once, when the room is chosen
const inView = (el: HTMLElement | null) => el?.scrollIntoView({ block: 'nearest', inline: 'center' })

export function ActivityPage({ house, fresh, draft, busy, room }: Page & { room?: string }) {
  const { data: events, error } = useLoad<Activity[]>(`activity?limit=${EVENTS}${room ? `&room=${encodeURIComponent(room)}` : ''}`, fresh)
  const saves = useSaves('', `${draft} ${busy}`).data
  const here = room ? new Set(house.controls.filter((c) => c.room === room).map((c) => c.uuid)) : undefined
  const data = events && timeline(events, saves ?? [], Date.now() / 1000, events.length >= EVENTS, here)
  const days = [...new Set((data ?? []).map((a) => day(a.ts)))]
  const withHistory = new Set(house.controls.filter((c) => c.history).map((c) => c.room))
  return (
    <>
      <div>
        <h1>Activity</h1>
        <p className="m">What switched, why, and what you saved</p>
      </div>
      <div className="chips">
        <Link to="/activity" className={`chip ${room ? '' : 'on'}`}>
          Everything
        </Link>
        {rooms(house)
          .filter((r) => withHistory.has(r.uuid))
          .map((r) => (
            <span key={r.uuid} ref={r.uuid === room ? inView : undefined}>
              <Link to={`/activity/${r.uuid}`} className={`chip ${r.uuid === room ? 'on' : ''}`}>
                {r.name}
              </Link>
            </span>
          ))}
      </div>
      {!data ? (
        <Wait error={error} />
      ) : data.length ? (
        days.map((d) => (
          <Section key={d} title={d}>
            <Events list={data.filter((a) => day(a.ts) === d)} house={house} named />
          </Section>
        ))
      ) : (
        <p className="m">Nothing yet. loxli records from the moment it runs.</p>
      )}
    </>
  )
}

// ── Home ──────────────────────────────────────────────────────────────────────

function lights(house: House, room: string): string {
  const all = inRoom(house, room).filter((c) => kindOf(c) === 'light')
  const on = all.filter((c) => isOn(c, house.values)).length
  if (!all.length) return ''
  return on ? `${on} light${on > 1 ? 's' : ''} on` : 'Lights off'
}

/** What the Miniserver says is worth a look. */
interface Attention {
  /** What the open messages of the Miniserver say */
  messages?: string[]
  errors: number
  /** What the errors say, most often first */
  errorGroups: { text: string; count: number }[]
  batteries: string[]
  weak: string[]
  cpu: number | null
  heap: number | null
  sdError: boolean
  clock: number | null
  program: string | null
}

function looks(a: Attention | undefined): { to: string; title: string; sub?: string }[] {
  if (!a) return []
  const list = (names: string[]) => names.slice(0, 3).join(', ') + (names.length > 3 ? ` and ${names.length - 3} more` : '')
  const out: { to: string; title: string; sub?: string }[] = []
  const open = a.messages ?? []
  if (open.length) out.push({ to: '/system#messages', title: open.length === 1 ? 'The Miniserver has a message' : `The Miniserver has ${open.length} messages`, sub: list(open) })
  if (a.program) out.push({ to: '/system#firmware', title: `The program does not run: ${a.program}` })
  for (const g of a.errorGroups) out.push({ to: '/system#log', title: g.count === 1 ? 'An error in the log since yesterday' : `The same error ${g.count} times since yesterday`, sub: g.text })
  if (a.batteries.length) out.push({ to: '/system', title: a.batteries.length === 1 ? '1 battery is low' : `${a.batteries.length} batteries are low`, sub: list(a.batteries) })
  if (a.weak.length) out.push({ to: '/system', title: a.weak.length === 1 ? '1 device has a weak radio signal' : `${a.weak.length} devices have a weak radio signal`, sub: list(a.weak) })
  if (a.cpu) out.push({ to: '/system#firmware', title: `The Miniserver is busy: CPU ${Math.round(a.cpu)}%` })
  if (a.heap) out.push({ to: '/system#firmware', title: `The Miniserver's memory is ${Math.round(a.heap)}% full` })
  if (a.sdError) out.push({ to: '/system#firmware', title: 'The SD card reports errors' })
  if (a.clock) out.push({ to: '/system#firmware', title: `The Miniserver's clock is ${Math.abs(Math.round(a.clock))} s ${a.clock > 0 ? 'ahead' : 'behind'}` })
  return out
}

/** Questions to ask the assistant, with names of this house. */
function examples(house: House): string[] {
  const light = house.controls.find((c) => kindOf(c) === 'light' && c.history)
  const warm = rooms(house).find((r) => temperature(house, r.uuid))
  return [
    light && `Why did ${light.name} go on last?`,
    'What uses the most power right now?',
    warm && `How warm was ${warm.name} last night?`,
    'Is something wrong with the Miniserver?',
  ].filter((x): x is string => !!x)
}

const SHOW_LOOK = 3

/** What needs somebody. It keeps the room of the last time until all answers are there,
 * so that nothing moves under a finger. */
function Look({ house }: { house: House }) {
  const [all, setAll] = useState(false)
  const devices = useLoad<Device[]>('devices')
  const attention = useLoad<Attention>('attention', useTick(120_000))
  const lint = useLint()
  const bad = devices.data?.filter((d) => d.status !== 'ok') ?? []
  const wrong = lint.data?.filter((f) => f.severity === 'warn') ?? []
  const some = (names: string[]) => names.slice(0, 3).join(', ')
  const name = (room?: string) => house.rooms.find((r) => r.uuid === room)?.name
  const list: { to: string; title: string; sub?: string }[] = [
    ...alerts(house).map((a) => ({ to: `/control/${a.control}`, title: a.title, sub: name(a.room) })),
    ...(bad.length ? [{ to: '/devices', title: bad.length === 1 ? '1 device has a problem' : `${bad.length} devices have problems`, sub: some(bad.map((d) => d.name)) }] : []),
    ...looks(attention.data),
    ...(wrong.length ? [{ to: '/config', title: wrong.length === 1 ? '1 thing in the program looks wrong' : `${wrong.length} things in the program look wrong`, sub: some(wrong.map((f) => f.title)) }] : []),
  ]
  const ready = [devices, attention, lint].every((l) => l.data !== undefined || l.error)
  const rows = Math.min(list.length, SHOW_LOOK + 1)
  useEffect(() => {
    if (ready) stored('look', String(rows))
  }, [ready, rows])
  const kept = ready ? 0 : Math.max(1, Number(stored('look') ?? 1)) - rows
  return (
    <Section title="Worth a look">
      <div className="card look">
        {(all ? list : list.slice(0, SHOW_LOOK)).map((l) => (
          <Row key={l.title + l.sub} to={l.to} lead={<Icon name="look" />} title={l.title} sub={l.sub} />
        ))}
        {list.length > SHOW_LOOK && (
          <button className="more" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? 'Fewer' : `${list.length - SHOW_LOOK} more`}
          </button>
        )}
        {kept > 0 && (
          <p className="m keep" style={{ '--n': kept } as React.CSSProperties}>
            Checking the devices and the Miniserver…
          </p>
        )}
        {ready && !list.length && <Row className="fine" lead={<Icon name="check" />} title="Everything is fine" sub="The devices, the Miniserver and the program" />}
      </div>
    </Section>
  )
}

export function Home({ house, fresh, ask }: Page & { ask?: (text: string) => void }) {
  const atlas = useAtlas()
  const name = new Map(house.rooms.map((r) => [r.uuid, r.name]))
  const day = today(house)
  const pinned = usePins()
    .map((p) => house.controls.find((c) => c.uuid === p))
    .filter((c): c is Control => !!c)
  const lately = useLoad<Activity[]>('activity?limit=5', fresh).data
  return (
    <>
      <div>
        {/* the name every Miniserver has at first says nothing */}
        <h1>{!house.name || house.name === 'Loxone Miniserver' ? 'Home' : house.name}</h1>
        {day.mode && (
          <p className="m">
            Operating mode{' '}
            <Link to="/automations#modes" className="lk2" title="When which operating mode is on">
              {day.mode}
            </Link>
            {[day.sunrise && `sunrise ${day.sunrise}`, day.sunset && `sunset ${day.sunset}`].map((t) => t && ` · ${t}`)}
          </p>
        )}
      </div>
      <Look house={house} />
      {ask && (
        <Section title="Ask">
          <div className="chips asks">
            {examples(house).map((q) => (
              <button key={q} className="chip" onClick={() => ask(q)}>
                {q}
              </button>
            ))}
          </div>
        </Section>
      )}
      {pinned.length > 0 && (
        <Section title="Pinned">
          <div className="pins">
            {pinned.map((c) => (
              <div key={c.uuid} className="card pin">
                <Link to={`/control/${c.uuid}`}>
                  <b>{c.name}</b>
                  <span className="m">{name.get(c.room ?? '')}</span>
                </Link>
                <div>
                  <span className="tn">{state(c, house.values)}</span>
                  <Quick c={c} house={house} />
                </div>
              </div>
            ))}
          </div>
        </Section>
      )}
      <EnergyNow />
      <Section title="Rooms">
        <div className="rooms">
          {rooms(house).map((r) => {
            const lit = inRoom(house, r.uuid).find((c) => kindOf(c) === 'light' && isOn(c, house.values))
            return (
              <Link key={r.uuid} to={`/room/${r.uuid}`} className="card room">
                {lit && <i style={{ '--c': color(lit, house.values) } as React.CSSProperties} />}
                <b>
                  {r.name}
                  {atlas?.changedIn(r.uuid) && <Mark />}
                </b>
                <span className="m rl">
                  <span>{lights(house, r.uuid)}</span>
                  <span className="tn">{temperature(house, r.uuid)}</span>
                </span>
              </Link>
            )
          })}
        </div>
      </Section>
      {!!lately?.length && (
        <Section
          title="Just now"
          end={
            <Link to="/activity" className="lk">
              All activity
            </Link>
          }
        >
          <Events list={lately} house={house} named />
        </Section>
      )}
    </>
  )
}

// ── Room ──────────────────────────────────────────────────────────────────────

export function RoomPage({ house, fresh, draft, busy, room }: Page & { room: string }) {
  const { data } = useLoad<Activity[]>(`activity?limit=4&room=${encodeURIComponent(room)}`, fresh)
  const r = house.rooms.find((r) => r.uuid === room)
  if (!r) return <p className="m">This room does not exist.</p>
  const of = (...kinds: string[]) =>
    inRoom(house, room)
      .filter((c) => kinds.includes(kindOf(c)))
      .sort(byName)
  const group = (title: string, cs: Control[]) =>
    cs.length > 0 && (
      <Section title={title}>
        <div className="card">
          {cs.map((c) => (
            <ControlRow key={c.uuid} c={c} house={house} quick={<Quick c={c} house={house} />} />
          ))}
        </div>
      </Section>
    )
  const blinds = of('blind')
  return (
    <>
      <div className="chd2">
        <h1>{r.name}</h1>
        <div className="acts">
          <Link to={`/config/${room}`} className="btn sm tocfg">
            <Icon name="pen" />
            Change in Config
          </Link>
        </div>
      </div>
      <div className="cols">
        {group('Lights', of('light'))}
        {blinds.length > 0 && (
          <Section title="Blinds">
            <div className="card wins">
              {blinds.map((c) => (
                <BlindTile key={c.uuid} c={c} house={house} />
              ))}
            </div>
          </Section>
        )}
        <RoomSwitches room={r.name} draft={draft} busy={busy} />
        {group('Climate and sensors', of('climate', 'sensor'))}
        <RoomClimate sensors={inRoom(house, room).filter((c) => c.stats && c.type === 'InfoOnlyAnalog')} />
        {group('Switches', of('switch'))}
        {!!data?.length && (
          <Section
            title="Lately"
            end={
              <Link to={`/activity/${room}`} className="lk">
                All
              </Link>
            }
          >
            <Events list={data} house={house} named />
          </Section>
        )}
        {group('Energy', of('energy'))}
        {group('More', of('other'))}
        <RoomDevices room={room} />
      </div>
    </>
  )
}

// ── Control ───────────────────────────────────────────────────────────────────

type Lens = 'now' | 'history' | 'why'

const WORDS: Partial<Record<Kind, string>> = { light: 'Light', blind: 'Blind', climate: 'Climate', sensor: 'Sensor', switch: 'Switch', energy: 'Energy' }

/** A control, to see and to switch: now, its history, and why. Changing it is in Config. */
export function ControlPage({ house, fresh, draft, busy, uuid }: Page & { uuid: string }) {
  const c = house.controls.find((c) => c.uuid === uuid)
  const hash = useHash()
  // an older event may be asked about
  const asked = Number(/^#why-(\d+)$/.exec(hash)?.[1])
  const activity = useLoad<Activity[]>(c?.history ? `activity?limit=${asked ? 1000 : 20}&control=${encodeURIComponent(uuid)}` : null, fresh)
  const changed = useAtlas()?.changed(uuid)
  const why = useLoad<Why>(c ? `why/${uuid}` : null, fresh)
  const edit = useWays(draft, busy, `/config/${uuid}`)
  const pinned = usePins().includes(uuid)
  if (!c) return <p className="m">This control does not exist.</p>
  const lens: Lens = hash === '#history' ? 'history' : hash.startsWith('#why') ? 'why' : 'now'
  const room = house.rooms.find((r) => r.uuid === c.room)
  const kind = kindOf(c)
  const last = activity.data?.[0]
  const event = (asked && activity.data?.find((a) => a.ts === asked)) || last
  const since = (kind === 'light' || kind === 'switch') && isOn(c, house.values) && activity.data ? onSince(activity.data) : undefined
  const tab = (l: Lens, title: string) =>
    l === lens ? (
      <span className="on" aria-current="page">
        {title}
      </span>
    ) : (
      <Link to={l === 'now' ? `/control/${uuid}` : `/control/${uuid}#${l}`} replace>
        {title}
      </Link>
    )
  return (
    <>
      <div className="chd2">
        <div>
          <h1>{c.name}</h1>
          <p className="m sub">
            {WORDS[kind]}
            {WORDS[kind] && room && ' · '}
            {room && (
              <Link to={`/room/${room.uuid}`} className="lk2">
                {room.name}
              </Link>
            )}
          </p>
          {changed && (
            <Link to={`/config/${uuid}`} className="uns">
              <Mark />
              Changed in Config, not saved yet
            </Link>
          )}
        </div>
        <div className="acts">
          <Link to={`/config/${uuid}`} className="btn sm tocfg">
            <Icon name="pen" />
            Change in Config
          </Link>
          <button className="btn sm" aria-pressed={pinned} onClick={() => togglePin(uuid)}>
            <Icon name="star" />
            {pinned ? 'Pinned' : 'Pin to Home'}
          </button>
        </div>
      </div>
      <nav className="seg views lens" aria-label="View">
        {tab('now', 'Now')}
        {tab('history', 'History')}
        {tab('why', 'Why')}
      </nav>
      {lens === 'now' && (
        <>
          <div className="card nowc">
            {kind === 'light' ? <Lamp c={c} house={house} /> : kind === 'blind' ? <Window at={closed(c, house.values) ?? 0} /> : <Icon name={kind} />}
            <div>
              <b>{state(c, house.values) || 'No value'}</b>
              {since !== undefined ? <span className="m">On since {when(since)}</span> : last && <span className="m">Last event {when(last.ts)}</span>}
            </div>
            {canSwitch(c) && c.type !== 'Jalousie' && <Quick c={c} house={house} />}
          </div>
          <Operate c={c} house={house} />
          <Unreachable why={why.data} />
          {c.stats && !canSwitch(c) && <CurveSection uuid={uuid} format={c.format} />}
        </>
      )}
      {lens === 'history' && (
        <>
          {c.stats && <CurveSection uuid={uuid} format={c.format} />}
          {c.history ? (
            <Section title="Every change">
              {activity.data?.length ? <Earlier list={activity.data} house={house} /> : activity.data ? <p className="m">Nothing has happened since loxli started recording.</p> : <Wait error={activity.error} />}
            </Section>
          ) : (
            !c.stats && <p className="m">The Miniserver keeps no history and no statistics for this.</p>
          )}
        </>
      )}
      {lens === 'why' && (
        <>
          {c.history && (
            <Section title="Why?">
              {event ? (
                <>
                  <Because a={event} why={why.data} uuid={uuid} settings={c.type === 'LightControllerV2' || c.type === 'Jalousie'} edit={edit} />
                  {event !== last && (
                    <Link to={`/control/${uuid}#why`} className="lk" replace>
                      Show the last event
                    </Link>
                  )}
                </>
              ) : activity.data ? (
                <p className="m">Nothing has happened since loxli started recording.</p>
              ) : (
                <Wait error={activity.error} />
              )}
            </Section>
          )}
          <div className="cols">
            {why.data?.wiring && (
              <>
                <SwitchedBy why={why.data} uuid={uuid} house={house} edit={edit} />
                <Effects why={why.data} house={house} />
              </>
            )}
          </div>
          {why.data && !why.data.wiring && !c.history && <p className="m">The program does not say what switches this.</p>}
          {!why.data && <Wait error={why.error} />}
        </>
      )}
    </>
  )
}

function Earlier({ list, house }: { list: Activity[]; house: House }) {
  const [all, setAll] = useState(false)
  return (
    <>
      <Events list={all ? list : list.slice(0, 4)} house={house} named={false} />
      {!all && list.length > 4 && (
        <button className="lk" onClick={() => setAll(true)}>
          Show {list.length - 4} more
        </button>
      )}
    </>
  )
}
