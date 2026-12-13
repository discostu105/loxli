/** Recorded values of a control, as `/api/curve` sends them. */
export interface CurveData {
  names: string[]
  points: { t: string; v: number[] }[]
}

/** A point of one series: minutes since the start of the period, and its value. */
export interface Point {
  x: number
  y: number
  t: string
}

/** `2026-12-12 13:45:00` → a Date in local time. */
export const parseTime = (t: string) => new Date(t.replace(' ', 'T'))

/** The day before or after `day` (YYYY-MM-DD), or the month before or after (YYYY-MM). */
export function shift(period: string, by: number): string {
  const [y, m, d] = period.split('-').map(Number)
  if (d === undefined) {
    const at = new Date(y, m - 1 + by, 1)
    return `${at.getFullYear()}-${String(at.getMonth() + 1).padStart(2, '0')}`
  }
  const at = new Date(y, m - 1, d + by)
  return `${at.getFullYear()}-${String(at.getMonth() + 1).padStart(2, '0')}-${String(at.getDate()).padStart(2, '0')}`
}

export function today(): string {
  return shift(new Date().toLocaleDateString('sv-SE'), 0)
}

/** The start and length of a period, in milliseconds. */
export function span(period: string): { from: number; length: number } {
  const from = parseTime(period.length === 7 ? `${period}-01 00:00:00` : `${period} 00:00:00`).getTime()
  const to = parseTime(period.length === 7 ? `${shift(period, 1)}-01 00:00:00` : `${shift(period, 1)} 00:00:00`).getTime()
  return { from, length: to - from }
}

/** One series, placed in its period (0 to 1), without values that are not numbers. */
export function series(data: CurveData, n: number, period: string): Point[] {
  const { from, length } = span(period)
  return data.points
    .map((p) => ({ x: (parseTime(p.t).getTime() - from) / length, y: p.v[n], t: p.t }))
    .filter((p) => Number.isFinite(p.y) && p.x >= 0 && p.x <= 1)
}

export interface Summary {
  low: Point
  high: Point
  average: number
  last: Point
}

export function summary(points: Point[]): Summary | undefined {
  if (!points.length) return undefined
  let low = points[0]
  let high = points[0]
  let sum = 0
  for (const p of points) {
    if (p.y < low.y) low = p
    if (p.y > high.y) high = p
    sum += p.y
  }
  return { low, high, average: sum / points.length, last: points[points.length - 1] }
}

/** A range around the values with some room, never empty. */
export function range(points: Point[]): [number, number] {
  const s = summary(points)
  if (!s) return [0, 1]
  const pad = (s.high.y - s.low.y) * 0.08 || Math.abs(s.high.y) * 0.1 || 1
  return [s.low.y - pad, s.high.y + pad]
}

/** Where the marks of the time axis go (0 to 1) and what they say. */
export function ticks(period: string): { x: number; label: string }[] {
  if (period.length === 7) {
    const { from, length } = span(period)
    const days = Math.round(length / 86_400_000)
    return [1, 8, 15, 22, 29]
      .filter((d) => d <= days)
      .map((d) => ({ x: (from + (d - 1) * 86_400_000 - from) / length, label: String(d) }))
  }
  return [0, 6, 12, 18].map((h) => ({ x: h / 24, label: `${String(h).padStart(2, '0')}:00` }))
}

/** Which climate sensor comes first in a room: temperature, humidity, CO2,
 * then the rest. By the unit of its format. */
export function climateRank(format: string | null): number {
  const f = format ?? ''
  if (f.includes('°')) return 0
  if (f.includes('%%')) return 1
  if (/ppm/i.test(f)) return 2
  return 3
}
