import { expect, test } from 'vitest'

const sheets = import.meta.glob<string>('./*.css', { query: '?raw', import: 'default', eager: true })
const COMMON = './style.css'

/** The selectors of a sheet, without what is in strings and comments. */
const selectors = (css: string) =>
  [...css.replace(/\/\*[^]*?\*\//g, '').matchAll(/([^{};]+)\{/g)].map((m) => m[1].trim()).filter((s) => !s.startsWith('@'))

/** The classes that a sheet styles by themselves: `.x { … }`. */
const alone = (css: string) => selectors(css).map((s) => /^\.([\w-]+)$/.exec(s)?.[1]).filter((c) => c !== undefined)
const own = (css: string) => new Set(alone(css))

/** A sheet without its `@media` and `@container` parts: they change a class on purpose. */
const plain = (css: string) => css.replace(/^@(?:media|container)[^\n]*\}$|^@(?:media|container)[^]*?^\}/gm, '')

test('a sheet styles a class once', () => {
  for (const [name, css] of Object.entries(sheets)) {
    const all = alone(plain(css))
    expect(all.length, name).toBeGreaterThan(5)
    expect(all.filter((c, i) => all.indexOf(c) !== i), name).toEqual([])
  }
})

test('two sheets do not style the same class', () => {
  expect(Object.keys(sheets).length).toBeGreaterThan(3)
  const twice: string[] = []
  for (const [a, css] of Object.entries(sheets))
    for (const c of own(css))
      for (const [b, other] of Object.entries(sheets)) {
        if (a === b) continue
        // any page may use what all pages share, but not style it anew
        const theirs = a === COMMON ? own(other).has(c) : selectors(other).some((s) => new RegExp(`\\.${c}(?![\\w-])`).test(s))
        if (theirs) twice.push(`.${c} of ${a} in ${b}`)
      }
  expect(twice).toEqual([])
})
