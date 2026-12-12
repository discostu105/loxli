import { DAYS, dayText, hm, week } from './autos'

/** Which time to change. */
export type MoveEdit = { kind: 'pulse'; uuid: string } | { kind: 'schedule'; id: string; line: number; time: number; end: boolean }

/** The blind moves at a time of day. */
export interface Move {
  /** Minutes since midnight. None: it follows the sun */
  at: number | null
  sun: 'sunrise' | 'sunset' | null
  does: 'open' | 'close' | 'shade'
  /** Of the schedule's line; none for every day */
  days: string[]
  /** The timer or pulse */
  by: string
  uuid: string
  /** The central block in between */
  via: string | null
  /** What else moves with it */
  also: string[]
  edit: MoveEdit | null
  min: number
  max: number
}

/** What moves the blind at no time of day. */
export interface Other {
  kind: 'sun' | 'rule' | 'timer' | 'pulse' | 'input'
  uuid: string
  name: string
  key: string | null
  logic: boolean
}

export interface DayView {
  editable: boolean
  moves: Move[]
  others: Other[]
  /** Sunrise and sunset today, in Unix seconds */
  sun: [number, number] | null
}

/** Sunrise and sunset as minutes of the day, on this device's clock. */
export function sunOf(sun: [number, number] | null): { rise: number; set: number } | undefined {
  if (!sun) return
  const [rise, set] = sun.map((ts) => {
    const d = new Date(ts * 1000)
    return d.getHours() * 60 + d.getMinutes()
  })
  // a clock in another part of the world would put the night in the middle
  return rise < set ? { rise, set } : undefined
}

/** The day of the week of a date, as schedules name it. */
export const dayOf = (d: Date) => DAYS[(d.getDay() + 6) % 7]

/** Whether the days of the week differ: only then somebody has to pick one. */
export const byDay = (moves: Move[]) => moves.some((m) => m.days.length > 0 && week(m.days).days.length < 7)

/** When a move happens on a day of the week, in minutes. None: not on that day, or nobody knows when. */
export function timeOn(m: Move, day: string, sun?: { rise: number; set: number }): number | undefined {
  if (m.days.length && !week(m.days).days.includes(day)) return
  if (m.at !== null) return m.at
  return m.sun && sun ? sun[m.sun === 'sunrise' ? 'rise' : 'set'] : undefined
}

export const STEP = 5

/** The time under a finger: `x` is 0 to 1 across the day. In steps, and no further than the time can go. */
export function timeAt(x: number, min: number, max: number): number {
  const lo = Math.ceil(min / STEP) * STEP
  const hi = Math.floor(max / STEP) * STEP
  const at = Math.round((x * 1440) / STEP) * STEP
  // a range without a step in it
  return lo > hi ? min : Math.min(hi, Math.max(lo, at))
}

/**
 * Where labels of one width go so that none covers another: for each centre,
 * its left edge and its row. All stay within `width`.
 */
export function place(centres: number[], label: number, width: number, gap = 4): { left: number; row: number }[] {
  const out: { left: number; row: number }[] = []
  const rows: number[] = []
  const order = centres.map((c, i) => [c, i]).sort((a, b) => a[0] - b[0])
  for (const [c, i] of order) {
    const left = Math.max(0, Math.min(width - label, c - label / 2))
    let row = rows.findIndex((end) => end + gap <= left)
    if (row < 0) row = rows.length
    rows[row] = left + label
    out[i] = { left, row }
  }
  return out
}

const DOES = { open: 'Opens', close: 'Closes', shade: 'Closes with the slats open' }

/** The title of a time. */
export const titleOf = (m: Move) => `When it ${DOES[m.does].toLowerCase()}`

export const doesText = (m: Move) => DOES[m.does]

/** What happens when, in words. */
export function whenText(m: Move, sun?: { rise: number; set: number }): string {
  if (m.at !== null) return `${DOES[m.does]} at ${hm(m.at)}`
  const today = m.sun && sun ? `, ${hm(sun[m.sun === 'sunrise' ? 'rise' : 'set'])} today` : ''
  return `${DOES[m.does]} at ${m.sun}${today}`
}

/** What says so, and on which days. */
export function byText(m: Move): string {
  const by = m.via ? `${m.by}, through ${m.via}` : m.by
  return m.days.length ? `${by}. ${dayText(m.days)}` : by
}

/** What else a change moves. */
export function alsoText(m: Move): string | undefined {
  if (!m.also.length) return
  const last = m.also[m.also.length - 1]
  const names = m.also.length > 1 ? `${m.also.slice(0, -1).join(', ')} and ${last}` : last
  return `This also moves ${names}.`
}
