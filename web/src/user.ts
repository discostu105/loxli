/** A user, as the list has them. */
export interface User {
  uuid: string
  name: string
  state: 'on' | 'off' | 'limited'
  admin: boolean
  /** loxli connects as this one */
  me: boolean
}

export interface Group {
  uuid: string
  name: string
  description: string
  /** What its members may do besides using the house */
  gives: 'nothing' | 'files' | 'users' | 'everything'
}

/** Why somebody has to stay as they are. */
export type Needed = 'loxli' | 'admin' | 'unknown' | null

export interface Person extends User {
  description: string
  /** `2026-12-24T18:00`, like the input fields */
  from: string | null
  until: string | null
  /** The time has passed */
  over: boolean
  deleted_at_end: boolean
  needed: Needed
  /** They come from another Miniserver */
  elsewhere: boolean
  no_password: boolean
  groups: (Group & { member: boolean; needed: Needed })[]
  tags: { name: string; id: string }[]
  code: boolean
  /** The Code Touches that can read a tag */
  readers: { uuid: string; name: string; room: string | null }[]
  /** Where the source names them */
  sets: string[]
}

/** When somebody gets in. */
export interface Access {
  on: 'on' | 'off' | 'limited'
  from: string
  until: string
}

export const accessOf = (p: Pick<Person, 'state' | 'from' | 'until'>): Access => ({ on: p.state, from: p.from ?? '', until: p.until ?? '' })

/** What the server is told. */
export const toldAccess = (a: Access) => (a.on === 'limited' ? { on: true, from: a.from || null, until: a.until || null } : { on: a.on === 'on', from: null, until: null })

/** Whether the times can be right: one of them is enough. */
export const fits = (a: Access) => a.on !== 'limited' || (!!(a.from || a.until) && !(a.from && a.until && a.from >= a.until))

export const same = (a: Access, b: Access) => JSON.stringify(toldAccess(a)) === JSON.stringify(toldAccess(b))

const STATE = { on: '', off: 'Disabled', limited: 'Only for a time' }

/** What is special about a user, below the name. */
export const about = (u: User) => [u.admin && 'Administrator', STATE[u.state], u.me && 'loxli connects as this user'].filter(Boolean).join(', ')

const moment = (s: string) => new Date(s).toLocaleString([], { day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' })

/** Whether somebody gets in, in a sentence. */
export function access(p: Pick<Person, 'state' | 'from' | 'until' | 'over'>): string {
  if (p.state === 'off') return 'Disabled: does not get in'
  if (p.state === 'on') return 'Gets in at any time'
  const span = [p.from && `from ${moment(p.from)}`, p.until && `until ${moment(p.until)}`].filter(Boolean).join(' ')
  return p.over ? `No longer gets in: the time ended on ${moment(p.until!)}` : `Gets in ${span}`
}

export const GIVES: Record<Group['gives'], string> = {
  nothing: '',
  files: 'Members also read the program of the Miniserver, with the hashes of everyone’s passwords.',
  users: 'Members also add, change and delete users.',
  everything: 'Members are administrators: they may do everything.',
}

/** Why something is not offered. */
export const KEPT: Record<Exclude<Needed, null>, string> = {
  loxli: 'loxli connects to the Miniserver as this user. It could lock itself out, so change the name, the password and the access in the Loxone app, and then in the settings of loxli.',
  admin: 'This is the last administrator who always gets in, so they cannot be disabled or deleted. Make somebody else an administrator first.',
  unknown: 'loxli does not find its own user in the list. It could lock itself out, so change the access of this user in the Loxone app.',
}
