import { useState, type PointerEvent } from 'react'
import { useLoad } from './api'
import { climateRank, range, series, shift, summary, ticks, today, type CurveData, type Point } from './curves'
import { fmt, type Control } from './model'
import { Link, Section, Wait } from './ui'

const W = 600
const H = 170
const TOP = 8

/** A line of values over a day or a month. */
export function Curve({ points, period, format, small }: { points: Point[]; period: string; format: string | null; small?: boolean }) {
  const [at, setAt] = useState<Point>()
  const [lo, hi] = range(points)
  const y = (v: number) => TOP + (1 - (v - lo) / (hi - lo)) * (H - TOP)
  const line = points.map((p) => `${(p.x * W).toFixed(1)},${y(p.y).toFixed(1)}`).join(' ')
  const near = (e: PointerEvent<SVGSVGElement>) => {
    const box = e.currentTarget.getBoundingClientRect()
    const x = (e.clientX - box.left) / box.width
    let best: Point | undefined
    for (const p of points) if (!best || Math.abs(p.x - x) < Math.abs(best.x - x)) best = p
    setAt(best)
  }
  const time = (p: Point) => p.t.slice(period.length === 7 ? 5 : 11, 16)
  const last = points[points.length - 1]
  return (
    <div className={small ? 'crv sm' : 'crv'}>
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" onPointerMove={near} onPointerLeave={() => setAt(undefined)} role="img" aria-label="Curve">
        {ticks(period).map((t) => (
          <line key={t.label} x1={t.x * W} x2={t.x * W} y1={TOP} y2={H} className="tk" vectorEffect="non-scaling-stroke" />
        ))}
        <polyline points={line} className="trc" vectorEffect="non-scaling-stroke" />
        {at && <line x1={at.x * W} x2={at.x * W} y1={TOP} y2={H} className="at" vectorEffect="non-scaling-stroke" />}
      </svg>
      <div className="crx m" aria-hidden>
        {ticks(period).map((t) => (
          <span key={t.label} style={{ left: `${t.x * 100}%` }}>
            {t.label}
          </span>
        ))}
      </div>
      <span className="m crt">{at ? `${fmt(at.y, format)} at ${time(at)}` : last ? `Last ${fmt(last.y, format)} at ${time(last)}` : ''}</span>
    </div>
  )
}

/** The values a control recorded, by day or month. */
export function CurveSection({ uuid, format }: { uuid: string; format: string | null }) {
  const [period, setPeriod] = useState(today)
  const [n, setN] = useState(0)
  const monthly = period.length === 7
  const query = monthly ? `month=${period}` : `day=${period}`
  const { data, error } = useLoad<CurveData>(`curve/${encodeURIComponent(uuid)}?${query}`, period)
  const points = data ? series(data, Math.min(n, data.names.length - 1), period) : []
  const s = summary(points)
  const latest = monthly ? period >= today().slice(0, 7) : period >= today()
  const label = monthly
    ? new Date(`${period}-01T00:00`).toLocaleDateString(undefined, { month: 'long', year: 'numeric' })
    : period === today()
      ? 'Today'
      : new Date(`${period}T00:00`).toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' })
  return (
    <Section title="Over time">
      <div className="card crc">
        <div className="hd">
          <div className="seg" role="group" aria-label="Period">
            <button className={monthly ? '' : 'on'} onClick={() => setPeriod(monthly ? (period === today().slice(0, 7) ? today() : `${period}-01`) : period)}>
              Day
            </button>
            <button className={monthly ? 'on' : ''} onClick={() => setPeriod(period.slice(0, 7))}>
              Month
            </button>
          </div>
          <span className="crp">
            <button className="ib" aria-label="Earlier" onClick={() => setPeriod(shift(period, -1))}>
              ‹
            </button>
            <b>{label}</b>
            <button className="ib" aria-label="Later" disabled={latest} onClick={() => setPeriod(shift(period, 1))}>
              ›
            </button>
          </span>
        </div>
        {data && data.names.length > 1 && (
          <div className="chips">
            {data.names.map((name, i) => (
              <button key={name} className={i === n ? 'chip on' : 'chip'} onClick={() => setN(i)}>
                {name}
              </button>
            ))}
          </div>
        )}
        {!data ? (
          <Wait error={error} />
        ) : !s ? (
          <p className="m">Nothing was recorded then.</p>
        ) : (
          <>
            <Curve points={points} period={period} format={format} />
            <div className="crs">
              <span>
                <small className="m">Lowest</small>
                {fmt(s.low.y, format)}
              </span>
              <span>
                <small className="m">Average</small>
                {fmt(s.average, format)}
              </span>
              <span>
                <small className="m">Highest</small>
                {fmt(s.high.y, format)}
              </span>
            </div>
          </>
        )}
      </div>
    </Section>
  )
}

/** The day of the room's climate sensors, one small curve each. */
export function RoomClimate({ sensors }: { sensors: Control[] }) {
  const [day, setDay] = useState(today)
  if (!sensors.length) return null
  const sorted = [...sensors].sort((a, b) => climateRank(a.format) - climateRank(b.format) || a.name.localeCompare(b.name))
  const label = day === today() ? 'Today' : new Date(`${day}T00:00`).toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' })
  return (
    <Section
      title="Climate over the day"
      end={
        <span className="crp">
          <button className="ib" aria-label="Day before" onClick={() => setDay(shift(day, -1))}>
            ‹
          </button>
          <b>{label}</b>
          <button className="ib" aria-label="Day after" disabled={day >= today()} onClick={() => setDay(shift(day, 1))}>
            ›
          </button>
        </span>
      }
    >
      <div className="card rcl">
        {sorted.map((c) => (
          <SmallCurve key={c.uuid} c={c} day={day} />
        ))}
      </div>
    </Section>
  )
}

function SmallCurve({ c, day }: { c: Control; day: string }) {
  const { data, error } = useLoad<CurveData>(`curve/${encodeURIComponent(c.uuid)}?day=${day}`, day)
  const points = data ? series(data, 0, day) : []
  const s = summary(points)
  return (
    <div className="rcr">
      <Link to={`/control/${c.uuid}`} className="rcn">
        <b>{c.name}</b>
        {s && (
          <span className="m">
            {fmt(s.low.y, c.format)} – {fmt(s.high.y, c.format)}
          </span>
        )}
      </Link>
      {!data ? <Wait error={error} /> : !s ? <p className="m">Nothing was recorded that day.</p> : <Curve points={points} period={day} format={c.format} small />}
    </div>
  )
}
