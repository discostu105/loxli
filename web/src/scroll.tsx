import { useEffect, useLayoutEffect, useRef, type ReactNode } from 'react'
import { isNew, useHash } from './router'

const places = new Map<string, number>()

/** The part of a page that scrolls. It comes back where it was. `past` hears the
 * heading once it is out of sight. */
export function Scroll({ path, past, children }: { path: string; past: (heading: string) => void; children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const e = el.current
    if (!e) return
    if (!isNew()) e.scrollTop = places.get(path) ?? 0
    return () => {
      places.set(path, e.scrollTop)
      past('')
    }
  }, [path, past])
  // a link to a part of the page. What is above it may still load, until somebody scrolls
  const part = useHash().slice(1)
  useEffect(() => {
    const e = el.current
    if (!e || !part || !isNew()) return
    const jump = () => {
      const to = document.getElementById(part)
      if (to && e.contains(to)) to.scrollIntoView()
    }
    const watch = new MutationObserver(jump)
    const stop = () => watch.disconnect()
    jump()
    watch.observe(e, { childList: true, subtree: true })
    const later = setTimeout(stop, 6000)
    for (const by of ['wheel', 'touchstart', 'pointerdown', 'keydown']) e.addEventListener(by, stop, { once: true, passive: true })
    return () => {
      stop()
      clearTimeout(later)
    }
  }, [part])
  const scrolled = () => {
    const h = el.current?.querySelector('h1')
    past(h && h.getBoundingClientRect().bottom < el.current!.getBoundingClientRect().top ? (h.textContent ?? '') : '')
  }
  return (
    <div className="page" ref={el} onScroll={scrolled}>
      {children}
    </div>
  )
}

/** The room that the keyboard of a phone leaves. */
export function useKeyboard() {
  useEffect(() => {
    const v = visualViewport
    const root = document.documentElement.style
    const fit = () => {
      const open = v && v.scale === 1 && innerHeight - v.height > 100
      if (open) root.setProperty('--room', `${Math.round(v.height)}px`)
      else root.removeProperty('--room')
      // the tab bar would take what little room is left
      document.documentElement.toggleAttribute('data-kb', !!open)
      // Safari moves the page up instead
      if (open && v.offsetTop) scrollTo(0, 0)
    }
    v?.addEventListener('resize', fit)
    v?.addEventListener('scroll', fit)
    return () => {
      v?.removeEventListener('resize', fit)
      v?.removeEventListener('scroll', fit)
      root.removeProperty('--room')
    }
  }, [])
}
