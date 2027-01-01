// All the hardware as a tree: filtering it, counting in it, and as a table.

import { fold, type Device } from './model'

export interface Use {
  uuid: string
  title: string
  page?: string
  room?: string
  device?: string
}

/** As /api/hardware sends it. */
export interface Node {
  level: 'group' | 'device' | 'port'
  title: string
  uuid?: string
  type?: string
  function?: string
  room?: string
  status?: Device['status']
  serial?: string
  firmware?: string
  older_firmware?: boolean
  /** What it is connected to, where the tree does not show it */
  through?: string
  /** It has a page */
  listed?: boolean
  connector?: string
  output?: boolean
  system?: boolean
  in_app?: boolean
  /** Something is meant to be wired to it, and nothing is */
  unused?: boolean
  uses?: Use[]
  children?: Node[]
}

export interface Hardware {
  tree: Node[]
  /** The headings */
  functions: Record<string, string>
  /** Why there is no status */
  no_status: string | null
}

export type By = 'connection' | 'room' | 'function' | 'table'
export type Only = 'problems' | 'unused' | 'older'

export const isBad = (n: Node) => !!n.status && n.status !== 'ok'

export function walk(nodes: Node[], f: (n: Node) => void) {
  for (const n of nodes) {
    f(n)
    walk(n.children ?? [], f)
  }
}

/** What matches, and what it is in. What is in a match matches too. */
export function filtered(nodes: Node[], query: string, only: Only | undefined, functions: Record<string, string>): Node[] {
  const words = fold(query).split(/\s+/).filter(Boolean)
  if (!words.length && !only) return nodes
  const keep = (nodes: Node[], around: string, good: boolean): Node[] =>
    nodes.flatMap((n) => {
      const text = `${around} ${fold([n.title, n.type, n.room, n.serial, n.connector, n.through, n.function && functions[n.function]].filter(Boolean).join(' '))}`
      const fits = n.level !== 'device' ? good : only === 'problems' ? isBad(n) : only === 'older' ? !!n.older_firmware : true
      const children = keep(n.children ?? [], text, fits)
      const match = n.level !== 'group' && fits && words.every((w) => text.includes(w)) && (only !== 'unused' || !!n.unused)
      return match || children.length ? [{ ...n, children }] : []
    })
  return keep(nodes, '', !only || only === 'unused')
}

/** How many there are. A device that is in several rooms counts once. */
export function counts(nodes: Node[]) {
  const devices = new Map<string, Node>()
  const c = { devices: 0, problems: 0, older: 0, unused: 0 }
  walk(nodes, (n) => {
    if (n.level === 'device') devices.set(n.uuid ?? `${n.title} ${n.serial}`, n)
    if (n.unused) c.unused++
  })
  for (const n of devices.values()) {
    c.devices++
    if (isBad(n)) c.problems++
    if (n.older_firmware) c.older++
  }
  return c
}

const WORDS: [string, string][] = [
  ['relay', 'relays'],
  ['light output', 'light outputs'],
  ['key', 'keys'],
  ['input', 'inputs'],
  ['output', 'outputs'],
]

/** `2 relays, 6 keys, 6 inputs` */
export function inAndOut(n: Node): string {
  const many = WORDS.map(() => 0)
  for (const p of n.children ?? []) {
    if (p.level !== 'port' || p.system) continue
    many[p.function === 'relay' ? 0 : p.function === 'light' ? 1 : p.output ? 4 : p.function === 'key' ? 2 : 3]++
  }
  return many.flatMap((c, i) => (c ? [`${c} ${WORDS[i][c === 1 ? 0 : 1]}`] : [])).join(', ')
}

/** The names of what uses it, each once. */
export const usedBy = (n: Node) => [...new Set(n.uses?.map((u) => u.title))]

export interface Line {
  device: string
  model: string
  through: string
  port: string
  connector: string
  function: string
  room: string
  used: string
  status: string
  firmware: string
  serial: string
  unused: boolean
  uuid?: string
  /** The device */
  of?: Node
}

/** One line per input or output, and one for each device without any. */
export function lines(nodes: Node[], functions: Record<string, string>): Line[] {
  const out: Line[] = []
  const line = (d: Node | undefined, p: Node | undefined, path: string[]): Line => ({
    device: d?.title ?? '',
    model: d?.type ?? '',
    through: path.join(' › '),
    port: p?.title ?? '',
    connector: p?.connector ?? '',
    function: functions[(p ?? d)?.function ?? ''] ?? '',
    room: p?.room ?? d?.room ?? '',
    used: p ? usedBy(p).join('; ') : '',
    status: d?.status ?? '',
    firmware: d?.firmware ?? '',
    serial: d?.serial ?? '',
    unused: !!p?.unused,
    uuid: (p ?? d)?.uuid,
    of: d,
  })
  const visit = (nodes: Node[], d: Node | undefined, path: string[], above: string[]) => {
    for (const n of nodes) {
      const children = n.children ?? []
      if (n.level === 'port') out.push(line(d, n, path))
      // its name says how the inputs and outputs in it are connected
      else if (n.level === 'group') visit(children, d, path, [...above, n.title])
      else {
        if (!children.length) out.push(line(n, undefined, above))
        // everything is in the Miniserver
        visit(children, n, above, n.type === 'Miniserver' ? above : [...above, n.title])
      }
    }
  }
  visit(nodes, undefined, [], [])
  return out
}

export const COLUMNS: [keyof Line & string, string][] = [
  ['device', 'Device'],
  ['port', 'Input or output'],
  ['function', 'Function'],
  ['room', 'Room'],
  ['used', 'Used by'],
  ['status', 'Status'],
  ['model', 'Model'],
  ['through', 'Connected to'],
  ['firmware', 'Firmware'],
  ['serial', 'Serial number'],
]

/** Sorted by a column, numbers in it by their value, empty ones last. */
export function sorted(lines: Line[], by: keyof Line, down: boolean): Line[] {
  const way = down ? -1 : 1
  return [...lines].sort((a, b) => {
    const [x, y] = [String(a[by] ?? ''), String(b[by] ?? '')]
    return Number(!x) - Number(!y) || way * x.localeCompare(y, undefined, { numeric: true })
  })
}

export function csv(lines: Line[]): string {
  // a spreadsheet would run a name that looks like a formula
  const safe = (s: string) => (/^[=+\-@\t\r]/.test(s) ? `'${s}` : s)
  const field = (s: string) => (/[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s)
  const row = (cells: string[]) => cells.map((c) => field(safe(c))).join(',')
  return [row(COLUMNS.map((c) => c[1])), ...lines.map((l) => row(COLUMNS.map(([k]) => String(l[k] ?? ''))))].join('\r\n') + '\r\n'
}
