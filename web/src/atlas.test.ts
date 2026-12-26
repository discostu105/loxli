import { expect, test } from 'vitest'
import { Atlas, type WorldMap } from './atlas'
import type { Control } from './model'

const map: WorldMap = {
  things: [
    { uuid: 'lamp', title: 'Lamp', room: 'Hall', page: 'p1', file: 'a/hall.loxl', lines: [[5, 9], [1, 3]] },
    { uuid: 'gate', title: 'And', room: 'Hall', page: 'p1', file: 'a/hall.loxl', lines: [[7, 7]] },
    { uuid: 'twin', title: 'Twin', page: 'p2', file: 'a/hall.loxl', lines: [[5, 9]] },
    { uuid: 'key', title: 'Key', room: 'Hall', page: 'p2', by: 'ref', file: 'b.loxl', lines: [[2, 2]] },
  ],
  refs: { ref: 'key' },
  pages: [
    { uuid: 'p1', title: 'One', file: 'a/hall.loxl', line: 1 },
    { uuid: 'p2', title: 'Two' },
  ],
}
const lamp = { uuid: 'lamp', name: 'Lamp', room: 'r1' } as Control
const a = new Atlas(map, { rooms: [{ uuid: 'r1', name: 'Hall' }], controls: [lamp] })

test('a control in every view', () => {
  const at = a.at(['control', 'lamp'], '')!
  expect(at.view).toBe('control')
  expect(a.ways(at.subject)).toEqual({
    title: 'Lamp',
    room: 'r1',
    isRoom: false,
    control: '/control/lamp',
    config: '/config/lamp',
    logic: '/logic/p1#lamp',
    source: '/source/a/hall.loxl#L5-9',
  })
})

test('every view leads back to it', () => {
  expect(a.at(['logic', 'p1'], '#lamp')!.subject).toEqual({ kind: 'thing', id: 'lamp' })
  expect(a.at(['source', 'a', 'hall.loxl'], '#L5-9')!.subject).toEqual({ kind: 'thing', id: 'lamp' })
  // the cursor is newer than the address
  expect(a.at(['source', 'a', 'hall.loxl'], '#L5-9', 7)!.subject.id).toBe('gate')
})

test('a block that is not in the app leads to its room', () => {
  expect(a.ways({ kind: 'thing', id: 'gate' })).toMatchObject({ isRoom: true, control: '/room/r1' })
  expect(a.ways({ kind: 'thing', id: 'twin' }).control).toBeUndefined()
})

test('a reference stands for its block', () => {
  expect(a.at(['logic', 'p2'], '#ref')!.subject.id).toBe('key')
  expect(a.ways({ kind: 'thing', id: 'key' }).logic).toBe('/logic/p2#ref')
})

test('the settings of a room are about the room', () => {
  expect(a.at(['config', 'r1'], '')!.subject).toEqual({ kind: 'room', id: 'r1' })
  expect(a.at(['config', 'gate'], '')!.subject).toEqual({ kind: 'thing', id: 'gate' })
  expect(a.at(['config', 'controls'], '')).toBeUndefined()
  expect(a.ways({ kind: 'room', id: 'r1' }).config).toBe('/config/r1')
})

test('a page and a file', () => {
  expect(a.at(['logic', 'p1'], '')!.subject).toEqual({ kind: 'page', id: 'p1' })
  expect(a.ways({ kind: 'page', id: 'p1' })).toMatchObject({ control: '/room/r1', source: '/source/a/hall.loxl#L1' })
  expect(a.ways({ kind: 'file', id: 'a/hall.loxl' })).toMatchObject({ control: '/room/r1', logic: '/logic/p1' })
  // without a page of its own
  expect(a.ways({ kind: 'file', id: 'b.loxl' }).logic).toBe('/logic/p2')
})

test('a room', () => {
  expect(a.at(['room', 'r1', 'logic'], '')).toEqual({ subject: { kind: 'room', id: 'r1' }, view: 'logic' })
  expect(a.pagesOf('r1')).toEqual([{ id: 'p1', title: 'One', blocks: 2 }])
  expect(a.filesOf('r1').map((f) => [f.id, f.blocks, f.line])).toEqual([['a/hall.loxl', 2, 1], ['b.loxl', 1, 2]])
  expect(a.ways({ kind: 'room', id: 'r2' }).logic).toBeUndefined()
})

