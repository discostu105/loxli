import { useState } from 'react'
import { send, useLoad } from './api'
import { useAtlas, type MapDevice } from './atlas'
import { stamp, type Message } from './care'
import { inUse, type Switches } from './keys'
import { byName, kindOf, type Block, type Device, type House } from './model'
import { Panels } from './switches'
import { Icon, Link, Row, Section, Wait } from './ui'

const PROBLEM: Record<Device['status'], string> = {
  ok: '',
  offline: 'not reachable',
  missing: 'the Miniserver does not find it',
  'not-in-program': 'not in the program yet',
  'serial-changed': 'replaced by another device',
}

/** What to look at first when a device does not answer. */
export function advice(type: string): string {
  if (/Air|AIR/.test(type)) return 'Check its battery or its power first. If those are fine, it may be too far from the next Air device.'
  if (/Tree/.test(type)) return 'Check its power and its Tree cable. If more devices of the same branch are missing, look at the cable of the branch.'
  if (/Extension/.test(type)) return 'Check its power and the cable that links it to the Miniserver.'
  return 'Check its power and its network connection.'
}

/** What to do about a device that does not answer, and when that was reported. */
function Missed({ uuid, type }: { uuid: string; type: string }) {
  const { data } = useLoad<{ now: Message[] } | null>('messages')
  const m = data?.now.find((m) => m.about.includes(uuid))
  return (
    <div className="note">
      <p>
        {advice(type)} {m?.time && `The Miniserver last reported it: ${stamp(m.time)}.`}
      </p>
      {m && (
        <Link to="/system#messages" className="lk">
          Show the message
        </Link>
      )}
    </div>
  )
}

/** The Miniserver does not tell the type of every device. */
const typeOf = (t: string) => ({ TreeDevice: 'Tree device', LoxAIRDevice: 'Air device' })[t] ?? t.replace(/([a-z\d])([A-Z])/g, '$1 $2')

/** All devices. */
export function Devices() {
  const { data, error } = useLoad<Device[]>('devices')
  const row = (d: Device, i: number) => (
    <Row
      key={i}
      // the changes from outside take it over
      to={d.status === 'not-in-program' ? '/changes' : d.uuid && `/device/${d.uuid}`}
      className={d.status === 'ok' ? 'dv' : 'dv off'}
      lead={<Icon name="device" />}
      title={d.name}
      sub={[typeOf(d.type), d.status !== 'ok' && d.place, PROBLEM[d.status]].filter(Boolean).join(', ')}
    />
  )
  const bad = data?.filter((d) => d.status !== 'ok') ?? []
  const places = [...new Set(data?.filter((d) => d.status === 'ok').map((d) => d.place ?? ''))].sort((a, b) => Number(!a) - Number(!b) || a.localeCompare(b))
  return (
    <>
      <div className="chd2">
        <div>
          <h1>Devices</h1>
          {data && (
            <p className="m">
              {data.length - bad.length} working{bad.length > 0 && `, ${bad.length} with problems`}
            </p>
          )}
        </div>
        <div className="acts">
          <Link to="/devices/new" className="btn sm">
            <Icon name="plus" />
            Add a device
          </Link>
        </div>
      </div>
      {!data && <Wait error={error} />}
      {bad.length > 0 && (
        <Section title="Problems">
          <div className="card">{bad.map(row)}</div>
        </Section>
      )}
      <div className="cols">
        {places.map((p) => (
          <Section key={p} title={p || 'No room'}>
            <div className="card">{data?.filter((d) => d.status === 'ok' && (d.place ?? '') === p).map(row)}</div>
          </Section>
        ))}
      </div>
    </>
  )
}

/** The devices of a room. */
export function RoomDevices({ room }: { room: string }) {
  const here = useAtlas()?.devicesIn(room) ?? []
  const { data } = useLoad<Device[]>(here.length ? 'devices' : null)
  if (!here.length) return null
  const live = (d: MapDevice) => data?.find((x) => x.uuid === d.uuid)
  const list = here.map((d) => ({ name: d.title, uuid: d.uuid, live: live(d) })).sort(byName)
  return (
    <Section title="Devices">
      <div className="card">
        {list.map((d) => (
          <Row
            key={d.uuid}
            to={`/device/${d.uuid}`}
            className={!d.live ? '' : d.live.status === 'ok' ? 'dv' : 'dv off'}
            lead={<Icon name="device" />}
            title={d.name}
            sub={d.live && [typeOf(d.live.type), PROBLEM[d.live.status]].filter(Boolean).join(', ')}
          />
        ))}
      </div>
    </Section>
  )
}

