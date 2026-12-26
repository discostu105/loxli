export interface Action {
  id: string
  does: string
  also: [string, string][]
}

export interface Target {
  uuid: string
  name: string
  room: string | null
  kind: 'light' | 'blind' | 'switch' | 'central'
  actions: Action[]
}

export interface Doing {
  target: string
  name: string
  room: string | null
  action: string
  does: string
  also: [string, string][]
  editable: boolean
}

export interface Key {
  uuid: string
  name: string
  /** The touch point of a Touch, 1 to 5 */
  at?: number
  /** The tile of a panel with a display */
  tile?: number
  acts: Doing[]
  /** `tile`: what the panel does itself, which changes with the tile */
  logic: { uuid: string; name: string; to?: string[]; tile?: boolean }[]
}

/** What a tile does itself: on a tap, and on the arrows while it is chosen. */
export interface Func {
  slot: string
  title: string
  command: string | null
  does: string
  /** The blocks it is for; none: all of its kind that the panel reaches */
  to: string[]
  names: string[]
}

export interface Tile {
  index: number
  x: number
  y: number
  w: number
  h: number
  functions: Func[]
}

export interface Linked {
  uuid: string
  name: string
  room: string | null
  type: string
}

export interface Flex {
  kind: 'flex'
  uuid: string
  /** Width and height of the face, in the unit of the tiles */
  size: number
  picture: boolean
  tiles: Tile[]
  /** What its tiles can control */
  linked: Linked[]
  /** Other panels with the same tiles in the source */
  shared: string[]
  /** Why the tiles cannot change here */
  fixed?: string
}

/** How a panel looks on the wall, where the program tells. */
export type Face = { kind: 'touch' } | { kind: 'buttons' } | Flex

export interface Panel {
  id: string
  name: string
  room: string | null
  keys: Key[]
  face?: Face
}

/** Something a tile can be told to do. */
export interface Command {
  command: string
  does: string
  /** The types of blocks it is for; none: loxli does not know */
  types: string[]
}

export interface Switches {
  panels: Panel[]
  targets: Target[]
  commands: Command[]
  /** The parts that the draft changes, as `address` says it */
  changed?: string[]
}

/** A name, with its room unless that says nothing new. */
export function full(x: { name: string; room: string | null }, room?: string | null): string {
  return !x.room || x.room === room || x.name.toLowerCase().includes(x.room.toLowerCase()) ? x.name : `${x.name}, ${x.room}`
}

/** What a key does, a line for each. */
export function lines(k: Key, room?: string | null): string[] {
  const acts = k.acts.map((a) => [`${full(a, room)}: ${a.does}`, ...a.also.map(([when, does]) => `${when.toLowerCase()}: ${does}`)].join('; '))
  acts.push(...k.logic.filter((l) => l.tile).map((l) => l.name))
  if (k.logic.some((l) => !l.tile)) acts.push(acts.length ? 'Also goes through logic' : 'Goes through logic')
  return acts.length ? acts : ['Nothing']
}

export const inUse = (p: Panel) => p.keys.some((k) => k.acts.length || k.logic.length)

/** The targets that fit what somebody types, those of the room first. */
export function pick<T extends { name: string; room: string | null }>(targets: T[], query: string, room: string | null): T[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  return targets
    .filter((t) => words.every((w) => `${t.name} ${t.room ?? ''}`.toLowerCase().includes(w)))
    .sort((a, b) => Number(b.room === room) - Number(a.room === room) || (a.room ?? '').localeCompare(b.room ?? '') || a.name.localeCompare(b.name))
}

export const upper = (s: string) => s[0].toUpperCase() + s.slice(1)

// ── The switch as it looks ────────────────────────────────────────────────────

/** A part of a switch: a key, a tile, or a tile with its key. */
export interface Part {
  panel: Panel
  key?: Key
  tile?: Tile
}

export const flexOf = (p: Panel): Flex | undefined => (p.face?.kind === 'flex' ? p.face : undefined)

/** The parts of a panel with tiles: each tile with its key, then the keys without a tile. */
export function parts(panel: Panel): Part[] {
  const flex = flexOf(panel)
  if (!flex) return panel.keys.map((key) => ({ panel, key }))
  const tiles = [...flex.tiles].sort((a, b) => a.index - b.index)
  const tiled = tiles.map((tile) => ({ panel, tile, key: panel.keys.find((k) => k.tile === tile.index) }))
  const rest = panel.keys.filter((k) => !tiles.some((t) => t.index === k.tile))
  return [...tiled, ...rest.map((key) => ({ panel, key }))]
}

/** What a part is called. A tile without a key has the number the source knows it by. */
export const partName = ({ key, tile }: Part): string => key?.name ?? `Tile ${tile?.index}`

/** What a part does, a line for each. */
export function partLines({ panel, key, tile }: Part): string[] {
  if (key) return lines(key, panel.room)
  const own = tile?.functions.filter((f) => f.command).map((f) => `${f.title}: ${f.names.length ? `${f.names.join(', ')}, ` : ''}${f.does}`)
  return own?.length ? own : ['Nothing']
}

/** A part for somebody who cannot see the drawing. */
export const spoken = (p: Part): string => `${partName(p)}: ${partLines(p).join('. ')}`

/**
 * Where a link finds a part: `#<key>` for a key or the tile of a key,
 * `#<panel>/<tile>` for a tile by its number, `#<panel>` for a whole switch.
 */
export function address({ panel, key, tile }: Part): string {
  return `#${key ? key.uuid : tile ? `${panel.id}/${tile.index}` : panel.id}`
}

/** The part a link asks for, among these panels. */
export function wanted(panels: Panel[], hash: string): Part | undefined {
  const [id, n] = decodeURIComponent(hash.replace(/^#/, '')).split('/')
  if (!id) return
  for (const panel of panels) {
    const all = parts(panel)
    if (panel.id === id) return n === undefined ? { panel } : all.find((p) => String(p.tile?.index) === n)
    const part = n === undefined && all.find((p) => p.key?.uuid === id)
    if (part) return part
  }
}

/** A command in words; one that loxli does not know, as it is written. */
export function commandText(c: Command): string {
  const kind = c.types.includes('AutoJalousie') ? 'Blind' : c.types.includes('LightController2') ? 'Light' : ''
  return kind && c.does !== 'a function of the panel' ? `${kind}: ${c.does}` : c.command
}

/** The blocks within a panel's reach that a command is for. */
export const reach = (c: Command | undefined, linked: Linked[]): Linked[] => linked.filter((l) => c?.types.includes(l.type))

/** A function of a tile, as somebody chose it. */
export interface Chosen {
  slot: string
  command: string | null
  to: string[]
}

/** A function with another command: it stays for the blocks the new command is for too. */
export function choose(f: Chosen, command: string | null, commands: Command[], linked: Linked[]): Chosen {
  const fit = reach(
    commands.find((c) => c.command === command),
    linked,
  )
  return { slot: f.slot, command, to: command ? f.to.filter((u) => fit.some((l) => l.uuid === u)) : [] }
}

/** The functions that are not as the tile has them: what a change sends. */
export function differ(tile: Tile, chosen: Chosen[]): Chosen[] {
  const same = (a: string[], b: string[]) => a.length === b.length && a.every((u) => b.includes(u))
  return chosen.filter((c) => {
    const f = tile.functions.find((f) => f.slot === c.slot)
    return !f || f.command !== c.command || (c.command !== null && !same(f.to, c.to))
  })
}

/** Where the five touch points of a Touch are, by their number. */
export const POINTS = ['', 'top left', 'top right', 'middle', 'bottom left', 'bottom right']
