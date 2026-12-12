import { expect, test } from 'vitest'
import { otherText } from './pressed'

test('what switched without a key says what did it, if the Miniserver says', () => {
  expect(otherText({ control: 'c', title: 'Hall light', by: 'Motion' })).toBe('Hall light switched, by Motion. That was no key that loxli knows.')
  expect(otherText({ control: 'c', title: 'Hall light', by: '' })).toBe('Hall light switched. That was no key that loxli knows.')
})
