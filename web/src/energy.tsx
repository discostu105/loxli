import { useLoad } from './api'
import { useTick } from './system'
import { Link, Section } from './ui'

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
    <Section title="Energy now">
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
