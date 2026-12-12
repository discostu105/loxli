// The saves of the project, and what each one changed.

import type { Draft } from './changes'
import type { Activity } from './model'
import type { MoodChange } from './outside'

export type Changed = NonNullable<Draft['changes']>

export interface Save {
  commit: string
  ts: number
  subject: string
  can_undo: boolean
  undone: boolean
  /** The source files it changed */
  files: string[]
  /** null: loxli cannot tell, or not yet */
  changes: Changed | null
  /** The controls and blocks it is about. null with `changes` */
  about: string[] | null
  /** loxli is reading what it changed */
  pending: boolean
}

const mood = (m: MoodChange) => `${m.name} ${m.what === 'removed' ? 'is removed' : m.what === 'added' ? 'is new' : m.was ? `was called ${m.was}` : 'changed'}`

/** What a save changed, a line for each thing. On the page of `own`, its name goes without saying. */
export function lines(c: Changed | null, own?: string): string[] {
  if (!c) return []
  const named = (uuid: string | undefined, title: string, what: string) => (own && uuid === own ? what : `${title}: ${what}`)
  return [
    ...c.lights.map((l) => named(l.uuid, l.title, l.moods.map(mood).join(', '))),
    ...c.groups.map((g) => named(g.at, g.title, g.lines.join('. '))),
    ...c.other,
  ]
}

/** Something that switched, or a save. */
export type Happened = { ts: number; event: Activity } | { ts: number; save: Save }

/** The activity is kept this long, so older saves have nothing around them. */
const KEPT = 30 * 24 * 3600

/**
 * Saves among what switched, newest first.
 * `cut`: the events are the latest of more, so saves before them are left out.
 * `of`: only saves about one of these controls.
 */
export function timeline(events: Activity[], saves: Save[], now: number, cut: boolean, of?: ReadonlySet<string>): Happened[] {
  const from = Math.max(now - KEPT, cut ? Math.min(...events.map((e) => e.ts)) : 0)
  const mine = saves.filter((s) => s.ts >= from && (!of || s.about?.some((u) => of.has(u))))
  const all: Happened[] = [...events.map((event) => ({ ts: event.ts, event })), ...mine.map((save) => ({ ts: save.ts, save }))]
  // in the same second, the save is below what it made switch
  return all.sort((a, b) => b.ts - a.ts || Number('save' in a) - Number('save' in b))
}
