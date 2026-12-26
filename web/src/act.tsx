import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { ApiError, send } from './api'
import { Dialog } from './dialog'
import { closed, isOn, level, mood, moodsOf, type Control, type House } from './model'
import { Icon } from './ui'

// Switching a control: at once, or after a yes for what the server calls risky.

interface Asked {
  c: Named
  action: string
  value?: string | number
}
interface Note {
  text: string
  /** The same as a `loxli` command */
  command?: string
}
type Named = Pick<Control, 'uuid' | 'name'>

let now: { ask?: Asked; note?: Note } = {}
const heard = new Set<() => void>()
const tell = (next: typeof now) => {
  now = next
  heard.forEach((f) => f())
}
const listen = (f: () => void) => {
  heard.add(f)
  return () => void heard.delete(f)
}

/** What was done, in the words of the note. */
function done(action: string, value?: string | number): string {
  const words: Record<string, string> = { on: 'on', off: 'off', up: 'opens', down: 'closes', stop: 'stopped', shade: 'shades', press: 'pressed' }
  return words[action] ?? (action === 'mood' ? String(value) : `${value} %`)
}

export async function act(c: Named, action: string, value?: string | number, confirmed = false): Promise<void> {
  try {
    const { command } = (await send('POST', `act/${c.uuid}`, { action, value, confirmed })) as { command: string }
    tell({ note: { text: `${c.name}: ${done(action, value)}`, command } })
  } catch (e) {
    if (e instanceof ApiError && e.status === 428 && !confirmed) tell({ ask: { c, action, value } })
    else if (confirmed) throw e
    else tell({ note: { text: (e as Error).message } })
  }
}

/** The question before something risky, and the note after a switch. Once in the app. */
export function ActHost() {
  const { ask, note } = useSyncExternalStore(listen, () => now)
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    setCopied(false)
    if (!note) return
    const t = setTimeout(() => tell({ ...now, note: undefined }), 6000)
    return () => clearTimeout(t)
  }, [note])
  const copy = () => navigator.clipboard?.writeText(note?.command ?? '').then(() => setCopied(true), () => {})
  return (
    <>
      {ask && (
        <Dialog kind="Confirm" title={`Switch ${ask.c.name}?`} doneText="Switch it" done={() => act(ask.c, ask.action, ask.value, true)} close={() => tell({ ...now, ask: undefined })}>
          <p className="m">This may be a door, an alarm or a machine. Lights and blinds switch without asking.</p>
        </Dialog>
      )}
      {note && (
        <div className="toast" role="status">
          <div>
            {note.text}
            {note.command && <code>{note.command}</code>}
          </div>
          {note.command && <button onClick={copy}>{copied ? 'Copied' : 'Copy'}</button>}
        </div>
      )}
    </>
  )
}

const TOGGLES = ['LightControllerV2', 'Switch', 'TimedSwitch', 'Dimmer']

/** Whether the pages can switch it. */
export const canSwitch = (c: Control) => TOGGLES.includes(c.type) || c.type === 'Jalousie' || c.type === 'Pushbutton'

/** The one thing to do with a control, in its row. */
export function Quick({ c, house }: { c: Control; house: House }) {
  const away = !house.online || !!house.restarting
  if (TOGGLES.includes(c.type)) {
    const on = isOn(c, house.values)
    return <button className={on ? 'sw on' : 'sw'} role="switch" aria-checked={!!on} aria-label={c.name} disabled={away || on === undefined} onClick={() => act(c, on ? 'off' : 'on')} />
  }
  if (c.type === 'Jalousie')
    return (
      <span className="qk">
        <button className="qb" aria-label={`Open ${c.name}`} disabled={away} onClick={() => act(c, 'up')}>
          <Icon name="up" />
        </button>
        <button className="qb" aria-label={`Close ${c.name}`} disabled={away} onClick={() => act(c, 'down')}>
          <Icon name="down" />
        </button>
      </span>
    )
  if (c.type === 'Pushbutton')
    return (
      <button className="btn sm" disabled={away} onClick={() => act(c, 'press')}>
        Press
      </button>
    )
  return null
}

/** A slider that sends its value when it is let go. */
function Level({ label, value, send: put, away }: { label: string; value: number; send: (n: number) => void; away: boolean }) {
  const [at, setAt] = useState<number>()
  // pointer up, then blur: send it once
  const sent = useRef<number>(undefined)
  // the house answered
  useEffect(() => {
    setAt(undefined)
    sent.current = undefined
  }, [value])
  const commit = () => {
    if (at === undefined || at === value || at === sent.current) return
    sent.current = at
    put(at)
  }
  return (
    <label className="slider">
      <span>
        {label}
        <b className="tn">{at ?? value} %</b>
      </span>
      <input type="range" min={0} max={100} step={5} value={at ?? value} disabled={away} onChange={(e) => setAt(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
    </label>
  )
}

/** Everything the pages can do with a control. */
export function Operate({ c, house }: { c: Control; house: House }) {
  const away = !house.online || !!house.restarting
  const v = house.values
  if (c.type === 'LightControllerV2') {
    const moods = moodsOf(c, v)
    const active = mood(c, v)
    if (!moods.length) return null
    return (
      <div className="chips" role="group" aria-label="Moods">
        {moods.map((m) => (
          <button key={m.id} className={m.name === active || (m.off && isOn(c, v) === false) ? 'chip on' : 'chip'} disabled={away} onClick={() => act(c, m.off ? 'off' : 'mood', m.off ? undefined : m.name)}>
            {m.name}
          </button>
        ))}
      </div>
    )
  }
  if (c.type === 'Dimmer') {
    const x = level(c, v)
    return x === undefined ? null : (
      <div className="card pad">
        <Level label="Brightness" value={Math.round(x)} away={away} send={(n) => act(c, 'brightness', n)} />
      </div>
    )
  }
  if (c.type === 'Jalousie') {
    const p = closed(c, v)
    return (
      <div className="card pad ops">
        <div className="acts">
          {(['up', 'stop', 'down', 'shade'] as const).map((a) => (
            <button key={a} className="btn sm" disabled={away} onClick={() => act(c, a)}>
              {{ up: 'Open', stop: 'Stop', down: 'Close', shade: 'Shade' }[a]}
            </button>
          ))}
        </div>
        {p !== undefined && <Level label="How far closed" value={Math.round(p * 100)} away={away} send={(n) => act(c, 'position', n)} />}
      </div>
    )
  }
  return null
}
