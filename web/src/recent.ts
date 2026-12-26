import { useSyncExternalStore } from 'react'
import type { Found } from './atlas'
import { stored } from './stored'

// What was looked at last in this browser, for the empty search.

const MOST = 7
const heard = new Set<() => void>()
let list: Found[] = read()

function read(): Found[] {
  try {
    const l: unknown = JSON.parse(stored('recent') ?? '[]')
    return Array.isArray(l) ? l.filter((x): x is Found => typeof x?.path === 'string' && typeof x.title === 'string' && typeof x.sub === 'string' && typeof x.kind === 'string') : []
  } catch {
    return []
  }
}

/** The newest first, each once. */
export const newer = (list: Found[], f: Found): Found[] => [f, ...list.filter((x) => x.path !== f.path)].slice(0, MOST)

export function remember(f: Found) {
  if (!f.title || (list[0]?.path === f.path && list[0].title === f.title)) return
  list = newer(list, f)
  stored('recent', JSON.stringify(list))
  heard.forEach((h) => h())
}

export const useRecent = () =>
  useSyncExternalStore(
    (f) => {
      heard.add(f)
      return () => void heard.delete(f)
    },
    () => list,
  )
