import { expect, test } from 'vitest'
import { fits, noteOf, range, shown, timeUnit, typed, type Setting } from './setting'

const s = (more: Partial<Setting>): Setting => ({ key: 'X', name: 'X', section: 'main', kind: 'number', unit: '', value: 0, shared: 1, ...more })

test('a value in words', () => {
  expect(shown(s({ unit: 's', value: 90 }))).toBe('90 s')
  expect(shown(s({ unit: 's', value: 300 }))).toBe('5 min')
  expect(shown(s({ unit: 's', value: 7200 }))).toBe('2 h')
  expect(shown(s({ unit: '°', value: 21.5 }))).toBe('21.5°')
  expect(shown(s({ unit: 'lux', value: 0.1 + 0.2 }))).toBe('0.3 lux')
  expect(shown(s({ kind: 'clock', value: 65 }))).toBe('01:05')
  expect(shown(s({ kind: 'switch', value: true }))).toBe('On')
  expect(shown(s({ kind: 'stars', value: 4 }))).toBe('4 of 10')
  expect(shown(s({ kind: 'text', value: '' }))).toBe('Empty')
  expect(shown(s({ kind: 'icon', value: 'door-open' }))).toBe('door open')
  expect(shown(s({ kind: 'icon', value: 'none' }))).toBe('None of its own')
  expect(shown(s({ value: null }))).toBe('Not set')
  const choices = [{ value: 0, name: 'Never' }, { value: 'x', name: 'Sometimes' }]
  expect([shown(s({ choices })), shown(s({ choices }), 'x'), shown(s({ choices }), 7)]).toEqual(['Never', 'Sometimes', '7'])
})

test('a time is typed in the largest unit that fits', () => {
  expect([45, 90, 120, 3600, 7200, 5400].map(timeUnit)).toEqual(['s', 's', 'min', 'min', 'h', 'min'])
})

test('what a number may be', () => {
  expect(range(s({ min: 0, max: 100, unit: '%' }))).toBe('From 0% to 100%')
  expect(range(s({ min: 1, unit: 's' }))).toBe('At least 1 s')
  expect(range(s({ max: 5 }))).toBe('At most 5')
  expect(range(s({}))).toBe('')
})

test('what a setting takes', () => {
  expect(typed(' 1,5 ')).toBe(1.5)
  expect(typed('')).toBeNaN()
  const n = s({ min: 0, max: 10 })
  expect([fits(n, 5), fits(n, 11), fits(n, NaN), fits(n, undefined), fits(n, true)]).toEqual([true, false, false, false, true])
  const t = s({ kind: 'text', length: 3 })
  expect([fits(t, 'abc'), fits(t, 'abcd'), fits(t, ' '), fits({ ...t, empty: true }, '')]).toEqual([true, false, false, true])
})

test('a shorter time that counts first is named', () => {
  const stays = s({ key: 'MotionExtend', name: 'Stays on after motion', unit: 's', value: 1 })
  const off = (value: number) => s({ key: 'ManualTimeout', name: 'Switches off by itself after', unit: 's', value })
  expect(noteOf(stays, [stays, off(120)], 600)).toBe('The light goes off after 2 min anyway: “Switches off by itself after” is shorter.')
  expect(noteOf(stays, [stays, off(120)])).toBeUndefined()
  // 0: it never does
  expect(noteOf(stays, [stays, off(0)], 600)).toBeUndefined()
  expect(noteOf(stays, [stays], 600)).toBeUndefined()
  expect(noteOf(off(120), [stays, off(120)], 600)).toBeUndefined()
})
