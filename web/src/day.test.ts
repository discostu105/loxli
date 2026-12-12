import { expect, test } from 'vitest'
import { alsoText, byDay, byText, dayOf, place, sunOf, timeAt, timeOn, whenText, type Move } from './day'

const move = (m: Partial<Move>): Move => ({ at: 420, sun: null, does: 'open', days: [], by: 'Blinds up', uuid: 'u', via: null, also: [], edit: null, min: 0, max: 1439, ...m })

test('the time under a finger', () => {
  expect(timeAt(0.5, 0, 1439)).toBe(720)
  // in steps of five minutes
  expect(timeAt(421 / 1440, 0, 1439)).toBe(420)
  expect(timeAt(423 / 1440, 0, 1439)).toBe(425)
  // the end of the day is not a time of a pulse
  expect(timeAt(1, 0, 1439)).toBe(1435)
  expect(timeAt(-0.2, 0, 1439)).toBe(0)
  // a time that ends at 23:00 starts before it
  expect(timeAt(0.99, 0, 1379)).toBe(1375)
  // and ends after its start, at midnight at the latest
  expect(timeAt(0, 1291, 1440)).toBe(1295)
  expect(timeAt(1, 1291, 1440)).toBe(1440)
  expect(timeAt(0.5, 722, 723)).toBe(722)
})

test('labels do not cover each other', () => {
  // 07:00, 21:30 and 23:45 on a phone
  const at = [420, 1290, 1425].map((m) => (m / 1440) * 320)
  const p = place(at, 66, 320)
  expect(p.map((x) => x.row)).toEqual([0, 0, 1])
  // within the picture
  expect(p[2].left).toBe(320 - 66)
  expect(place([0], 66, 320)[0]).toEqual({ left: 0, row: 0 })
  // in the order given, not that of the day
  expect(place([300, 10], 66, 320).map((x) => x.left)).toEqual([254, 0])
  // with room, all in one row
  expect(place([100, 400, 800], 66, 1000).every((x) => x.row === 0)).toBe(true)
})

test('the days of a schedule', () => {
  const weekdays = move({ at: 1290, days: ['weekdays'] })
  const always = move({})
  expect(byDay([always])).toBe(false)
  expect(byDay([always, move({ days: ['daily'] })])).toBe(false)
  expect(byDay([always, weekdays])).toBe(true)
  expect(timeOn(weekdays, 'tue')).toBe(1290)
  expect(timeOn(weekdays, 'sat')).toBeUndefined()
  expect(timeOn(always, 'sat')).toBe(420)
  // only on holidays: not on a day of the week
  expect(timeOn(move({ days: ['holiday'] }), 'mon')).toBeUndefined()
  expect(dayOf(new Date(2026, 11, 12))).toBe('sat')
  expect(dayOf(new Date(2026, 11, 13))).toBe('sun')
})

test('with the sun', () => {
  const dusk = move({ at: null, sun: 'sunset', does: 'close' })
  expect(timeOn(dusk, 'mon')).toBeUndefined()
  expect(timeOn(dusk, 'mon', { rise: 480, set: 950 })).toBe(950)
  expect(whenText(dusk)).toBe('Closes at sunset')
  expect(whenText(dusk, { rise: 480, set: 950 })).toBe('Closes at sunset, 15:50 today')
  expect(whenText(move({}))).toBe('Opens at 07:00')
  expect(sunOf(null)).toBeUndefined()
  const noon = new Date(2026, 11, 12, 12, 0).getTime() / 1000
  expect(sunOf([noon - 4 * 3600, noon + 4 * 3600 + 120])).toEqual({ rise: 480, set: 962 })
  // seen from the other side of the world
  expect(sunOf([noon + 4 * 3600, noon + 14 * 3600])).toBeUndefined()
})

test('in words', () => {
  expect(byText(move({}))).toBe('Blinds up')
  expect(byText(move({ by: 'All blinds down', via: 'All blinds', days: ['weekend'] }))).toBe('All blinds down, through All blinds. Sat and Sun')
  expect(alsoText(move({}))).toBeUndefined()
  expect(alsoText(move({ also: ['Blind West'] }))).toBe('This also moves Blind West.')
  expect(alsoText(move({ also: ['Blind West', 'Blind East', 'Awning'] }))).toBe('This also moves Blind West, Blind East and Awning.')
})
