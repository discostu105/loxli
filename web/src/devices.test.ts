import { expect, test } from 'vitest'
import { advice } from './devices'

test('what to look at first', () => {
  expect(advice('LoxAIRDevice')).toContain('battery')
  expect(advice('TreeDevice')).toContain('Tree cable')
  expect(advice('TreeExtension')).toContain('Tree cable')
  expect(advice('Extension')).toContain('Miniserver')
  expect(advice('NetworkDevice')).toContain('network')
})
