import { Fragment, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react'
import { useLoad } from './api'
import { ticks, today } from './curves'
import { energy, kilo, labeled, marks, percent, placed, power, runs, step, within, type History, type Period, type PowerPoint, type Sums } from './energytime'
import { useTick } from './system'
import { Section, Wait } from './ui'
import './energy.css'

const W = 600
const H = 200
/** Less is noise of the meters */
const IDLE = 0.01

const date = (day: string) => new Date(`${day}T00:00`)
const dayName = (day: string) => date(day).toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' })

function title(p: Period): string {
  if (p.days === 1) return p.until === today() ? 'Today' : dayName(p.until)
  const from = date(p.until)
  from.setDate(from.getDate() - p.days + 1)
  return new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' }).formatRange(from, date(p.until))
}

type Key = 'solar' | 'battery' | 'grid' | 'house'

/** What a color stands for; `line` for a line, else a filled mark. */
const Sign = ({ of, line }: { of: Key; line?: boolean }) => <i className={line ? `ot-key line ${of}` : `ot-key ${of}`} aria-hidden />

/** The values at one place of a chart. */
function Tip({ x, head, rows }: { x: number; head: string; rows: ([string, string, Key?, boolean?] | false)[] }) {
  return (
    <div className={x < 0.5 ? 'ot-tip' : 'ot-tip left'} style={{ '--x': x } as CSSProperties}>
      <span className="m">{head}</span>
      {rows.map(
        (r) =>
          r && (
            <Fragment key={r[1]}>
              <b>{r[0]}</b>
              {r[2] ? <Sign of={r[2]} line={r[3]} /> : <i />}
              <span className="m">{r[1]}</span>
            </Fragment>
          ),
      )}
    </div>
  )
}

/** A chart with the lines behind it and their values. */
const Scale = ({ at, unit, children }: { at: number[]; unit: string; children: ReactNode }) => (
  <div className="ot-scale">
    <small className="m" aria-hidden>
      {unit}
    </small>
    {at.map((v) => (
      <div key={v} className="ot-mark" style={{ bottom: `${(v / at[at.length - 1]) * 100}%` }} aria-hidden>
        <span>{v.toLocaleString()}</span>
      </div>
    ))}
    {children}
  </div>
)

/** Where the house's power came from over a day, and what solar made. */
function DayChart({ h, day }: { h: History; day: string }) {
  const [at, setAt] = useState<number>()
  const all = placed(h.power, day)
  const k = (v: number) => kilo(v, h.unit)
  const top = (p: PowerPoint) => Math.max(k(p.consumption ?? 0), k(p.production ?? 0))
  const scale = marks(Math.max(...all.map(top)))
  const max = scale[scale.length - 1]
  const solar = all.some((p) => k(p.production ?? 0) > IDLE)
  const y = (v: number) => (H - (k(v) / max) * H).toFixed(1)
  const x = (p: { x: number }) => (p.x * W).toFixed(1)
  /** Whether it is known where the power came from: that takes a grid meter */
  const split = all.some((p) => p.from !== null)
  const parts: { of: Key; low: (p: PowerPoint) => number; high: (p: PowerPoint) => number }[] = split
    ? [
        { of: 'solar', low: () => 0, high: (p) => p.from!.solar },
        { of: 'battery', low: (p) => p.from!.solar, high: (p) => p.from!.solar + p.from!.battery },
        { of: 'grid', low: (p) => p.from!.solar + p.from!.battery, high: (p) => p.from!.solar + p.from!.battery + p.from!.grid },
      ]
    : [{ of: 'house', low: () => 0, high: (p) => p.consumption! }]
  const used = runs(all, (p) => (split ? p.from : p.consumption) !== null)
  const near = (e: PointerEvent<HTMLDivElement>) => {
    const box = e.currentTarget.getBoundingClientRect()
    const to = (e.clientX - box.left) / box.width
    let best = 0
    all.forEach((p, i) => Math.abs(p.x - to) < Math.abs(all[best].x - to) && (best = i))
    setAt(best)
  }
  const key = (e: KeyboardEvent) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
    if (!by) return
    e.preventDefault()
    setAt((i) => Math.max(0, Math.min(all.length - 1, (i ?? all.length - 1) + (i === undefined ? 0 : by))))
  }
  const p = at === undefined ? undefined : all[at]
  const w = (v: number) => power(v, h.unit)
  return (
    <>
      <Scale at={scale} unit="kW">
        <div
          className="ot-chart"
          tabIndex={0}
          role="img"
          aria-label="Power over the day. Use the left and right arrow keys to read the values."
          onPointerMove={near}
          onPointerDown={near}
          onPointerLeave={() => setAt(undefined)}
          onKeyDown={key}
          onBlur={() => setAt(undefined)}
        >
          <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden>
            {parts.map((s) =>
              used.map((run) => (
                <path
                  key={s.of + run[0].t}
                  className={`ot-area ${s.of}`}
                  d={`M${run.map((p) => `${x(p)} ${y(s.high(p))}`).join('L')}L${[...run].reverse().map((p) => `${x(p)} ${y(s.low(p))}`).join('L')}Z`}
                />
              )),
            )}
            {solar &&
              runs(all, (p) => p.production !== null).map((run) => (
                <polyline key={run[0].t} className="ot-made" points={run.map((p) => `${x(p)},${y(p.production!)}`).join(' ')} vectorEffect="non-scaling-stroke" />
              ))}
            {p && <line x1={p.x * W} x2={p.x * W} y1={0} y2={H} className="at" vectorEffect="non-scaling-stroke" />}
          </svg>
          {p && (
            <Tip
              x={p.x}
              head={p.t.slice(11, 16)}
              rows={[
                p.consumption !== null && [w(p.consumption), 'House', split ? undefined : 'house'],
                p.from !== null && [w(p.from.solar), 'from solar', 'solar'],
                p.from !== null && h.total.discharged !== null && [w(p.from.battery), 'from the battery', 'battery'],
                p.from !== null && [w(p.from.grid), 'from the grid', 'grid'],
                p.production !== null && solar && [w(p.production), 'solar made', 'solar', true],
                k(p.battery ?? 0) > IDLE && [w(p.battery!), 'into the battery'],
                k(p.grid ?? 0) < -IDLE && [w(-p.grid!), 'to the grid'],
              ]}
            />
          )}
        </div>
      </Scale>
      <div className="crx m" aria-hidden>
        {ticks(day).map((t) => (
          <span key={t.label} style={{ left: `${t.x * 100}%` }}>
            {t.label}
          </span>
        ))}
      </div>
      <div className="ot-legend">
        {split && (
          <span>
            <Sign of="solar" /> From solar
          </span>
        )}
        {split && h.total.discharged !== null && (
          <span>
            <Sign of="battery" /> From the battery
          </span>
        )}
        {split && (
          <span>
            <Sign of="grid" /> From the grid
          </span>
        )}
        {!split && used.length > 0 && (
          <span>
            <Sign of="house" /> House
          </span>
        )}
        {solar && (
          <span>
            <Sign of="solar" line /> Solar made
          </span>
        )}
      </div>
    </>
  )
}

