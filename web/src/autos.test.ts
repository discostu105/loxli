import { expect, test } from 'vitest'
import { addAll, choose, chosen, dayText, hm, minutes, short, thenText, timesText, together, week, whenText, type Automations, type Do, type RuleTarget } from './autos'

const a = { targets: [{ uuid: 'l', name: 'Lamp', room: null, kind: 'light', commands: [{ id: 'reset', does: 'off' }], asks: false }] } as unknown as Automations

test('times', () => {
  expect(hm(390)).toBe('06:30')
  expect(minutes('06:30')).toBe(390)
  expect(minutes('')).toBeUndefined()
})

test('days', () => {
  expect(dayText(['weekdays', 'sat'])).toBe('Mon, Tue, Wed, Thu, Fri, Sat')
  expect(dayText(['daily'])).toBe('Every day')
  expect(week(['weekend', 'holiday'])).toEqual({ days: ['sat', 'sun'], other: ['holiday'] })
  expect(short(['sun', 'sat'])).toEqual(['weekend'])
  expect(dayText(['holiday'])).toBe('Holidays')
})

test('a rule in words', () => {
  const r = {
    groups: [
      [
        { kind: 'sun' as const, what: 'sunset' },
        { kind: 'weekday' as const, days: ['sat', 'sun'] },
      ],
      [{ kind: 'weather' as const, field: 'sunshine', op: 'is', value: 1 }],
    ],
    then: [{ kind: 'control' as const, target: 'l', command: 'reset' }],
  }
  expect(whenText(r, a)).toBe('At sunset, Sat and Sun, or the sun shines')
  expect(thenText(r, a)).toBe('Lamp: off')
})

test('a schedule that is off', () => {
  expect(timesText({ days: ['mon'], times: [] })).toBe('Off')
})

const thing = (uuid: string, kind: string, room: string | null, ...ids: string[]) =>
  ({ uuid, name: uuid, room, kind, commands: ids.map((id) => ({ id, does: id })), asks: false }) as RuleTarget
const house = [
  thing('b1', 'blind', 'Kitchen', 'open', 'close'),
  thing('b2', 'blind', 'Kitchen', 'open', 'close', 'shade'),
  thing('b3', 'blind', 'Bath', 'open', 'close'),
  thing('l1', 'light', 'Kitchen', 'off'),
  thing('l2', 'light', null, 'off'),
  thing('odd', 'light', 'Bath'),
]

test('all blinds of a room at once', () => {
  expect(together(house, '')).toEqual([])
  expect(together(house, 'kitchen').map((g) => [g.name, g.targets.length])).toEqual([['All 2 blinds in Kitchen', 2]])
  expect(together(house, 'Jalousie kitch')).toHaveLength(1)
  // one blind is not "all blinds"
  expect(together(house, 'blinds bath')).toEqual([])
})

test('nothing gets a command that nobody chose', () => {
  const two = addAll([], house.slice(0, 2), house)
  expect(two.map((d) => d.kind === 'control' && d.command)).toEqual(['', ''])
  expect(chosen(two)).toBe(false)
  // said once, it counts for all blinds that are still open
  const said = choose(two, 1, 'close', house)
  expect(said.map((d) => d.kind === 'control' && d.command)).toEqual(['close', 'close'])
  expect(chosen(said)).toBe(true)
  // the next blind does the same, a light does not
  const more = addAll(said, [house[2], house[3]], house)
  expect(more.map((d) => d.kind === 'control' && d.command)).toEqual(['close', 'close', 'close', ''])
  // one that has its command keeps it
  expect(choose(more, 0, 'open', house).map((d) => d.kind === 'control' && d.command)).toEqual(['open', 'close', 'close', ''])
})

test('a command that one of them does not have stays open', () => {
  const both: Do[] = addAll([], [house[1], house[0]], house)
  expect(choose(both, 0, 'shade', house).map((d) => d.kind === 'control' && d.command)).toEqual(['shade', ''])
  // nothing can be done with it
  expect(addAll([], [house[5]], house)).toEqual([])
})
