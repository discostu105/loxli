import { expect, test } from 'vitest'
import { about, access, accessOf, fits, same, toldAccess, type User } from './user'

const alice: User = { uuid: 'a', name: 'alice', state: 'on', admin: false, me: false }

test('the list says what is special about somebody', () => {
  expect(about(alice)).toBe('')
  expect(about({ ...alice, admin: true, me: true })).toBe('Administrator, loxli connects as this user')
  expect(about({ ...alice, state: 'limited' })).toBe('Only for a time')
})

test('times count only for somebody who gets in for a time', () => {
  const was = accessOf({ state: 'on', from: null, until: null })
  expect(toldAccess({ ...was, from: '2026-12-24T18:00' })).toEqual({ on: true, from: null, until: null })
  expect(same(was, { ...was, until: '2026-12-24T18:00' })).toBe(true)
  const some = { on: 'limited' as const, from: '', until: '2026-12-24T18:00' }
  expect(toldAccess(some)).toEqual({ on: true, from: null, until: '2026-12-24T18:00' })
  expect(same(was, some)).toBe(false)
})

test('a time needs a start or an end, in this order', () => {
  expect(fits({ on: 'off', from: '', until: '' })).toBe(true)
  expect(fits({ on: 'limited', from: '', until: '' })).toBe(false)
  expect(fits({ on: 'limited', from: '2026-12-24T18:00', until: '' })).toBe(true)
  expect(fits({ on: 'limited', from: '2026-12-24T18:00', until: '2026-12-24T18:00' })).toBe(false)
})

test('whether somebody gets in', () => {
  expect(access({ state: 'off', from: null, until: null, over: false })).toBe('Disabled: does not get in')
  expect(access({ state: 'limited', from: null, until: '2026-12-24T18:00', over: true })).toMatch(/^No longer gets in: .*2026/)
  expect(access({ state: 'limited', from: '2026-12-24T18:00', until: null, over: false })).toMatch(/^Gets in from .*2026/)
})