/** What the house used per day: own power against the grid. With solar meters only, what they made. */
function DaysChart({ h, open }: { h: History; open: (day: string) => void }) {
  const [at, setAt] = useState<number>()
  const k = (v: number) => kilo(v, h.unit)
  const used = h.total.consumption !== null
  const whole = (d: Sums) => (used ? d.consumption : d.production)
  const scale = marks(Math.max(...h.days.map((d) => k(whole(d) ?? 0))))
  const max = scale[scale.length - 1]
  const count = h.days.length
  const e = (v: number) => energy(v, h.unit)
  const split = h.total.own !== null
  const d = at === undefined ? undefined : h.days[at]
  const tall = (v: number) => ({ height: `${(k(v) / max) * 100}%` })
  return (
    <>
      <Scale at={scale} unit="kWh">
        <div className="ot-chart" onPointerLeave={() => setAt(undefined)}>
          <div className="ot-days">
            {h.days.map((d, i) => (
              <button
                key={d.day}
                className="ot-day"
                aria-label={`${dayName(d.day)}: ${whole(d) === null ? 'no values' : e(whole(d)!)}${d.own !== null && d.consumption ? `, ${percent((d.own / d.consumption) * 100)} own power` : ''}. Open the day`}
                onClick={() => open(d.day)}
                onPointerEnter={() => setAt(i)}
                onFocus={() => setAt(i)}
                onBlur={() => setAt(undefined)}
              >
                {whole(d) !== null &&
                  (d.own === null ? (
                    <i className={used ? 'house' : 'solar'} style={tall(whole(d)!)} />
                  ) : (
                    <>
                      <i className="grid" style={tall(d.consumption! - d.own)} />
                      <i className="solar" style={tall(d.own)} />
                    </>
                  ))}
              </button>
            ))}
          </div>
          {d && (
            <Tip
              x={(at! + 0.5) / count}
              head={dayName(d.day)}
              rows={
                whole(d) === null
                  ? [['No values', '']]
                  : [
                      d.consumption !== null && [e(d.consumption), 'House', split ? undefined : 'house'],
                      d.own !== null && [e(d.own), 'own power', 'solar'],
                      d.own !== null && [e(d.consumption! - d.own), 'from the grid', 'grid'],
                      d.production !== null && [e(d.production), 'solar made', used ? undefined : 'solar'],
                      (d.exported ?? 0) > 0.05 && [e(d.exported!), 'to the grid'],
                    ]
              }
            />
          )}
        </div>
      </Scale>
      <div className="ot-names m" aria-hidden>
        {h.days.map((d, i) => (
          <span key={d.day}>
            {labeled(i, count) && (
              <em>{date(d.day).toLocaleDateString(undefined, count <= 7 ? { weekday: 'short' } : { day: 'numeric', month: 'short' })}</em>
            )}
          </span>
        ))}
      </div>
      <div className="ot-legend">
        {split ? (
          <>
            <span>
              <Sign of="solar" /> Own power
            </span>
            <span>
              <Sign of="grid" /> From the grid
            </span>
          </>
        ) : (
          <span>
            <Sign of={used ? 'house' : 'solar'} /> {used ? 'House' : 'Solar made'}
          </span>
        )}
      </div>
    </>
  )
}

