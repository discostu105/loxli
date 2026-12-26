import { useState } from 'react'
import { load } from './api'
import { Confirm, type Outside } from './outside'
import { Icon, Link } from './ui'

/** What the server asks before it changes something. */
export interface Question {
  title: string
  text: string[]
  yes: string
}

export interface Answer {
  ask?: Question
  uuid?: string
  warnings?: string[]
}

export const post = <T,>(path: string, body: unknown) => load<T>(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })

/** Something the Miniserver changes at once, maybe after a question. `then`
 * hears the end; `failed`, that it may be done all the same. `text` says that
 * it worked. */
export function useChange(path: string, then: (a: Answer) => void, failed?: () => void, text?: string) {
  const [ask, setAsk] = useState<{ q: Question; body: object }>()
  const [done, setDone] = useState<string[]>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const clear = () => {
    setAsk(undefined)
    setDone(undefined)
    setError('')
  }
  const run = (body: object, confirmed = false) => {
    clear()
    setBusy(true)
    return post<Answer>(path, { ...body, confirmed })
      .then(
        (a) => {
          if (a.ask) return setAsk({ q: a.ask, body })
          setDone(a.warnings ?? [])
          then(a)
        },
        (e: Error) => {
          setError(e.message)
          failed?.()
        },
      )
      .finally(() => setBusy(false))
  }
  return { run, busy, ask, error, text: done && text, warnings: done ?? [], yes: () => ask && run(ask.body, true), no: () => setAsk(undefined), clear }
}

export type Change = ReturnType<typeof useChange>

/** The question of a change, and how it ended. */
export const Asked = ({ c }: { c: Change }) => (
  <>
    {c.busy && (
      <p className="m" role="status">
        Asking the Miniserver…
      </p>
    )}
    {c.error && (
      <p className="err" role="alert">
        {c.error}
      </p>
    )}
    {c.text && (
      <p className="ok" role="status">
        <Icon name="check" />
        {c.text}
      </p>
    )}
    {c.warnings.map((w) => (
      <p className="note wrap" key={w}>
        {w}
      </p>
    ))}
    {c.ask && (
      <Confirm yes={c.ask.q.yes} done={c.yes} cancel={c.no}>
        <b>{c.ask.q.title}</b>
        {c.ask.q.text.map((t) => (
          <p key={t}>{t}</p>
        ))}
      </Confirm>
    )}
  </>
)

/** The Miniserver has users the program does not have yet. */
export function TakeOver({ outside }: { outside?: Outside }) {
  if (!outside?.app.some((a) => a.people)) return null
  return (
    <div className="note cdr">
      <div>
        <b>One more step</b>
        <p>The Miniserver works with the changed users already, but your program does not have them yet. Take them over, and they stay. Until then nothing can be saved.</p>
      </div>
      <Link to="/changes" className="btn sm">
        Take them over
      </Link>
    </div>
  )
}
