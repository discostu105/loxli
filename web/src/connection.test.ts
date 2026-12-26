import { expect, test } from 'vitest'
import { asked, kindsFor, link, matching, missing, pageOf, start, type Form, type Kind, type Kinds, type Port } from './connection'

const port = (key: string, more: Partial<Port> = {}): Port => ({ key, name: key, ...more })

test('a connection goes from an output to an input, from both sides', () => {
  expect(link('in', 'me', 'On', 'them', 'Q')).toEqual({ from: 'them', output: 'Q', to: 'me', input: 'On' })
  expect(link('out', 'me', 'Q', 'them', 'On')).toEqual({ from: 'me', output: 'Q', to: 'them', input: 'On' })
})

test('an output is picked for the person, an input only if there is one', () => {
  expect(start([port('Api', { more: true }), port('Q'), port('Q2')], 'out')).toBe('Q')
  expect(start([port('Api', { more: true })], 'out')).toBe('Api')
  expect(start([port('On'), port('Off')], 'in')).toBe('')
  expect(start([port('On'), port('Off', { closed: 'no' })], 'in')).toBe('On')
  expect(start([], 'out')).toBe('')
})

test('blocks of the same room come first', () => {
  const b = (name: string, room?: string, kind = 'Push button') => ({ uuid: name, name, room, kind })
  const all = [b('Taster 10', 'Bad'), b('Taster 2', 'Bad'), b('Licht', 'Küche', 'Lights'), b('Zentral')]
  expect(matching(all, '', 'Küche').map((x) => x.name)).toEqual(['Licht', 'Taster 2', 'Taster 10', 'Zentral'])
  expect(matching(all, 'kuche licht').map((x) => x.name)).toEqual(['Licht'])
  expect(matching(all, 'push bad').map((x) => x.name)).toEqual(['Taster 2', 'Taster 10'])
  // no room is no neighborhood
  expect(matching(all, '').map((x) => x.name)[0]).toBe('Licht')
})

const kind = (more: Partial<Kind> = {}): Kind => ({ type: 'And', name: 'And', help: '', group: 'Logic', page: true, placed: true, needs: [], ...more })
const form = (more: Partial<Form> = {}): Form => ({ name: 'New', on: '', room: '', category: '', page: 'Bad', fresh: false, values: {}, ...more })

test('a kind is found by its name first, then by what others call it, then by what it does', () => {
  const all = [kind({ type: 'A', name: 'Alarm', help: 'Sends a mail' }), kind({ type: 'B', name: 'Mail' }), kind({ type: 'Mailer', name: 'Other' })]
  expect(kindsFor(all, 'mail').map((k) => k.type)).toEqual(['B', 'Mailer', 'A'])
  expect(kindsFor(all, 'mail sends').map((k) => k.type)).toEqual(['A'])
  const loxone = [kind({ type: 'StairwayLS', name: 'Stairwell light' }), kind({ type: 'OffDelay', name: 'Switch-off delay' }), kind({ type: 'Memory', name: 'Flag' })]
  const first = (query: string) => kindsFor(loxone, query)[0]?.type
  expect([first('Treppenlicht'), first('staircase'), first('Ausschaltverzögerung'), first('merker')]).toEqual(['StairwayLS', 'StairwayLS', 'OffDelay', 'Memory'])
})

test('the page follows the room', () => {
  const all = { pages: [{ title: 'Licht', rooms: ['Bad', 'Küche'] }, { title: 'Rest', rooms: [] }] } as unknown as Kinds
  expect(pageOf(all, 'Küche')).toBe('Licht')
  expect(pageOf(all, 'Keller')).toBeUndefined()
})

test('it says what is missing', () => {
  expect(missing(kind(), form())).toBe('')
  expect(missing(kind(), form({ name: ' ' }))).toBe('Give it a name.')
  expect(missing(kind(), form({ page: '' }))).toBe('Pick a page.')
  expect(missing(kind(), form({ page: 'X', fresh: true }))).toBe('A new page needs a room.')
  expect(missing(kind({ page: false }), form({ page: '' }))).toBe('')
  expect(missing(kind({ page: false, on: [{ uuid: 'x', name: 'X' }] }), form())).toBe('Pick what it belongs to.')
  const needs = [
    { key: 'Port', name: 'Port', help: '', is: 'number', value: '' } as const,
    { key: 'yearly', name: 'Every year', help: '', is: 'yes', value: '' } as const,
  ]
  expect(missing(kind({ needs }), form())).toBe('Port is missing.')
  expect(missing(kind({ needs }), form({ values: { Port: '7000' } }))).toBe('')
})

test('the server gets only what the kind has', () => {
  const f = form({ room: 'Bad', category: 'Licht', on: 'x' })
  expect(asked(kind(), f)).toEqual({ type: 'And', name: 'New', room: 'Bad', category: 'Licht', page: 'Bad', new_page: false, on: null, values: {} })
  const inside = kind({ page: false, placed: false, on: [], needs: [{ key: 'Port', name: 'Port', help: '', is: 'number', value: '' }] })
  expect(asked(inside, form({ ...f, fresh: true }))).toMatchObject({ room: null, category: null, page: null, new_page: false, on: 'x', values: { Port: '' } })
})
