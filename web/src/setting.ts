// What a setting of a block is, and its value in words.

import { hm, span } from './autos'

export type Content = boolean | number | string

export interface Setting {
  /** Its name in the source */
  key: string
  name: string
  /** What Loxone Config calls it */
  loxone?: string
  help?: string
  section: 'main' | 'place' | 'app' | 'record'
  kind: 'number' | 'switch' | 'choice' | 'text' | 'clock' | 'stars' | 'icon'
  unit: string
  min?: number
  max?: number
  /** The longest text */
  length?: number
  /** A text may be empty */
  empty?: boolean
  choices?: { value: Content; name: string }[]
  advanced?: boolean
  /** null: something loxli has no word for */
  value: Content | null
  default?: Content
  /** What the draft changes */
  was?: Content
  /** So many have it from one template */
  shared: number
  /** Logic decides it */
  connected?: boolean
  /** Only Loxone Config can change it */
  fixed?: boolean
}

export type Level = 'everywhere' | 'home' | 'away' | 'never'

export interface Person {
  kind: 'user' | 'group'
  name: string
}

export interface Right extends Person {
  level: Level
}

export interface Rights {
  own: Right[]
  /** From its room and its category */
  inherited: { uuid: string; kind: 'room' | 'category'; name: string; rights: Right[] }[]
  people: Person[]
  /** Groups that see everything */
  all: string[]
  editable: boolean
}

/** A block with its settings. */
export interface BlockView {
  uuid: string
  title: string
  /** What kind of block it is, in words */
  kind: string
  type: string
  purpose: string
  docs?: string
  room?: string
  /** Its name in the source */
  slug?: string
  settings: Setting[]
  facts: string[]
  rights?: Rights
  editable: boolean
}

export const LEVELS: [Level, string][] = [
  ['everywhere', 'Everywhere'],
  ['home', 'Only at home'],
  ['away', 'Only away from home'],
  ['never', 'Never'],
]

/** 0.1 + 0.2 is 0.3 */
export const round = (n: number) => Number(n.toFixed(6))

/** A value in words. */
export function shown(s: Setting, v: Content | null | undefined = s.value): string {
  if (v === null || v === undefined) return s.section === 'place' ? 'None' : 'Not set'
  const choice = s.choices?.find((c) => c.value === v)
  if (choice) return choice.name
  if (typeof v === 'boolean') return v ? 'On' : 'Off'
  if (s.kind === 'icon') return v === 'none' ? 'None of its own' : String(v).replaceAll('-', ' ')
  if (typeof v === 'string') return v || 'Empty'
  const n = round(v)
  if (s.kind === 'clock') return hm(n)
  if (s.kind === 'stars') return n ? `${n} of 10` : 'None'
  if (s.unit === 's') return span(n)
  return s.unit === '°' || s.unit === '%' ? `${n}${s.unit}` : `${n} ${s.unit}`.trim()
}

/** What a time is typed in: 90 s, 2 min, 2 h. */
export const TIMES: [string, number][] = [
  ['s', 1],
  ['min', 60],
  ['h', 3600],
]

export function timeUnit(seconds: number): string {
  const n = Math.abs(seconds)
  return n >= 7200 && n % 3600 === 0 ? 'h' : n >= 120 && n % 60 === 0 ? 'min' : 's'
}

/** What a number may be, in words. */
export function range(s: Setting): string {
  const say = (n: number) => shown(s, n)
  if (s.min !== undefined && s.max !== undefined) return `From ${say(s.min)} to ${say(s.max)}`
  if (s.min !== undefined) return `At least ${say(s.min)}`
  if (s.max !== undefined) return `At most ${say(s.max)}`
  return ''
}

/** Whether the setting takes it. */
export function fits(s: Setting, v: Content | undefined): v is Content {
  if (v === undefined) return false
  if (typeof v === 'number') return Number.isFinite(v) && (s.min === undefined || v >= s.min) && (s.max === undefined || v <= s.max)
  if (typeof v === 'string') return (!!s.empty || !!v.trim()) && (s.length === undefined || [...v].length <= s.length)
  return true
}

/** What somebody typed, as a number. */
export const typed = (text: string) => (text.trim() === '' ? NaN : Number(text.trim().replace(',', '.')))

/** What another setting does to this one. `value`: what it would be set to. */
export function noteOf(s: Setting, all: Setting[], value: Content | null | undefined = s.value): string | undefined {
  const off = all.find((x) => x.key === 'ManualTimeout')
  // a light has both, and the shorter one counts
  if (s.key !== 'MotionExtend' || !off || typeof value !== 'number' || typeof off.value !== 'number') return
  if (off.value > 0 && value > off.value) return `The light goes off after ${shown(off)} anyway: “${off.name}” is shorter.`
}
