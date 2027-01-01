import { describe, expect, it } from 'vitest'
import { counts, csv, filtered, inAndOut, lines, sorted, type Node } from './hardware'

const functions = { relay: 'Relays', key: 'Keys and touch', infrastructure: 'Extensions', safety: 'Smoke' }
const relay = (title: string, more: Partial<Node> = {}): Node => ({ level: 'port', title, uuid: title, function: 'relay', output: true, ...more })
const tree: Node[] = [
  {
    level: 'device',
    title: 'Home',
    uuid: 'ms',
    type: 'Miniserver',
    function: 'infrastructure',
    status: 'ok',
    children: [
      { level: 'group', title: 'Outputs', children: [relay('Q1', { uses: [{ uuid: 'l', title: 'Lamp' }, { uuid: 'l2', title: 'Lamp' }] })] },
      {
        level: 'device',
        title: 'Bridge',
        uuid: 'b',
        status: 'ok',
        children: [
          { level: 'device', title: 'Nano', uuid: 'n', room: 'Küche', status: 'offline', children: [relay('Relay 1', { unused: true }), { level: 'port', title: 'I1', uuid: 'i', function: 'key' }] },
          { level: 'device', title: 'Smoke', uuid: 's', status: 'ok', older_firmware: true },
        ],
      },
    ],
  },
]
const names = (nodes: Node[]): string[] => nodes.flatMap((n) => [n.title, ...names(n.children ?? [])])

describe('the filter', () => {
  it('keeps what a match is in, and what is in it', () => {
    expect(names(filtered(tree, 'kuche', undefined, functions))).toEqual(['Home', 'Bridge', 'Nano', 'Relay 1', 'I1'])
    expect(names(filtered(tree, 'relays kuche', undefined, functions))).toEqual(['Home', 'Bridge', 'Nano', 'Relay 1'])
  })
  it('finds relays right in the Miniserver', () => {
    expect(names(filtered(tree, 'relays', undefined, functions))).toContain('Q1')
  })
  it('shows only problems, unused ones or older firmware', () => {
    expect(names(filtered(tree, '', 'problems', functions))).toEqual(['Home', 'Bridge', 'Nano', 'Relay 1', 'I1'])
    expect(names(filtered(tree, '', 'unused', functions))).toEqual(['Home', 'Bridge', 'Nano', 'Relay 1'])
    expect(names(filtered(tree, '', 'older', functions))).toEqual(['Home', 'Bridge', 'Smoke'])
    expect(filtered(tree, 'nothing', undefined, functions)).toEqual([])
  })
})

it('counts a device once', () => {
  expect(counts([...tree, ...tree])).toMatchObject({ devices: 4, problems: 1, older: 1 })
  expect(inAndOut(tree[0].children![1].children![0])).toBe('1 relay, 1 key')
})

describe('the table', () => {
  const all = lines(tree, functions)
  it('has a line for each input and output, and for a device without any', () => {
    expect(all.map((l) => [l.device, l.port, l.through])).toEqual([
      ['Home', 'Q1', ''],
      ['Nano', 'Relay 1', 'Bridge'],
      ['Nano', 'I1', 'Bridge'],
      ['Smoke', '', 'Bridge'],
    ])
    expect(all[0].used).toBe('Lamp')
  })
  it('sorts empty ones last', () => {
    expect(sorted(all, 'port', true).map((l) => l.port)).toEqual(['Relay 1', 'Q1', 'I1', ''])
  })
  it('is a safe CSV', () => {
    const text = csv([{ ...all[0], device: '=1+1', port: 'a "b", c' }])
    expect(text.split('\r\n')[1]).toMatch(/^'=1\+1,"a ""b"", c",Relays/)
  })
})
