// What a block is connected to, and what a new one needs.

import { calledAlso } from './loxone'
import { fold } from './model'

/** Something at the other end of a connection. */
export interface End {
  /** Not there: logic that the source writes */
  uuid?: string
  key: string
  name: string
  kind?: string
  room?: string
  /** What it is on */
  device?: string
  /** Which of its inputs or outputs */
  port?: string
  /** Why it cannot be taken off here */
  fixed?: string
}

export interface Port {
  key: string
  name: string
  help?: string
  /** Few people look for it */
  more?: boolean
  /** The value that a connection replaces */
  value?: string
  /** Why nothing can be connected here */
  closed?: string
  ends?: End[]
}

/** What /api/connections says about a block. */
export interface Wires {
  editable: boolean
  inputs: Port[]
  outputs: Port[]
  /** What can go into it */
  adds?: { type: string; name: string }[]
  delete: { can: boolean; why?: string; also?: { uuid: string; name: string }[] }
}

export interface Link {
  from: string
  output: string
  to: string
  input: string
}

/** `in`: the block takes it. `out`: the block gives it. */
export type Side = 'in' | 'out'

export const portsOf = (w: Wires, side: Side) => (side === 'in' ? w.inputs : w.outputs)

/** The connection between a port of a block and one of another. */
export const link = (side: Side, uuid: string, key: string, other: string, otherKey: string): Link =>
  side === 'in' ? { from: other, output: otherKey, to: uuid, input: key } : { from: uuid, output: key, to: other, input: otherKey }

/** The port to start with. An input does something, so nobody picks it for the
 * person, unless there is only one. */
export function start(ports: Port[], side: Side): string {
  const open = ports.filter((p) => !p.closed)
  if (side === 'in') return open.length === 1 ? open[0].key : ''
  return (open.find((p) => !p.more) ?? open[0])?.key ?? ''
}

export interface Named {
  uuid: string
  name: string
  kind: string
  room?: string
  device?: string
}

/** Blocks with all the words. Those of the room come first. */
export function matching<T extends Named>(all: T[], query: string, room?: string): T[] {
  const words = fold(query).split(/\s+/).filter(Boolean)
  const near = (b: T) => Number(b.room !== undefined && b.room === room)
  return all
    .filter((b) => words.every((w) => fold(`${b.name} ${b.kind} ${b.room ?? ''} ${b.device ?? ''}`).includes(w)))
    .sort((a, b) => near(b) - near(a) || a.name.localeCompare(b.name, undefined, { numeric: true }) || a.kind.localeCompare(b.kind))
}

/** Something that a new block has to be told. */
export interface Need {
  key: string
  name: string
  help: string
  is: 'text' | 'number' | 'seconds' | 'mode' | 'date' | 'yes'
  value: string
}

/** A kind of block that can be created. */
export interface Kind {
  type: string
  name: string
  help: string
  group: string
  common?: boolean
  /** It goes on a page */
  page: boolean
  /** It can be in a room and a category */
  placed: boolean
  needs: Need[]
  /** What it can go into, when it has to */
  on?: { uuid: string; name: string }[]
  /** The kind that it goes into */
  into?: string
}

/** What /api/kinds says. */
export interface Kinds {
  kinds: Kind[]
  rooms: string[]
  categories: string[]
  pages: { title: string; rooms: string[] }[]
  new_page: boolean
  modes: { uuid: string; name: string }[]
}

/** Kinds with all the words in what they are called or do. Names count more. */
export function kindsFor(all: Kind[], query: string): Kind[] {
  const words = fold(query).split(/\s+/).filter(Boolean)
  const has = (text: string) => words.every((w) => fold(text).includes(w))
  const rank = (k: Kind) => (has(k.name) ? 0 : has(`${k.name} ${calledAlso(k.type)}`) ? 1 : 2)
  return all.filter((k) => has(`${k.name} ${calledAlso(k.type)} ${k.help} ${k.type}`)).sort((a, b) => rank(a) - rank(b))
}

/** The page where most of a room is. */
export const pageOf = (all: Kinds, room: string) => all.pages.find((p) => p.rooms.includes(room))?.title

/** What is typed for a new block. */
export interface Form {
  name: string
  on: string
  room: string
  category: string
  /** The title of a page */
  page: string
  /** The page is new */
  fresh: boolean
  values: Record<string, string>
}

/** What is still missing, or '' when the block can be made. */
export function missing(k: Kind, f: Form): string {
  if (!f.name.trim()) return 'Give it a name.'
  if (k.on && !f.on) return `Pick what it belongs to.`
  if (k.page && !f.page.trim()) return f.fresh ? 'Name the new page.' : 'Pick a page.'
  if (k.page && f.fresh && !f.room) return 'A new page needs a room.'
  const empty = k.needs.find((n) => n.is !== 'yes' && !f.values[n.key]?.trim())
  return empty ? `${empty.name} is missing.` : ''
}

/** The form as the server takes it. */
export const asked = (k: Kind, f: Form) => ({
  type: k.type,
  name: f.name,
  room: (k.placed && f.room) || null,
  category: (k.placed && f.category) || null,
  page: k.page ? f.page : null,
  new_page: k.page && f.fresh,
  on: k.on ? f.on : null,
  values: Object.fromEntries(k.needs.map((n) => [n.key, f.values[n.key] ?? ''])),
})
