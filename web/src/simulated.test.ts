import { expect, test } from 'vitest'
import { hours } from './simulated'

test('a day by the clock names every sixth hour, and its end as 24', () => {
  expect(hours(0).map((h) => h.text)).toEqual(['00', '06', '12', '18', '24'])
  expect(hours(0).map((h) => h.at)).toEqual([0, 21600, 43200, 64800, 86400])
})

test('a day from the evening goes over midnight', () => {
  const from = 19 * 3600
  expect(hours(from).map((h) => h.text)).toEqual(['00', '06', '12', '18'])
  expect(hours(from)[0].at).toBe(5 * 3600)
})
