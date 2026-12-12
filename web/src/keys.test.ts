import { expect, test } from 'vitest'
import { address, choose, commandText, differ, full, inUse, lines, partLines, partName, parts, pick, reach, spoken, wanted } from './keys'
import type { Command, Flex, Func, Key, Linked, Panel, Target, Tile } from './keys'

const key = (k: Partial<Key>): Key => ({ uuid: 'k', name: 'Key 1', acts: [], logic: [], ...k })
const act = { target: 't', name: 'Table', room: 'Kitchen', action: 'NextMood', does: 'next mood', also: [['Double click', 'off']] as [string, string][], editable: true }

test('a key says what it does', () => {
  expect(lines(key({}))).toEqual(['Nothing'])
  expect(lines(key({ acts: [act] }), 'Kitchen')).toEqual(['Table: next mood; double click: off'])
  expect(lines(key({ acts: [act], logic: [{ uuid: 'x', name: 'Or' }] }), 'Hall')).toEqual(['Table, Kitchen: next mood; double click: off', 'Also goes through logic'])
  expect(inUse({ id: '', name: '', room: null, keys: [key({})] })).toBe(false)
})

test('a room is not said twice', () => {
  expect(full({ name: 'Kitchen table', room: 'Kitchen' })).toBe('Kitchen table')
})

test('the targets of the room come first', () => {
  const t = (name: string, room: string): Target => ({ uuid: name, name, room, kind: 'light', actions: [] })
  const all = [t('Attic light', 'Attic'), t('Table light', 'Kitchen'), t('Blind', 'Kitchen')]
  expect(pick(all, 'light', 'Kitchen').map((x) => x.name)).toEqual(['Table light', 'Attic light'])
  expect(pick(all, 'kitchen blind', null).map((x) => x.name)).toEqual(['Blind'])
})

// ── The switch as it looks ────────────────────────────────────────────────────

const fn = (slot: string, command: string | null, to: string[] = [], names: string[] = []): Func => ({ slot, title: slot === 'click' ? 'Tap' : `Arrow ${slot}`, command, does: command ? 'toggle' : '', to, names })
const tile = (index: number, command: string | null = null, names: string[] = []): Tile => ({ index, x: 6, y: 7, w: 15, h: 13, functions: [fn('click', command, [], names), fn('up', null), fn('down', null)] })
const flex: Flex = { kind: 'flex', uuid: 'device', size: 90, picture: true, tiles: [tile(3, 'SET(As;Tg;pulse)', ['Blind']), tile(2)], linked: [], shared: [] }
const panel: Panel = {
  id: 'panel',
  name: 'Door panel',
  room: 'Hall',
  face: flex,
  keys: [key({ uuid: 'up', name: 'Arrow up' }), key({ uuid: 'area1', name: 'Touch Area 1', tile: 2, logic: [{ uuid: 'area1', name: 'On the panel itself: Light (next mood)', tile: true }] })],
}
const blinds: Command = { command: 'SET(As;Tg;pulse)', does: 'toggle', types: ['AutoJalousie'] }
const other: Command = { command: 'MENU(Ap;Fav)', does: 'a function of the panel', types: [] }
const linked: Linked[] = [
  { uuid: 'south', name: 'Blind South', room: 'Hall', type: 'AutoJalousie' },
  { uuid: 'light', name: 'Lighting', room: 'Hall', type: 'LightController2' },
]

test('what a panel does itself is said with the key', () => {
  expect(lines(panel.keys[1])).toEqual(['On the panel itself: Light (next mood)'])
  const both = [
    { uuid: 'k', name: 'On the panel itself: toggle', tile: true },
    { uuid: 'x', name: 'Or' },
  ]
  expect(lines(key({ logic: both }))).toEqual(['On the panel itself: toggle', 'Also goes through logic'])
  expect(inUse(panel)).toBe(true)
})

test('the tiles come first, in their order, each with its key', () => {
  const all = parts(panel)
  expect(all.map(partName)).toEqual(['Touch Area 1', 'Tile 3', 'Arrow up'])
  expect(all.map((p) => p.tile?.index)).toEqual([2, 3, undefined])
  // a tile without a key says what the panel does
  expect(partLines(all[1])).toEqual(['Tap: Blind, toggle'])
  expect(spoken(all[1])).toBe('Tile 3: Tap: Blind, toggle')
  expect(spoken(all[2])).toBe('Arrow up: Nothing')
  // a switch without tiles has its keys
  expect(parts({ ...panel, face: { kind: 'touch' } }).map(partName)).toEqual(['Arrow up', 'Touch Area 1'])
})

test('a link finds a switch, a key and a tile', () => {
  const [area, third, up] = parts(panel)
  const all = [area, third, up, { panel }]
  expect(all.map(address)).toEqual(['#area1', '#panel/3', '#up', '#panel'])
  for (const p of all) expect(wanted([{ ...panel, id: 'first', keys: [] }, panel], address(p))).toEqual(p)
  // the tile of a key, by its number too
  expect(wanted([panel], '#panel/2')).toEqual(area)
  expect(wanted([panel], '#panel/9')).toBeUndefined()
  expect(wanted([panel], '#nobody')).toBeUndefined()
  expect(wanted([panel], '')).toBeUndefined()
})

test('a command is said in words when loxli knows it', () => {
  expect(commandText(blinds)).toBe('Blind: toggle')
  expect(commandText({ command: 'SET(Lico;M+;pulse)', does: 'next mood', types: ['LightController2'] })).toBe('Light: next mood')
  expect(commandText(other)).toBe('MENU(Ap;Fav)')
  expect(reach(blinds, linked).map((l) => l.uuid)).toEqual(['south'])
  expect(reach(other, linked)).toEqual([])
  expect(reach(undefined, linked)).toEqual([])
})

test('another command keeps the blocks it is for too', () => {
  const now = { slot: 'click', command: 'SET(As;Co;pulse)', to: ['south', 'light'] }
  expect(choose(now, blinds.command, [blinds, other], linked)).toEqual({ slot: 'click', command: blinds.command, to: ['south'] })
  expect(choose(now, other.command, [blinds, other], linked).to).toEqual([])
  expect(choose(now, null, [blinds, other], linked)).toEqual({ slot: 'click', command: null, to: [] })
})

test('only what differs is sent', () => {
  const t = { ...tile(3), functions: [fn('click', blinds.command, ['south', 'west']), fn('up', null), fn('down', other.command)] }
  const same = [
    { slot: 'click', command: blinds.command, to: ['west', 'south'] },
    { slot: 'up', command: null, to: [] },
    { slot: 'down', command: other.command, to: [] },
  ]
  expect(differ(t, same)).toEqual([])
  const changed = [
    { ...same[0], to: ['south'] },
    { ...same[1], command: blinds.command },
    { ...same[2], command: null },
  ]
  expect(differ(t, changed)).toEqual(changed)
})
