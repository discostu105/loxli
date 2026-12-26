import { expect, test } from 'vitest'
import { count, things, type Draft } from './changes'

const draft = (more: Partial<Draft>): Draft => ({ files: { 'a.loxl': { before: '', after: 'x' } }, changes: null, error: null, ...more })

test('the menu counts what Changes lists', () => {
  expect(count(undefined)).toBe(0)
  expect(count(draft({ files: {} }))).toBe(0)
  // a comment, or a source with a mistake
  expect(count(draft({}))).toBe(1)
  const changes = {
    lights: [{ uuid: 'l', title: 'Hall', moods: [] }],
    groups: [{ title: 'Settings of “Hall”', lines: ['one', 'two', 'three'] }],
    other: ['A new page'],
  }
  expect(count(draft({ changes }))).toBe(3)
  expect([things(1), things(3)]).toEqual(['1 thing', '3 things'])
})
