/** Looking after the Miniserver: what the server sends, and its words. */

export interface Message {
  uuid: string
  /** `confirmed`: seen, and the cause is still there */
  state: 'open' | 'confirmed' | 'past'
  /** 1 info, 2 warning, 3 important, 4 critical */
  severity: number
  name: string
  title: string
  text: string
  /** The UUIDs of what it is about */
  about: string[]
  place: string | null
  time: string | null
  times: number
  /** The one of `actions` that confirms it */
  confirm: number | null
  actions: { id: number; title: string }[]
  help: string | null
}

export interface Job {
  id: number
  kind: 'backup' | 'update' | 'restart'
  running: boolean
  step: string
  /** From 0 to 1, when known */
  part: number | null
  can_stop: boolean
  /** Unix seconds */
  ended: number | null
  done: string | null
  notes: string[]
  error: string | null
}

export interface Check {
  at: string
  current: string
  new: string | null
  /** Loxone did not say what the newest is */
  unclear: boolean
  main: boolean
  /** The version Remote Connect needs, and from when */
  remote: [string, string] | null
}

export interface Backup {
  name: string
  /** Unix seconds */
  created: number | null
  firmware: string | null
  files: number
  bytes: number
  broken: boolean
  incomplete: boolean
}

export const updateText = (c: Check): string =>
  c.new ? `Firmware ${c.new} is out. You have ${c.current}.` : c.unclear ? 'Loxone did not say which firmware is the newest.' : `${c.current} is the newest firmware.`

/** How it ended is news for an hour. */
export const ended = (j: Job, now = Date.now()): boolean => !j.running && j.ended !== null && now / 1000 - j.ended < 3600

/** `157600000` as `158 MB`. */
export function size(bytes: number): string {
  const mb = bytes / 1e6
  if (mb >= 1000) return `${(mb / 1000).toLocaleString(undefined, { maximumFractionDigits: 1 })} GB`
  return mb >= 10 ? `${Math.round(mb).toLocaleString()} MB` : `${mb.toLocaleString(undefined, { maximumFractionDigits: 1 })} MB`
}

/** A time (unix seconds, `2026-12-25T18:00` or `2026-12-25 18:00:00`) or a day: today only with the
 * time. */
export function stamp(at: number | string, now = new Date()): string {
  const day = typeof at === 'string' && at.length === 10
  const d = new Date(typeof at === 'number' ? at * 1000 : day ? `${at}T00:00` : at.replace(' ', 'T'))
  const time = d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })
  if (!day && d.toDateString() === now.toDateString()) return `today, ${time}`
  const date = d.toLocaleDateString(undefined, { day: 'numeric', month: 'long', year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' })
  return day ? date : `${date}, ${time}`
}
