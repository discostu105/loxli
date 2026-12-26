import { expect, test } from 'vitest'
import type { Found } from './atlas'
import { newer } from './recent'

const f = (path: string, title = path): Found => ({ path, title, sub: '', kind: 'light' })

test('the newest is first, each is there once, and there are only a few', () => {
  const list = ['a', 'b', 'c', 'a'].reduce((l, p) => newer(l, f(p)), [] as Found[])
  expect(list.map((x) => x.path)).toEqual(['a', 'c', 'b'])
  // with its new name
  expect(newer(list, f('b', 'New'))[0].title).toBe('New')
  expect([...'abcdefghijkl'].reduce((l, p) => newer(l, f(p)), [] as Found[])).toHaveLength(7)
})