/** The same values as numbers. */
function Values({ h, single }: { h: History; single: boolean }) {
  const n = (v: number | null | undefined) =>
    v == null ? '–' : kilo(v, h.unit).toLocaleString(undefined, { minimumFractionDigits: single ? 2 : 1, maximumFractionDigits: single ? 2 : 1 })
  const head = single ? ['Time', 'House', 'Solar', 'Battery', 'Grid'] : ['Day', 'House', 'Own', 'Solar', 'From grid', 'To grid', 'Battery in', 'Battery out']
  const rows = single
    ? h.power.map((p) => [p.t.slice(11, 16), n(p.consumption), n(p.production), n(p.battery), n(p.grid)])
    : [...h.days].reverse().map((d) => [dayName(d.day), n(d.consumption), n(d.own), n(d.production), n(d.imported), n(d.exported), n(d.charged), n(d.discharged)])
  return (
    <div className="ot-table" tabIndex={0} role="region" aria-label="Values">
      <table>
        <caption className="m">{single ? 'In kW. Battery: + is charging. Grid: + is from the grid.' : 'In kWh.'}</caption>
        <thead>
          <tr>
            {head.map((t) => (
              <th key={t} scope="col">
                {t}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r[0]}>
              {r.map((v, i) => (i ? <td key={i}>{v}</td> : <th key={i}>{v}</th>))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

/** Own power against the grid, and what else the meters counted. */
function Totals({ h }: { h: History }) {
  const t = h.total
  const e = (v: number) => energy(v, h.unit)
  const fact = (name: string, v: ReactNode, sub?: string | false) => (
    <span>
      <small className="m">{name}</small>
      <b>{v}</b>
      {sub && <small className="m">{sub}</small>}
    </span>
  )
  const own = h.own_share !== null && t.own !== null && t.consumption !== null
  return (
    <div className="ot-sum">
      {t.consumption !== null && (
        <div className="ot-split">
          <p>
            <b>{e(t.consumption)}</b> <span className="m">used in the house</span>
          </p>
          {own && (
            <>
              <div className="ot-bar" aria-hidden>
                {h.own_share! > 0 && <i className="solar" style={{ flexGrow: h.own_share! }} />}
                {h.own_share! < 100 && <i className="grid" style={{ flexGrow: 100 - h.own_share! }} />}
              </div>
              <p className="ot-parts">
                <span>
                  <Sign of="solar" /> <b>{percent(h.own_share!)}</b> own power, {e(t.own!)}
                </span>
                <span>
                  <Sign of="grid" /> <b>{percent(100 - Math.round(h.own_share!))}</b> from the grid, {e(t.consumption - t.own!)}
                </span>
              </p>
            </>
          )}
        </div>
      )}
      <div className="ot-facts">
        {t.production !== null && fact('Solar made', e(t.production), h.self_use !== null && `${percent(h.self_use)} used here`)}
        {t.exported !== null && fact('To the grid', e(t.exported), t.imported !== null && `${e(t.imported)} from it`)}
        {t.charged !== null && t.discharged !== null && fact('Into the battery', e(t.charged), `${e(t.discharged)} out of it`)}
      </div>
    </div>
  )
}

/** The energy of a day, a week or 30 days. */
export function EnergyOverTime() {
  const [period, setPeriod] = useState<Period>(() => ({ days: 1, until: today() }))
  /** Where a day was opened from */
  const [back, setBack] = useState<Period>()
  const [table, setTable] = useState(false)
  const tick = useTick(60_000)
  const latest = period.until >= today()
  const path = `energy/history?until=${period.until}&days=${period.days}`
  const { data, error } = useLoad<History>(path, latest ? tick : 'past')
  // the last chart stays until the next one is there
  const kept = useRef<{ period: Period; data: History }>(undefined)
  if (data) kept.current = { period, data }
  const shown = error ? undefined : kept.current
  const show = (days: number) => {
    setPeriod(back && back.days === days && within(back, period.until) ? back : { days, until: period.until })
    setBack(undefined)
  }
  const h = shown?.data
  const nothing = h && h.total.consumption === null && h.total.production === null
  const single = shown?.period.days === 1
  return (
    <Section title="Over time">
      <div className="card crc">
        <div className="hd ot-head">
          <div className="seg" role="group" aria-label="Period">
            {[1, 7, 30].map((n) => (
              <button key={n} className={period.days === n ? 'on' : ''} aria-pressed={period.days === n} onClick={() => show(n)}>
                {n === 1 ? 'Day' : `${n} days`}
              </button>
            ))}
          </div>
          <span className="crp">
            <button className="ib" aria-label="Earlier" onClick={() => setPeriod(step(period, -1, today()))}>
              ‹
            </button>
            <b>{title(period)}</b>
            <button className="ib" aria-label="Later" disabled={latest} onClick={() => setPeriod(step(period, 1, today()))}>
              ›
            </button>
          </span>
        </div>
        {!h ? (
          <Wait error={error} />
        ) : nothing ? (
          <p className="m">Nothing was recorded then.</p>
        ) : (
          <div className={data ? 'ot-body' : 'ot-body old'}>
            <Totals h={h} />
            {table ? (
              <Values h={h} single={single} />
            ) : single ? (
              h.power.length > 0 && <DayChart h={h} day={shown.period.until} />
            ) : (
              <DaysChart
                h={h}
                open={(day) => {
                  setBack(period)
                  setPeriod({ days: 1, until: day })
                }}
              />
            )}
            <button className="lk ot-switch" onClick={() => setTable(!table)}>
              {table ? 'Show the chart' : 'Show as a table'}
            </button>
          </div>
        )}
        {h && h.missing.length > 0 && (
          <p className="m s">Without readings over time: {h.missing.join(', ')}. Turn on their statistics in the program.</p>
        )}
      </div>
    </Section>
  )
}
