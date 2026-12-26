import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Icon } from './ui'

/** Somebody has a keyboard: a phone would cover half of the page with one. */
export const typing = () => matchMedia('(hover: hover) and (pointer: fine)').matches

/** A dialog that edits something. `done` fails with what to tell the person. */
export function Dialog(p: {
  title: string
  children: ReactNode
  done?: () => Promise<unknown>
  doneText?: string
  ready?: boolean
  extra?: ReactNode
  /** What kind of dialog it is, above its title */
  kind?: string
  close: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    if (ref.current?.open) return
    ref.current?.showModal()
    const first = typing() && ref.current?.querySelector<HTMLInputElement>('.db :is(input:not([type=checkbox], [type=radio]), textarea):not(:disabled)')
    if (!first) return ref.current?.focus()
    first.focus()
    if (first.type !== 'time') first.select()
  }, [])
  const submit = async () => {
    if (!p.done || busy || p.ready === false) return
    setBusy(true)
    setError('')
    try {
      await p.done()
      p.close()
    } catch (e) {
      setError((e as Error).message)
      setBusy(false)
    }
  }
  return (
    <dialog ref={ref} tabIndex={-1} onClose={p.close} aria-label={p.title} onClick={(e) => e.target === ref.current && p.close()}>
      <form
        className="dlg"
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        <header>
          <span className="m">{p.kind ?? 'Edit'}</span>
          <button type="button" className="ib" aria-label="Close" onClick={p.close}>
            <Icon name="close" />
          </button>
        </header>
        <h2 className="dt">{p.title}</h2>
        <div className="db">
          {p.children}
          {error && (
            <p className="err" role="alert">
              {error}
            </p>
          )}
        </div>
        <div className="acts">
          {p.extra}
          <span className="sp" />
          <button type="button" className="btn" onClick={p.close}>
            {p.done ? 'Cancel' : 'Close'}
          </button>
          {p.done && (
            <button className="btn pri" disabled={busy || p.ready === false}>
              {busy ? 'Checking…' : (p.doneText ?? 'Done')}
            </button>
          )}
        </div>
      </form>
    </dialog>
  )
}
