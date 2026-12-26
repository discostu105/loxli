/** Something the members of a group may do on the Miniserver. */
export interface Right {
  /** As the source has it */
  word: string
  /** To follow "Members may" */
  name: string
  help?: string
  /** Why to think twice */
  warning?: string
  /** Its name in Loxone Config */
  label: string
  /** About looking after the Miniserver, not about using the house */
  care: boolean
  /** The right that brings it along */
  with?: string
  /** Members can be forbidden it and still have that other right */
  deniable?: boolean
}

/** A group, as the program has it with the draft. */
export interface UserGroup {
  uuid: string
  name: string
  description: string
  rights: string[]
  /** What members never may, even when another group lets them */
  denies: string[]
  silent: boolean
  /** Members may do everything */
  everything: boolean
  /** It comes with every Miniserver */
  built_in: boolean
  draft?: 'new' | 'changed'
}

/** What the form of a group holds. */
export type GroupForm = Pick<UserGroup, 'name' | 'description' | 'rights' | 'denies' | 'silent'>

export const NEW: GroupForm = { name: '', description: '', rights: ['apps'], denies: [], silent: false }

export const formOf = ({ name, description, rights, denies, silent }: UserGroup): GroupForm => ({ name, description, rights, denies, silent })

const lower = (s: string) => s.charAt(0).toLowerCase() + s.slice(1)

/** What members may do, in a sentence for the list. */
export function may(g: UserGroup, all: Right[]): string {
  if (g.everything) return 'Members are administrators: they may do everything'
  // what comes along with another right says nothing new
  const own = all.filter((r) => g.rights.includes(r.word) && !(r.with && g.rights.includes(r.with)))
  return own.length ? `Members may ${own.map((r) => lower(r.name)).join(', ')}` : 'Gives no rights on the Miniserver'
}

/** Whether another ticked right brings this one along. */
export const comesAlong = (form: GroupForm, list: 'rights' | 'denies', r: Right) =>
  !!r.with && [r.with, r.word].every((w) => form[list].includes(w)) && !(list === 'denies' && r.deniable)

/** The lists after a tick. Nothing is in both, and a right takes along what
 * comes with it. */
export function tick(form: GroupForm, list: 'rights' | 'denies', word: string, on: boolean, all: Right[]): GroupForm {
  const other = list === 'rights' ? 'denies' : 'rights'
  const parts = all.filter((r) => r.with && !r.deniable)
  const along = [word, ...parts.filter((r) => r.with === word).map((r) => r.word)]
  // allowing a part forbids the whole no longer, and the other way round
  const whole = parts.filter((r) => r.word === word).map((r) => r.with)
  const rest = form[list].filter((w) => !along.includes(w))
  const next = on ? { ...form, [list]: [...rest, ...along], [other]: form[other].filter((w) => ![...along, ...whole].includes(w)) } : { ...form, [list]: rest }
  const more = all.filter((r) => r.with && r.deniable && next.rights.includes(r.with) && ![...next.rights, ...next.denies].includes(r.word))
  return { ...next, rights: [...next.rights, ...more.map((r) => r.word)] }
}

const key = (f: GroupForm) => JSON.stringify([f.name.trim(), f.description.trim(), [...f.rights].sort(), [...f.denies].sort(), f.silent])

export const sameForm = (a: GroupForm, b: GroupForm) => key(a) === key(b)