interface View {
  uuid: string
  title: string
  room?: string
  parts: string[]
  type: string
  serial: string | null
  through: Block | null
  flash: boolean
  /** The settings that say which device it is, if no search finds it */
  numbers: string[]
  uses: { uuid: string; title: string; output: boolean; with: Block[] }[]
}

function Flash({ uuid }: { uuid: string }) {
  const [on, setOn] = useState(false)
  const [failed, setFailed] = useState('')
  const flash = () => {
    setOn(true)
    setFailed('')
    send('POST', `devices/${uuid}/flash`)
      .catch((e: Error) => setFailed(e.message))
      .finally(() => setOn(false))
  }
  return (
    <>
      <button className="btn" disabled={on} onClick={flash}>
        {on ? 'Flashing…' : 'Make it flash'}
      </button>
      {failed && (
        <p className="err" role="alert">
          {failed}
        </p>
      )}
    </>
  )
}

/** A device: what it is for, and how to find it. */
export function DevicePage({ house, uuid, draft, busy }: { house: House; uuid: string; draft: number; busy: boolean }) {
  const atlas = useAtlas()
  const { data, error } = useLoad<View>(`devices/${uuid}`, draft)
  const list = useLoad<Device[]>('devices')
  const { data: switches } = useLoad<Switches>('switches', draft)
  if (!data) return <Wait error={error} />
  const live = list.data?.find((d) => d.uuid === uuid)
  const ok = live?.status === 'ok'
  const room = house.rooms.find((r) => r.name === data.room)
  const own = switches?.panels.filter((p) => p.id === uuid || data.parts.includes(p.id)) ?? []
  // a panel inside of another device is often not connected
  const panels = own.filter((p) => inUse(p) || !data.uses.length)
  const keys = new Set(panels.flatMap((p) => p.keys.map((k) => k.uuid)))
  const section = (title: string, output: boolean) => {
    const rows = data.uses
      .filter((u) => u.output === output && !keys.has(u.uuid))
      .flatMap((u) =>
        u.with.map((b) => {
          const c = house.controls.find((c) => c.uuid === b.uuid)
          const where = [u.title, !c && b.page].filter(Boolean).join(', ')
          return <Row key={`${u.uuid} ${b.uuid}`} to={atlas?.pageOf(b.uuid)} lead={<Icon name={c ? kindOf(c) : 'logic'} />} title={c?.name ?? (b.title || b.type)} sub={where} />
        }),
      )
    return (
      rows.length > 0 && (
        <Section title={title}>
          <div className="card">{rows}</div>
        </Section>
      )
    )
  }
  const facts: [string, React.ReactNode][] = [
    [
      'Connected to',
      data.through && (
        <Link to={`/device/${data.through.uuid}`} className="lk">
          {data.through.title}
        </Link>
      ),
    ],
    ['Installed at', live?.place],
    ['Firmware', live?.firmware],
    ['Serial number', live?.serial ?? data.serial],
  ]
  return (
    <>
      <div className="chd2">
        <div>
          <h1>{data.title}</h1>
          {room && (
            <Link to={`/room/${room.uuid}`} className="m sub">
              {room.name}
            </Link>
          )}
        </div>
        <div className="acts">
          <Link to={`/config/${uuid}`} className="btn sm tocfg">
            <Icon name="pen" />
            Change in Config
          </Link>
        </div>
      </div>
      <div className={live && !ok ? 'card nowc dv off' : 'card nowc'}>
        <Icon name="device" />
        <div>
          <b>{live ? (ok ? 'Working' : PROBLEM[live.status][0].toUpperCase() + PROBLEM[live.status].slice(1)) : list.data ? 'Not listed by the Miniserver' : list.error ? 'Unknown' : 'Checking…'}</b>
          <span className="m">{typeOf(live?.type ?? data.type)}</span>
        </div>
      </div>
      {live && (live.status === 'offline' || live.status === 'missing') && <Missed uuid={uuid} type={live.type} />}
      {(data.flash || data.numbers.length > 0) && (
        <div className="acts btns">
          {data.flash && <Flash uuid={uuid} />}
          <Link to={`/device/${uuid}/replace`} className="btn">
            Replace it
          </Link>
        </div>
      )}
      <div className="cols">
        {panels.length > 0 && (
          <Section
            title="Keys"
            end={
              <Link to={`/switches#${panels[0].id}`} className="lk">
                Change in Config
              </Link>
            }
          >
            <Panels panels={panels} all={switches!} busy={busy} view />
          </Section>
        )}
        {section('What switches it', true)}
        {section('What uses it', false)}
        <Section title="About it">
          <div className="card">
            {facts.map(
              ([name, value]) =>
                value && (
                  <div className="kv" key={name}>
                    <span className="m">{name}</span>
                    <span>{value}</span>
                  </div>
                ),
            )}
          </div>
        </Section>
      </div>
    </>
  )
}
