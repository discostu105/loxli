import { expect, test } from 'vitest'
import type { Activity } from './model'
import { lines, timeline, type Changed, type Save } from './saves'

const save = (ts: number, about: string[] | null = []): Save => ({
  commit: `c${ts}`,
  ts,
  subject: 'A save',
  can_undo: false,
  undone: false,
  files: [],
  changes: null,
  about,
  pending: false,
})

const event = (ts: number): Activity => ({ control: 'light', ts, what: 'On', triggerType: 'logic' })

const DAY = 24 * 3600
const NOW = 100 * DAY

test('says each thing a save changed in a line', () => {
  const changes: Changed = {
    lights: [
      {
        uuid: 'l',
        title: 'Lighting',
        moods: [
          { name: 'Cosy', what: 'added', levels: [] },
          { name: 'Roman', what: 'changed', was: 'Reading', levels: [] },
          { name: 'Movie', what: 'removed', levels: [] },
          { name: 'Evening', what: 'changed', levels: [] },
        ],
      },
    ],
    groups: [{ title: 'Wall switch, Key 1', lines: ['No longer: Reading lamp, on and off in turn', 'Now: Lighting, next mood'] }],
    other: ['~ block Not'],
  }
  expect(lines(changes)).toEqual([
    'Lighting: Cosy is new, Roman was called Reading, Movie is removed, Evening changed',
    'Wall switch, Key 1: No longer: Reading lamp, on and off in turn. Now: Lighting, next mood',
    '~ block Not',
  ])
  expect(lines(null)).toEqual([])
  // on the light's page
  expect(lines(changes, 'l')[0]).toBe('Cosy is new, Roman was called Reading, Movie is removed, Evening changed')
})

test('puts saves among what switched, newest first', () => {
  const all = timeline([event(NOW - 10), event(NOW - 30)], [save(NOW - 20), save(NOW - 10)], NOW, false)
  // the save that made something switch is below it
  expect(all.map((h) => ('save' in h ? `save ${NOW - h.ts}` : `event ${NOW - h.ts}`))).toEqual(['event 10', 'save 10', 'save 20', 'event 30'])
})

test('leaves out saves from before the activity', () => {
  const ts = (all: ReturnType<typeof timeline>) => all.filter((h) => 'save' in h).map((h) => NOW - h.ts)
  const saves = [save(NOW - 5), save(NOW - 50), save(NOW - 31 * DAY)]
  // loxli keeps 30 days of activity
  expect(ts(timeline([event(NOW - 10)], saves, NOW, false))).toEqual([5, 50])
  // older events exist, but are not here
  expect(ts(timeline([event(NOW - 10)], saves, NOW, true))).toEqual([5])
  expect(ts(timeline([], saves, NOW, false))).toEqual([5, 50])
})

test('shows a room the saves about its controls', () => {
  const saves = [save(NOW - 1, ['blind']), save(NOW - 2, ['key', 'light']), save(NOW - 3, null)]
  const all = timeline([], saves, NOW, false, new Set(['light', 'lamp']))
  expect(all.map((h) => h.ts)).toEqual([NOW - 2])
})
