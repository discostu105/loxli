/** Energy over time, as `/api/energy/history` sends it. */
import { parseTime, shift, span } from './curves'

export interface Sums {
  production: number | null
  consumption: number | null
  imported: number | null
  exported: number | null
  charged: number | null
  discharged: number | null
  /** The part of the consumption that did not come from the grid */
  own: number | null
}

export interface PowerPoint {
  t: string
  production: number | null
  consumption: number | null
  /** + import, − export */
  grid: number | null
  /** + charging, − discharging */
  battery: number | null
  /** Where the power the house used came from */
  from: { solar: number; battery: number; grid: number } | null
}

export interface History {
  /** Of the power; energy is in this unit times hours */
  unit: string | null
  days: ({ day: string } & Sums)[]
  total: Sums
  own_share: number | null
  self_use: number | null
  /** Only for a single day */
  power: PowerPoint[]
  /** Meters without readings over time */
  missing: string[]
}

/** A period: this many days, up to and with `until` (YYYY-MM-DD). */
export interface Period {
  days: number
  until: string
}

/** In kilowatt (hours), whatever the unit. */
export const kilo = (v: number, unit: string | null) => (unit?.toLowerCase() === 'w' ? v / 1000 : v)

/** Watt below a kilowatt, else kilowatt. */
export function power(v: number, unit: string | null): string {
  const k = kilo(v, unit)
  return Math.abs(k) < 1 ? `${Math.round(k * 1000)} W` : `${k.toLocaleString(undefined, { maximumFractionDigits: 1 })} kW`
}

export function energy(v: number, unit: string | null): string {
  const k = kilo(v, unit)
  return `${k.toLocaleString(undefined, { maximumFractionDigits: Math.abs(k) < 100 ? 1 : 0 })} kWh`
}

export const percent = (v: number) => `${Math.round(v)}%`

/** Whether `day` is in the period. */
export const within = (p: Period, day: string) => day <= p.until && day > shift(p.until, -p.days)

/** The period before or after. It never ends after `today`. */
export function step(p: Period, by: number, today: string): Period {
  const until = shift(p.until, by * p.days)
  return { ...p, until: until > today ? today : until }
}

/** Round marks from 0 up to at least `max`, at most four above 0. */
export function marks(max: number): number[] {
  if (!(max > 0)) return [0, 1]
  const ten = 10 ** Math.floor(Math.log10(max / 4))
  const by = [1, 2, 2.5, 5, 10].map((m) => m * ten).find((s) => s * 4 >= max * 0.999) ?? ten * 10
  const n = Math.ceil(max / by - 0.001)
  return Array.from({ length: n + 1 }, (_, i) => Number((i * by).toPrecision(6)))
}

/** The points of a day with where they are in it (0 to 1): the middle of their quarter hour. */
export function placed(power: PowerPoint[], day: string): (PowerPoint & { x: number })[] {
  const { from, length } = span(day)
  return power.map((p) => ({ ...p, x: Math.min(1, (parseTime(p.t).getTime() - from + 450_000) / length) }))
}

/** Neighbors that have a value. */
export function runs<T>(all: T[], has: (p: T) => boolean): T[][] {
  const out: T[][] = []
  let open = false
  for (const p of all) {
    if (!has(p)) open = false
    else if (open) out[out.length - 1].push(p)
    else {
      out.push([p])
      open = true
    }
  }
  return out
}

/** Which days get a label under them: all of a week, else every seventh, up to the last. */
export const labeled = (i: number, count: number) => count <= 7 || (count - 1 - i) % 7 === 0
