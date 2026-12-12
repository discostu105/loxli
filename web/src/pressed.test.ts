import { expect, test } from 'vitest'
import { finderText, otherText, silentText } from './pressed'

test('the key finder is offered for keys a press cannot find', () => {
  const f = { silent: 0, soon: 0, finder: false, project: true }
  expect(finderText(f)).toEqual({ text: '' })
  expect(finderText({ ...f, silent: 3 }).offer).toBe('make')
  expect(finderText({ ...f, silent: 3 }).text).toMatch(/3 keys lead to\. The Loxone app shows it as a light\.$/)
  expect(finderText({ ...f, silent: 1 }).text).toMatch(/1 key leads to/)
  // nothing to change without a project
  expect(finderText({ ...f, silent: 3, project: false })).toEqual({ text: '' })
  // it is in the changes: saving is what is left
  expect(finderText({ ...f, silent: 3, soon: 3 })).toEqual({ text: 'Save your changes, and a press finds them, too.' })
  // it runs: new keys can join, and it can go
  expect(finderText({ ...f, silent: 2, finder: true })).toEqual({ text: 'The key finder can take them in.', offer: 'make' })
  expect(finderText({ ...f, finder: true }).offer).toBe('remove')
})

test('keys that do nothing are counted, and none is not mentioned', () => {
  expect(silentText(0)).toBe('')
  expect(silentText(1)).toBe('1 key cannot be found this way: it does nothing yet, or only switches a switch. Pick it from the switches below.')
  expect(silentText(276)).toMatch(/^276 keys cannot be found this way: they do nothing yet/)
})

test('what switched without a key says what did it, if the Miniserver says', () => {
  expect(otherText({ control: 'c', title: 'Hall light', by: 'Motion' })).toBe('Hall light switched, by Motion. That was no key that loxli knows.')
  expect(otherText({ control: 'c', title: 'Hall light', by: '' })).toBe('Hall light switched. That was no key that loxli knows.')
})
