import { useEffect, useState } from 'react'

/** Counts up every `ms` while the page is open. */
export function useTick(ms: number): number {
  const [n, setN] = useState(0)
  useEffect(() => {
    const t = setInterval(() => document.visibilityState === 'visible' && setN((n) => n + 1), ms)
    return () => clearInterval(t)
  }, [ms])
  return n
}