test('the devices of a room come after its logic', () => {
  const device = (uuid: string) => ({ uuid, title: '', room: 'Hall', file: 'hardware.loxl', lines: [[1, 1]] as [number, number][] })
  const more = new Atlas({ ...map, things: ['x', 'y', 'z'].map(device).concat(map.things as never) }, { rooms: [{ uuid: 'r1', name: 'Hall' }], controls: [] })
  expect(more.filesOf('r1')[0].id).toBe('a/hall.loxl')
})

test('a room with only a sensor leads to the page that uses it', () => {
  const b = new Atlas({ ...map, things: map.things.filter((t) => t.by) }, { rooms: [{ uuid: 'r1', name: 'Hall' }], controls: [] })
  expect(b.pagesOf('r1').map((p) => p.id)).toEqual(['p2'])
})

test('the lists of everything are about nothing', () => {
  for (const p of ['logic', 'source', 'room', '']) expect(a.at([p], '')).toBeUndefined()
})

test('the search finds names, pages, blocks and source, each once', () => {
  const house = { rooms: [{ uuid: 'r1', name: 'Hall' }], controls: [lamp], values: {} } as never
  const files = [{ name: 'a/hall.loxl', text: 'page "One"\n\n\n\nlamp = Light(\n)\n\n\n\n\n# the lamp of the hall\n' }]
  const find = (q: string, view?: 'logic') => a.find(house, files, q, view).map((f) => [f.kind, f.path])
  // not its source line as well
  expect(find('lamp')).toEqual([
    [expect.anything(), '/control/lamp'],
    ['code', '/source/a/hall.loxl#L11'],
  ])
  expect(find('lamp', 'logic')[0][1]).toBe('/logic/p1#lamp')
  expect(find('one')).toEqual([['logic', '/logic/p1'], ['code', '/source/a/hall.loxl#L1']])
  // not in the app: its settings
  expect(find('key')).toContainEqual(['other', '/config/key'])
  expect(find('key', 'logic')).toContainEqual(['other', '/logic/p2#ref'])
  expect(find(' ')).toEqual([])
})

test('in Config, the search opens the settings, and offers the thing itself', () => {
  const house = { rooms: [{ uuid: 'r1', name: 'Hall' }], controls: [lamp], values: {} } as never
  const first = (view?: 'config') => a.find(house, [], 'lamp', view)[0]
  expect(first()).toMatchObject({ path: '/control/lamp', other: '/config/lamp' })
  expect(first('config')).toMatchObject({ path: '/config/lamp', other: '/control/lamp' })
})

test('the search puts what starts with the word first', () => {
  const thing = (uuid: string, title: string) => ({ uuid, title, room: 'Hall', page: 'p1', file: 'a/hall.loxl', lines: [[1, 1]] as [number, number][] })
  const b = new Atlas({ things: [thing('1', 'Not a fan'), thing('2', 'Fan of the hall'), thing('3', 'Fan')], refs: {}, pages: map.pages }, { rooms: [], controls: [] })
  expect(b.find({ rooms: [], controls: [], values: {} } as never, [], 'fan').map((f) => f.title)).toEqual(['Fan', 'Fan of the hall', 'Not a fan'])
})

test('unsaved changes show on the thing and its room', () => {
  const b = new Atlas({ ...map, things: map.things.map((t) => (t.uuid === 'gate' ? { ...t, status: 'changed' as const } : t)) }, { rooms: [{ uuid: 'r1', name: 'Hall' }], controls: [lamp] })
  expect([b.changed('gate'), b.changed('lamp'), b.changedIn('r1'), b.changedIn('r2')]).toEqual([true, false, true, false])
})

test('a whole name comes first, and Loxone\'s word for a thing finds it', () => {
  const things = ['Relay 1 hall light', 'Relay 1 hall'].map((title, i) => ({ uuid: `r${i}`, title, type: i ? 'StairwayLS' : 'Relay', status: i ? ('new' as const) : undefined }))
  const b = new Atlas({ things, refs: {}, pages: [] }, { rooms: [], controls: [] })
  const none = { rooms: [], cats: [], controls: [], values: {}, online: true, name: null }
  const find = (q: string) => b.find(none, [], q, 'config').map((f) => f.path)
  expect(find('relay 1 hall')).toEqual(['/config/r1', '/config/r0'])
  expect(find('Treppenlicht')).toEqual(['/config/r1'])
  expect([b.isNew('r1'), b.isNew('r0')]).toEqual([true, false])
})
