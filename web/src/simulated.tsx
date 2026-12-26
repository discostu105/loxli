import { useLoad } from './api'
import { Link } from './ui'

/** What a change does over a day, simulated. */
export interface Day {
  date: string
  /** Where the house does something else than before */
  cases: Case[]
  tried: string[]
  unknown: string[]
}

interface Case {
  title: string
  /** Where the pictures begin, in seconds after midnight */
  from: number
  /** The press, in seconds after `from` */
  mark?: number
  things: Thing[]
}

interface Thing {
  uuid: string
  title: string
  was: Line
  now: Line
}

interface Line {
  said: string
  spans: { from: number; to: number; level: number }[]
}

const DAY = 86400
const HOUR = 3600
const part = (secs: number) => `${(secs / DAY) * 100}%`

/** The hours a picture names: every sixth, as the clock has them. */
export function hours(from: number): { at: number; text: string }[] {
  const first = Math.ceil(from / (6 * HOUR)) * 6 * HOUR
  const out = []
  for (let t = first; t <= from + DAY; t += 6 * HOUR) {
    const h = (t / HOUR) % 24
    // the end of a day reads 24, not 0
    out.push({ at: t - from, text: `${h === 0 && t - from === DAY ? 24 : h}`.padStart(2, '0') })
  }
  return out
}

function Strip({ line, mark }: { line: Line; mark?: number }) {
  return (
    <span className="dst" aria-hidden="true">
      {line.spans.map((s, i) => (
        <i key={i} style={{ left: part(s.from), width: part(s.to - s.from), opacity: 0.35 + 0.65 * s.level }} />
      ))}
      {mark !== undefined && <u style={{ left: part(mark) }} />}
    </span>
  )
}

/** `links`: the things lead to their pages. */
export function DayView({ day, links = true }: { day: Day; links?: boolean }) {
  return (
    <>
      {!day.cases.length && !!day.tried.length && <div className="ch">Nothing goes differently in what was simulated. Another setting or connection may decide here.</div>}
      {day.cases.map((c) => (
        <div className="ch dy" key={c.title}>
          <b className="b">{c.title}</b>
          {c.things.map((t) => (
            <div className="dyt" key={t.uuid}>
              {links ? (
                <Link to={`/control/${t.uuid}`} className="lk">
                  {t.title}
                </Link>
              ) : (
                <span className="b">{t.title}</span>
              )}
              {(
                [
                  ['After', t.now],
                  ['Before', t.was],
                ] as const
              ).map(([when, line]) => (
                <div className={when === 'After' ? 'dyl' : 'dyl was'} key={when}>
                  <span className="m s">{when}</span>
                  <Strip line={line} mark={c.mark} />
                  <span className="s">{line.said}</span>
                </div>
              ))}
            </div>
          ))}
          <div className="dyl dya" aria-hidden="true">
            <span />
            <span className="dst">
              {hours(c.from).map((h) => (
                <small key={h.at} style={{ left: part(h.at) }}>
                  {h.text}
                </small>
              ))}
            </span>
          </div>
        </div>
      ))}
      {!!day.unknown.length && (
        <div className="ch">
          <b className="b">Not simulated</b>
          <ul className="s">
            {day.unknown.map((u) => (
              <li key={u}>{u}</li>
            ))}
          </ul>
        </div>
      )}
      {!!day.tried.length && (
        <details className="ch">
          <summary>What was simulated</summary>
          <ul className="s m">
            {day.tried.map((t) => (
              <li key={t}>{t}</li>
            ))}
            <li>Rules, the app and what people do by hand are not part of it. Sensors that measure something read 0, so it is dark all day.</li>
          </ul>
        </details>
      )}
    </>
  )
}

/** The draft's day. `again` changes with the draft. */
export function DraftDay({ again }: { again: unknown }) {
  const { data, error } = useLoad<Day>('draft/day', again)
  if (error) return <p className="m s">The day could not be simulated: {error}</p>
  if (!data)
    return (
      <p className="m s" role="status">
        Simulating a day…
      </p>
    )
  if (!data.cases.length && !data.tried.length && !data.unknown.length) return null
  return (
    <div className="card">
      <div className="ch">
        <b className="b">Over a day</b>
        <span className="m s">What the house does differently, simulated.</span>
      </div>
      <DayView day={data} />
    </div>
  )
}
