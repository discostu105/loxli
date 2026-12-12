import { useEffect, useRef, useState, type CSSProperties, type PointerEvent } from 'react'
import { send, useLoad } from './api'
import { useAtlas } from './atlas'
import { DAYS, dayName, hm, minutes } from './autos'
import { keysOf } from './causes'
import { alsoText, byDay, byText, dayOf, doesText, place, sunOf, timeAt, timeOn, titleOf, whenText, type DayView, type Move, type Other } from './day'
import { Dialog } from './dialog'
import { Icon, Link, Section } from './ui'
import type { Edit } from './why'
import './day.css'

/** A label of the picture, in pixels. */
const LABEL = 70
const ROW = 42

const GLYPH = { open: 'M6 14l6-6 6 6', close: 'M6 10l6 6 6-6', shade: 'M5 8h14M5 12h14M5 16h14' }

const Glyph = ({ does }: { does: Move['does'] }) => (
  <svg className={`i dg ${does}`} viewBox="0 0 24 24" aria-hidden="true">
    <path d={GLYPH[does]} />
  </svg>
)

/** When a blind opens and closes: a picture of the day, and each time to change. */
export function Day({ uuid, draft, busy, edit }: { uuid: string; draft: number; busy: boolean; edit: Edit }) {
  const { data } = useLoad<DayView>(`day/${uuid}`, draft)
  const [day, setDay] = useState(() => dayOf(new Date()))
  const [open, setOpen] = useState<{ m: Move; at: number }>()
  if (!data?.moves.length) return null
  const sun = sunOf(data.sun)
  const can = data.editable && !busy
  // in the order of the day
  const on = (m: Move) => m.at ?? (m.sun && sun ? sun[m.sun === 'sunrise' ? 'rise' : 'set'] : 1440)
  const list = [...data.moves].sort((a, b) => on(a) - on(b))
  return (
    <Section title="When it opens and closes">
      <div className="card pad dayc">
        {byDay(data.moves) && (
          <div className="days" role="group" aria-label="Day of the week">
            {DAYS.map((d) => (
              <button type="button" key={d} aria-pressed={d === day} onClick={() => setDay(d)}>
                {dayName(d)}
              </button>
            ))}
          </div>
        )}
        <Picture moves={data.moves} day={day} sun={sun} can={can} pick={(m, at) => setOpen({ m, at })} asked={open} />
        <p className="m">
          {sun
            ? `Sunrise ${hm(sun.rise)}, sunset ${hm(sun.set)} today.${can ? ' Drag a time to change it.' : ''}`
            : 'No sunrise and sunset: the program does not say where the house is.'}
        </p>
      </div>
      <div className="card">
        {list.map((m, i) => {
          const text = (
            <div>
              <b>{whenText(m, sun)}</b>
              <span className="m">{byText(m)}</span>
            </div>
          )
          return m.edit ? (
            <button className="row sg" key={i} disabled={!can} onClick={() => setOpen({ m, at: m.at ?? 0 })}>
              <Glyph does={m.does} />
              {text}
              <Icon name="pen" />
            </button>
          ) : (
            <Link className="row" key={i} to={`/automations#${m.uuid}`}>
              <Glyph does={m.does} />
              {text}
            </Link>
          )
        })}
      </div>
      <Others list={data.others} edit={edit} />
      {open && <MoveEditor key={JSON.stringify(open.m.edit)} uuid={uuid} m={open.m} at={open.at} close={() => setOpen(undefined)} />}
    </Section>
  )
}

interface Shown {
  m: Move
  at: number
}

