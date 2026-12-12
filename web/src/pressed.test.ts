import { expect, test } from 'vitest'
import { otherText, silentText } from './pressed'

test('keys that do nothing are counted, and none is not mentioned', () => {
  expect(silentText(0)).toBe('')
  expect(silentText(1)).toBe('1 key cannot be found this way: it does nothing yet, or only switches a switch. Pick it from the switches below.')
  expect(silentText(276)).toMatch(/^276 keys cannot be found this way: they do nothing yet/)
})

test('what switched without a key says what did it, if the Miniserver says', () => {
  expect(otherText({ control: 'c', title: 'Hall light', by: 'Motion' })).toBe('Hall light switched, by Motion. That was no key that loxli knows.')
  expect(otherText({ control: 'c', title: 'Hall light', by: '' })).toBe('Hall light switched. That was no key that loxli knows.')
})
