import { expect, test } from 'vitest'
import { comesAlong, formOf, may, NEW, sameForm, tick, type Right, type UserGroup } from './group'

const right = (word: string, name: string, more: Partial<Right> = {}): Right => ({ word, name, label: word, care: false, ...more })
const ALL = [
  right('apps', 'Use the app and the website'),
  right('own password', 'Change their own password', { with: 'users', deniable: true }),
  right('users', 'Manage users', { care: true }),
  right('config', 'Change the program', { care: true }),
  right('update', 'Update the Miniserver', { care: true, with: 'config' }),
  right('backup', 'Make backups of the Miniserver', { care: true, with: 'config' }),
]
const group = (more: Partial<UserGroup>): UserGroup => ({ uuid: 'u', name: 'Kinder', description: '', rights: [], denies: [], silent: false, everything: false, built_in: false, ...more })

test('says in a sentence what members may do', () => {
  expect(may(group({ rights: ['apps', 'users'] }), ALL)).toBe('Members may use the app and the website, manage users')
  expect(may(group({ rights: ['config', 'update', 'backup'] }), ALL)).toBe('Members may change the program')
  expect(may(group({ rights: ['backup'] }), ALL)).toBe('Members may make backups of the Miniserver')
  expect(may(group({}), ALL)).toBe('Gives no rights on the Miniserver')
  expect(may(group({ everything: true }), ALL)).toContain('administrators')
})

test('changing the program brings updates and backups along', () => {
  const on = tick(NEW, 'rights', 'config', true, ALL)
  expect(on.rights).toEqual(['apps', 'config', 'update', 'backup'])
  expect(comesAlong(on, 'rights', ALL[5])).toBe(true)
  expect(comesAlong(NEW, 'rights', ALL[5])).toBe(false)
  expect(tick(on, 'rights', 'config', false, ALL).rights).toEqual(['apps'])
})

test('nothing is allowed and forbidden at once', () => {
  const allowed = tick(NEW, 'rights', 'config', true, ALL)
  // backups come with the program, so who may not make them cannot change it
  const less = tick(allowed, 'denies', 'backup', true, ALL)
  expect(less.denies).toEqual(['backup'])
  expect(less.rights).toEqual(['apps', 'update'])
  const back = tick(less, 'rights', 'config', true, ALL)
  expect(back.denies).toEqual([])
  expect(tick(NEW, 'denies', 'apps', true, ALL).rights).toEqual([])
})

test('managing users brings the own password along, unless it is forbidden', () => {
  const on = tick(NEW, 'rights', 'users', true, ALL)
  expect(on.rights).toEqual(['apps', 'users', 'own password'])
  expect(comesAlong(on, 'rights', ALL[1])).toBe(true)
  const less = tick(on, 'denies', 'own password', true, ALL)
  expect([less.rights, less.denies]).toEqual([['apps', 'users'], ['own password']])
  expect(comesAlong(less, 'rights', ALL[1])).toBe(false)
  expect(tick(less, 'denies', 'own password', false, ALL).rights).toEqual(['apps', 'users', 'own password'])
  // forbidding the one does not forbid the other
  const never = tick(NEW, 'denies', 'users', true, ALL)
  expect(never.denies).toEqual(['users'])
  expect(comesAlong(tick(never, 'denies', 'own password', true, ALL), 'denies', ALL[1])).toBe(false)
  // it stays when managing users goes
  expect(tick(on, 'rights', 'users', false, ALL).rights).toEqual(['apps', 'own password'])
})

test('knows when a form changes nothing', () => {
  const g = group({ rights: ['apps', 'users'] })
  expect(sameForm(formOf(g), { ...formOf(g), rights: ['users', 'apps'], name: ' Kinder ' })).toBe(true)
  expect(sameForm(formOf(g), { ...formOf(g), silent: true })).toBe(false)
})