function Picture(p: { moves: Move[]; day: string; sun?: { rise: number; set: number }; can: boolean; pick: (m: Move, at: number) => void; asked?: { m: Move; at: number } }) {
  const ref = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(320)
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const fit = () => setWidth(el.clientWidth)
    fit()
    const seen = new ResizeObserver(fit)
    seen.observe(el)
    return () => seen.disconnect()
  }, [])
  // the move in the hand: where it was taken, and the time it is at
  const [drag, setDrag] = useState<{ i: number; x: number; at: number; moved: boolean }>()
  const shown: Shown[] = p.moves
    .flatMap((m) => {
      const at = timeOn(m, p.day, p.sun)
      return at === undefined ? [] : [{ m, at }]
    })
    .sort((a, b) => a.at - b.at)
  const px = (at: number) => (at / 1440) * width
  const spots = place(
    shown.map((s) => px(s.at)),
    LABEL,
    width,
  )
  const rows = Math.max(1, ...spots.map((s) => s.row + 1))
  const now = new Date()
  const today = dayOf(now) === p.day ? now.getHours() * 60 + now.getMinutes() : undefined
  const pct = (at: number) => `${(at / 14.4).toFixed(2)}%`
  const sky = p.sun && ({ '--rise': pct(p.sun.rise), '--set': pct(p.sun.set) } as CSSProperties)
  const said = shown.map((s) => `${doesText(s.m).toLowerCase()} at ${hm(s.at)}`).join(', ')

  const take = (i: number, e: PointerEvent<HTMLDivElement>) => {
    const { m, at } = shown[i]
    if (!p.can || !m.edit) return
    e.currentTarget.setPointerCapture(e.pointerId)
    setDrag({ i, x: e.clientX, at, moved: false })
  }
  const move = (i: number, e: PointerEvent<HTMLDivElement>) => {
    if (drag?.i !== i) return
    const { m, at } = shown[i]
    const by = e.clientX - drag.x
    // a tap is not a drag
    if (!drag.moved && Math.abs(by) < 4) return
    setDrag({ ...drag, moved: true, at: timeAt((px(at) + by) / width, m.min, m.max) })
  }
  const drop = (i: number) => {
    if (drag?.i !== i) return
    setDrag(undefined)
    p.pick(shown[i].m, drag.moved ? drag.at : shown[i].at)
  }

  return (
    <div className="dayp" ref={ref} role="img" aria-label={`The day from midnight to midnight: ${said || 'nothing on this day'}`} style={{ height: rows * ROW + 66 }}>
      <div className={`sky ${sky ? 'sun' : ''}`} style={{ top: rows * ROW, ...sky }}>
        {[6, 12, 18].map((h) => (
          <i key={h} style={{ left: pct(h * 60) }} />
        ))}
        {today !== undefined && <i className="now" style={{ left: pct(today) }} />}
      </div>
      {shown.map(({ m, at }, i) => {
        // where it is dragged to, and where it was dropped until the dialog closes
        const to = drag?.i === i && drag.moved ? drag.at : p.asked?.m === m ? p.asked.at : undefined
        const held = to !== undefined
        const x = px(to ?? at)
        const top = (rows - 1 - spots[i].row) * ROW
        const stem = { left: Math.min(width - 2, Math.max(0, x - 1)), top: top + 34, height: rows * ROW - top + 10 }
        const pin = (
          <div
            key={i}
            className={`pin ${p.can && m.edit ? 'can' : ''} ${m.sun ? 'bysun' : ''} ${held ? 'held' : ''}`}
            style={{ left: held ? Math.max(0, Math.min(width - LABEL, x - LABEL / 2)) : spots[i].left, top }}
            onPointerDown={(e) => take(i, e)}
            onPointerMove={(e) => move(i, e)}
            onPointerUp={() => drop(i)}
            onPointerCancel={() => setDrag(undefined)}
          >
            <Glyph does={m.does} />
            {hm(to ?? at)}
          </div>
        )
        return [<i key={`s${i}`} className={`stem ${held ? 'held' : ''}`} style={stem} />, pin]
      })}
      <div className="axis m" style={{ top: rows * ROW + 48 }}>
        {[0, 6, 12, 18, 24].map((h) => (
          <span key={h} style={{ left: pct(h * 60) }}>
            {String(h).padStart(2, '0')}
          </span>
        ))}
      </div>
    </div>
  )
}

/** What moves the blind at no time of day, each with where it changes. */
function Others({ list, edit }: { list: Other[]; edit: Edit }) {
  const atlas = useAtlas()
  if (!list.length) return null
  const one = (o: Other) => {
    const text = o.logic ? `${o.name}, through logic` : o.name
    if (o.kind === 'sun')
      return (
        <button className="lk" onClick={() => document.getElementById('settings')?.scrollIntoView({ behavior: 'smooth' })}>
          {text}
        </button>
      )
    const key = o.kind === 'input' ? keysOf(edit.switches).find(({ key }) => key.uuid === o.uuid) : undefined
    if (key)
      return (
        <button className="lk" disabled={edit.busy} onClick={() => edit.open(key)}>
          {key.panel.name}, {key.key.name}
        </button>
      )
    const to = o.kind === 'input' ? atlas?.pageOf(o.uuid) : `/automations#${o.uuid}`
    return to ? (
      <Link className="lk" to={to}>
        {text}
      </Link>
    ) : (
      <span>{text}</span>
    )
  }
  return (
    <div>
      <p className="m">It also moves without a set time:</p>
      <ul className="leads dayo">
        {list.map((o) => (
          <li key={o.kind + o.uuid}>{one(o)}</li>
        ))}
      </ul>
    </div>
  )
}

function MoveEditor({ uuid, m, at, close }: { uuid: string; m: Move; at: number; close: () => void }) {
  const [text, setText] = useState(hm(at % 1440))
  const typed = minutes(text)
  // midnight ends a time of a schedule
  const value = typed === 0 && m.edit?.kind === 'schedule' && m.edit.end ? 1440 : typed
  const ok = value !== undefined && value >= m.min && value <= m.max
  const also = alsoText(m)
  return (
    <Dialog title={titleOf(m)} close={close} ready={ok} done={() => send('PUT', `day/${uuid}`, { edit: m.edit, at: value })}>
      <input className="field" type="time" aria-label="Time" value={text} onChange={(e) => setText(e.target.value)} />
      {!ok && (
        <p className="m">
          From {hm(m.min)} to {hm(m.max)}
        </p>
      )}
      <p className="m">{byText(m)}</p>
      {also && <p className="note">{also}</p>}
    </Dialog>
  )
}
