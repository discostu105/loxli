import { expect, test } from 'vitest'
import { EMPTY, ends, numbersOf, pageOf, runs, sorted, told, type Found, type Job } from './pair'
import type { Setting } from './setting'

const spot: Found = { serial: 'B0000009', kind: 'Ceiling Spot WW Tree', name: null, via: 'Tree', takes: ['room', 'place'], against: null }

test('only what the device takes is sent', () => {
  const filled = { ...EMPTY, name: ' Spot ', room: 'r1', place: '', switchboard: 'Cellar', row: '2' }
  expect(told(spot, filled)).toEqual({ name: 'Spot', room: 'r1' })
  const relay: Found = { ...spot, takes: ['switchboard', 'row'] }
  expect(told(relay, { ...filled, column: '3' })).toEqual({ name: 'Spot', switchboard: 'Cellar', row: 2 })
  // a row means nothing without a switchboard
  expect(told(relay, { ...filled, switchboard: ' ' })).toEqual({ name: 'Spot' })
})

test('devices that do not fit come last', () => {
  const touch = { ...spot, serial: 'B0000008', against: 'another kind' }
  expect(sorted([touch, spot])).toEqual({ fit: [spot], other: [touch] })
})

test('a search says when it ends', () => {
  expect(ends(290)).toBe('Ends in 5 minutes')
  expect(ends(40)).toBe('Ends in 40 seconds')
  expect(ends(0)).toBe('Ending')
  expect(runs({ step: 'done' } as Job)).toBe(false)
  expect(runs(undefined)).toBe(false)
})

test('a found device has a page', () => {
  expect(pageOf('/devices/new', { ...spot, serial: '50:4F' })).toBe('/devices/new#50%3A4F')
})

test('a new intercom needs its number, the address may stay', () => {
  const fields = [
    { key: 'MAC', value: '504F94000001' },
    { key: 'Addr', value: 'door:7091' },
  ] as Setting[]
  expect(numbersOf(fields, {})).toEqual([])
  expect(numbersOf(fields, { Addr: 'new' })).toEqual([])
  expect(numbersOf(fields, { MAC: ' 504F94000009 ' })).toEqual([{ key: 'MAC', value: '504F94000009' }])
  expect(numbersOf(fields, { MAC: '504F94000009', Addr: '' })).toEqual([])
  expect(numbersOf(fields, { MAC: '504F94000009', Addr: 'new' })).toHaveLength(2)
  // one that never had an address
  expect(numbersOf([fields[0], { ...fields[1], value: '' }], { MAC: '504F94000009' })).toHaveLength(1)
})
