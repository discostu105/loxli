import { useLoad } from './api'
import { useTick } from './system'
import { Link, Section, Wait } from './ui'

interface Meter {
  name: string
  uuid: string
  room?: string
  power: number
  unit: string | null
}

interface Flow {
  unit: string | null
  production: number | null
  consumption: number | null
  /** + import, − export */
  grid: number | null
  battery: number | null
  battery_soc: number | null
  battery_direction?: string | null
  /** The meters of the flow itself: grid, solar, house */
  nodes: { uuid: string | null }[]
}

export interface Energy {
  flow: Flow | null
  top: Meter[]
  meters: number
}

/** Watt below a kilowatt, else kilowatt. */
export function power(v: number, unit: string | null): string {
  const kw = unit?.toLowerCase() === 'w' ? v / 1000 : v
  return Math.abs(kw) < 1 ? `${Math.round(kw * 1000)} W` : `${kw.toLocaleString(undefined, { maximumFractionDigits: 1 })} kW`
}

/** Where the power goes now: a few numbers, no dashboard. */
export function EnergyNow() {
  const tick = useTick(15_000)
  const { data } = useLoad<Energy>('energy', tick)
  if (!data || (!data.flow && !data.top.length)) return null
  const f = data.flow
  const u = f?.unit ?? null
  // the meters of the flow are its totals, not consumers
  const flowing = new Set(f?.nodes.map((n) => n.uuid))
  const top = data.top.filter((m) => m.power > 0 && !flowing.has(m.uuid)).slice(0, 3)
  return (
    <Section
      title="Energy now"
      end={
        <Link to="/energy" className="lk">
          Open
        </Link>
      }
    >
      <div className="card en">
        {f && (
          <div className="enf">
            {f.consumption != null && (
              <span>
                <small className="m">House</small>
                <b>{power(f.consumption, u)}</b>
              </span>
            )}
            {f.production != null && (
              <span>
                <small className="m">Solar</small>
                <b>{power(f.production, u)}</b>
              </span>
            )}
            {f.grid != null && (
              <span>
                <small className="m">{f.grid < 0 ? 'To the grid' : 'From the grid'}</small>
                <b>{power(Math.abs(f.grid), u)}</b>
              </span>
            )}
            {f.battery_soc != null && (
              <span>
                <small className="m">Battery</small>
                <b>{Math.round(f.battery_soc)}%</b>
              </span>
            )}
          </div>
        )}
        {top.length > 0 && (
          <div className="ent">
            {top.map((m) => (
              <Link key={m.uuid} to={`/control/${m.uuid}`} className="kv">
                <span>{m.name}</span>
                <b>{power(m.power, m.unit)}</b>
              </Link>
            ))}
          </div>
        )}
      </div>
    </Section>
  )
}

/** In kilowatt, whatever the unit. */
const kw = (v: number, unit: string | null) => (unit?.toLowerCase() === 'w' ? v / 1000 : v)

/** Where the power flows now, as a picture. A line moves toward where the power goes. */
function FlowPicture({ f }: { f: Flow }) {
  const u = f.unit
  const line = (d: string, v: number | null, color: string, back = false) => {
    if (v == null) return null
    const size = Math.abs(kw(v, u))
    const moves = size > 0.02
    // more power moves faster
    const style = { stroke: color, '--d': `${Math.max(0.3, Math.min(2.5, 0.9 / Math.max(size, 0.1))).toFixed(2)}s` } as React.CSSProperties
    return <path d={d} className={moves ? (back ? 'go back' : 'go') : ''} style={style} />
  }
  const node = (x: number, y: number, label: string, v: number | null, color: string) =>
    v == null ? null : (
      <g>
        <circle cx={x} cy={y} r="34" style={{ stroke: color }} />
        <text x={x} y={y + 5}>
          {power(Math.abs(v), u)}
        </text>
        <text className="l" x={x} y={y + 52}>
          {label}
        </text>
      </g>
    )
  const charging = f.battery_direction === 'charging'
  const said = [
    f.consumption != null && `the house uses ${power(f.consumption, u)}`,
    f.production != null && `solar makes ${power(f.production, u)}`,
    f.grid != null && `${power(Math.abs(f.grid), u)} ${f.grid < 0 ? 'to' : 'from'} the grid`,
    f.battery != null && `battery ${power(Math.abs(f.battery), u)}`,
  ].filter(Boolean)
  return (
    <svg className="flow" viewBox="0 0 360 290" role="img" aria-label={`Power now: ${said.join(', ')}`}>
      {line('M180 80L180 186', f.production, 'var(--pv)')}
      {line('M84 150L150 200', f.grid, 'var(--grid)', (f.grid ?? 0) < 0)}
      {line('M276 150L210 200', f.battery, 'var(--bat)', charging)}
      {node(180, 44, 'Solar', f.production, 'var(--pv)')}
      {node(54, 130, f.grid != null && f.grid < 0 ? 'To the grid' : 'From the grid', f.grid, 'var(--grid)')}
      {node(306, 130, f.battery_soc != null ? `Battery ${Math.round(f.battery_soc)}%` : 'Battery', f.battery, 'var(--bat)')}
      {node(180, 222, 'House', f.consumption, 'var(--acc)')}
    </svg>
  )
}

/** Where the power comes from and where it goes. */
export function EnergyPage() {
  const tick = useTick(5000)
  const { data, error } = useLoad<Energy>('energy', tick)
  const f = data?.flow
  const flowing = new Set(f?.nodes.map((n) => n.uuid))
  const meters = data?.top.filter((m) => !flowing.has(m.uuid)) ?? []
  const most = Math.max(...meters.map((m) => Math.abs(kw(m.power, m.unit))), 0.001)
  return (
    <>
      <div>
        <h1>Energy</h1>
        <p className="m">Where the power comes from and where it goes, now</p>
      </div>
      {!data && <Wait error={error} />}
      {data && !f && !meters.length && <p className="m">This house has no Energy Flow Monitor and no meters.</p>}
      <div className="cols">
        {f && (
          <Section title="Now">
            <div className="card pad">
              <FlowPicture f={f} />
            </div>
          </Section>
        )}
        {meters.length > 0 && (
          <Section title="Meters">
            <div className="card">
              {meters.map((m) => (
                <Link key={m.uuid} to={`/control/${m.uuid}`} className="row mt">
                  <div>
                    <b>{m.name}</b>
                    <span className="bar">
                      <i style={{ width: `${(Math.abs(kw(m.power, m.unit)) / most) * 100}%` }} />
                    </span>
                  </div>
                  <span className="tn">{power(m.power, m.unit)}</span>
                </Link>
              ))}
            </div>
          </Section>
        )}
      </div>
    </>
  )
}
