/** A device a search found. */
export interface Found {
  serial: string
  kind: string
  /** The name it reports */
  name: string | null
  /** What found it */
  via: string
  /** What it can be given besides a name and a description */
  takes: ('room' | 'place' | 'switchboard' | 'row' | 'column')[]
  /** Why it should not replace the old device */
  against: string | null
}

/** The search on the server, and the pairing after it. */
export interface Job {
  id: number
  step: 'idle' | 'searching' | 'pairing' | 'done'
  /** What it searches on right now */
  on: string | null
  /** The seconds until the search ends */
  left: number
  found: Found[]
  /** The device that is to be replaced */
  replaces: string | null
  error: string | null
  warnings: string[]
  done: { uuid: string; name: string; kind: string; serial: string; replaced: string | null } | null
}

export interface Fields {
  name: string
  room: string
  place: string
  description: string
  switchboard: string
  row: string
  column: string
}

export const EMPTY: Fields = { name: '', room: '', place: '', description: '', switchboard: '', row: '', column: '' }

export const runs = (j: Job | undefined) => j?.step === 'searching' || j?.step === 'pairing'

/** What the server is told: only what the device takes and somebody filled in. */
export function told(found: Found, f: Fields): Record<string, string | number> {
  const out: Record<string, string | number> = {}
  const board = found.takes.includes('switchboard') && f.switchboard.trim()
  for (const key of ['name', 'description', 'room', 'place', 'switchboard'] as const) {
    const given = f[key].trim()
    if (given && (key === 'name' || key === 'description' || found.takes.includes(key))) out[key] = given
  }
  for (const key of ['row', 'column'] as const) if (board && f[key] && found.takes.includes(key)) out[key] = Number(f[key])
  return out
}

/** The devices that fit first, then the others. */
export const sorted = (found: Found[]) => ({ fit: found.filter((f) => !f.against), other: found.filter((f) => f.against) })

export const ends = (left: number) => (left > 90 ? `Ends in ${Math.round(left / 60)} minutes` : left > 0 ? `Ends in ${left} seconds` : 'Ending')

export const pageOf = (base: string, f: Found) => `${base}#${encodeURIComponent(f.serial)}`
