import { useSyncExternalStore } from 'react'
import { stored } from './stored'

// The controls somebody pinned to Home, in this browser.

const heard = new Set<() => void>()
let list: string[] = read()

function read(): string[] {
  try {
    const l: unknown = JSON.parse(stored('pins') ?? '[]')
    return Array.isArray(l) ? l.filter((x): x is string => typeof x === 'string') : []
  } catch {
    return []
  }
}

export function togglePin(uuid: string) {
  list = list.includes(uuid) ? list.filter((p) => p !== uuid) : [...list, uuid]
  stored('pins', JSON.stringify(list))
  heard.forEach((f) => f())
}

export const usePins = () =>
  useSyncExternalStore(
    (f) => {
      heard.add(f)
      return () => void heard.delete(f)
    },
    () => list,
  )
