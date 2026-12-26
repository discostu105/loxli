import { expect, test } from 'vitest'
import { about, above, findPlaces, MENU, nameOf, partOf, sectionOf } from './places'

const p = (path: string) => path.split('/').filter(Boolean)
const up = (path: string, about = {}) => above(p(path), about).map((s) => s.title)
const found = (query: string) => findPlaces(query).map((f) => f.place.title)

test('every page of the menu is in its section, and is a page of the menu', () => {
  for (const m of MENU)
    for (const { to } of [m, ...(m.parts ?? [])]) {
      expect(sectionOf(p(to))).toBe(m.id)
      expect(partOf(p(to))).toBe(to)
      expect(nameOf(to)).toBeTruthy()
    }
})

test('the pages of the menu have nothing above them but their section', () => {
  for (const m of MENU) {
    expect(up(m.to)).toEqual([])
    for (const { to } of m.parts?.slice(1) ?? []) expect(up(to)).toEqual([m.title])
  }
})

test('the way back up', () => {
  expect(up('/room/r')).toEqual(['Rooms'])
  expect(up('/control/c', { room: { to: '/room/r', title: 'Hall' } })).toEqual(['Rooms', 'Hall'])
  expect(up('/device/d')).toEqual(['System', 'Devices'])
  expect(up('/device/d/replace', { title: 'Fan' })).toEqual(['System', 'Devices', 'Fan'])
  expect(up('/users/new')).toEqual(['System', 'Users'])
  expect(up('/users/groups/0f1a')).toEqual(['System', 'Users'])
  expect(up('/config/b')).toEqual(['Config', 'Blocks'])
  expect(up('/config/new/Switch')).toEqual(['Config', 'Blocks', 'New block'])
  expect(up('/logic/x')).toEqual(['Config', 'Pages'])
  expect(up('/room/r/source')).toEqual(['Config', 'Source'])
  expect(up('/save/abc/source')).toEqual(['Config', 'Changes', 'Save'])
  expect(up('/nowhere')).toEqual([])
})

test('a page lights up the one of the menu it belongs to', () => {
  const at = (path: string) => partOf(p(path))
  expect(at('/config/b')).toBe('/config/controls')
  expect(at('/config/new/Switch')).toBe('/config/controls')
  expect(at('/logic/x')).toBe('/logic')
  expect(at('/save/abc')).toBe('/changes')
  expect(at('/device/d/replace')).toBe('/devices')
  expect(at('/users/new')).toBe('/users')
  expect(at('/users/groups/new')).toBe('/users')
  expect(at('/control/c')).toBe('/house')
})

test('the search finds places by name, by what they are for, and in German', () => {
  expect(found('backup')[0]).toBe('Backups')
  expect(found('sicherung')).toEqual(['Backups'])
  expect(found('firmw')).toEqual(['Firmware'])
  expect(found('zeitschaltuhr')).toEqual(['Automations', 'New automation'])
  expect(found('add user')[0]).toBe('Add a user')
  expect(found('periphery')).toEqual(['Devices'])
  expect(found('gerate')).toContain('Devices')
  // not in the middle of a word
  expect(found('ackup')).toEqual([])
  expect(found(' ')).toEqual([])
})

test('a place that has this name is told from one that has such a word', () => {
  const by = new Map(findPlaces('user').map((f) => [f.place.title, f.named]))
  expect(by.get('Users')).toBe(true)
  expect(new Map(findPlaces('password').map((f) => [f.place.title, f.named])).get('Users')).toBe(false)
})

test('what somebody wants to do is not part of a name', () => {
  expect(about('all lights off')).toBe('all lights')
  expect(about('lights')).toBeUndefined()
  expect(about('off')).toBeUndefined()
})
