import { useEffect, useState } from 'react'
import { ApiError, send } from './api'
import { SourceLink } from './compare'
import { DraftDay } from './simulated'
import { base, sourcePath } from './files'
import { Saved, UndoWords, UNSURE, useSaves, Words } from './history'
import { Confirm, List, open as unsettled, OutsideChanges, type MoodChange, type Outside } from './outside'
import type { Save } from './saves'
import { when } from './time'
import { Icon, Link, Section, Wait } from './ui'

export interface Draft {
  files: Record<string, { before: string; after: string }>
  changes: {
    lights: {
      uuid: string
      title: string
      moods: MoodChange[]
    }[]
    /** `at`: its block */
    groups: { title: string; to?: string; at?: string; lines: string[] }[]
    other: string[]
    /** The block of each */
    other_at?: (string | null)[]
  } | null
  error: string | null
  /** Where the error is */
  place?: { file: string; line: number } | null
  /** What it changes about doors, alarms and the like */
  delicate?: string[]
}

export interface Saving {
  running: boolean
  step: string
  error: string | null
  warning: string | null
}

/** How many things a draft changes, as Changes lists them: a block with two new settings is one. */
export function count(d: Draft | undefined): number {
  if (!d || !Object.keys(d.files).length) return 0
  const n = (d.changes?.lights.length ?? 0) + (d.changes?.groups.length ?? 0) + (d.changes?.other.length ?? 0)
  return Math.max(1, n)
}

export const things = (n: number) => (n === 1 ? '1 thing' : `${n} things`)

function Pending({ draft }: { draft: Draft }) {
  return (
    <>
      {draft.changes && (
        <div className="card">
          <Words of={draft.changes} />
        </div>
      )}
      <div className="card">
        <SourceLink files={draft.files} />
      </div>
    </>
  )
}

/** How many saves the list starts with. */
const PAGE = 30

/** Where to fix a mistake. */
const fixAt = (d?: Draft) => d?.error && d.place && sourcePath(d.place.file, [d.place.line, d.place.line])

/** Look for changes from outside. */
const check = (auto: boolean) => send('POST', 'outside/check', { auto })

export function ChangesPage({ draft, saving, fresh, outside }: { draft?: Draft; saving?: Saving; fresh: number; outside?: Outside }) {
  const [shown, setShown] = useState(PAGE)
  const saves = useSaves(`?limit=${shown}`, `${fresh} ${saving?.running}`)
  const [error, setError] = useState('')
  const [ask, setAsk] = useState<'save' | 'discard'>()
  const [undoing, setUndoing] = useState<{ save: Save; sure?: boolean }>()
  const run = (method: string, path: string, body?: unknown) => {
    setError('')
    setAsk(undefined)
    setUndoing(undefined)
    return send(method, path, body).catch((e: Error) => setError(e.message))
  }
  const undo = (save: Save, sure?: boolean) => {
    setError('')
    setUndoing(undefined)
    send('POST', `saves/${save.commit}/undo`, sure ? { confirmed: true } : undefined).catch((e: Error) => (e.message === UNSURE ? setUndoing({ save, sure: true }) : setError(e.message)))
  }
  const [checking, setChecking] = useState(false)
  const look = (auto: boolean) => {
    setChecking(true)
    if (!auto) setError('')
    check(auto)
      .catch((e: ApiError) => {
        // while saving, the save checks
        if (!auto || e.status !== 409) setError(e.message)
      })
      .finally(() => setChecking(false))
  }
  useEffect(() => look(true), [])
  const open = count(draft) > 0
  const kept = outside?.kept ?? []
  const delicate = (open && draft?.delicate) || []
  const save = () => (kept.length || delicate.length ? setAsk('save') : run('POST', 'save'))
  const running = saving?.running ?? false
  const problem = error || draft?.error || (!running && saving?.error) || ''
  return (
    <>
      <div className="hd">
        <h1>Changes</h1>
        {outside?.project && (
          <button className="btn sm" disabled={checking || running} onClick={() => look(false)}>
            Check
          </button>
        )}
      </div>
      {checking && outside?.project ? (
        <p className="m s" role="status">
          Looking for changes from outside…
        </p>
      ) : (
        !!outside?.checked && !outside.error && <p className="m s">Checked {when(outside.checked)}</p>
      )}
      {outside?.warning && <p className="note wrap">{outside.warning}</p>}
      {outside?.error && !checking && (
        <div className="note">
          <b>Could not look for changes from outside</b>
          <p>{outside.error}</p>
        </div>
      )}
      {outside && <OutsideChanges outside={outside} busy={checking || running} draft={open || kept.length > 0} delicate={[...kept, ...delicate]} />}
      {!!outside?.brought.length && (
        <Section title="New from another computer">
          <div className="card">
            {outside.brought.map((b, i) => (
              <div className="row" key={i}>
                <div>{b}</div>
              </div>
            ))}
          </div>
        </Section>
      )}
      {!open && !kept.length && !unsettled(outside) && !running && saving?.step === 'Saved' && !saving.error && (
        <div className="card pad okc" role="status">
          <Icon name="check" />
          <div>
            <b>Saved</b>
            <p className="m">The Miniserver runs your changes.</p>
            {saving.warning && <p className="err">{saving.warning}</p>}
          </div>
        </div>
      )}
      {running && (
        <div className="card pad" role="status">
          <p className="st">{saving?.step}</p>
          <p className="m s">This takes up to a minute. You can leave this page.</p>
        </div>
      )}
      {problem && (
        <div className="note" role="alert">
          <b>{error ? 'That did not work' : 'Not saved'}</b>
          <p>{problem}</p>
          {!error && draft?.place && fixAt(draft) && (
            <p>
              <Link to={fixAt(draft) || ''} className="lk">
                Fix it in {base(draft.place.file)}, line {draft.place.line}
              </Link>
            </p>
          )}
        </div>
      )}
      {((open && draft) || kept.length > 0) && (
        <Section title="Not saved yet">
          {kept.length > 0 && (
            <div className="card">
              <div className="ch">
                <b className="b">Yours instead of what the Miniserver has</b>
                <List of={kept} />
              </div>
            </div>
          )}
          {open && draft && <Pending draft={draft} />}
          {open && draft && !draft.error && <DraftDay again={fresh} />}
          {!running &&
            (ask === 'discard' ? (
              <Confirm yes="Discard" done={() => run('DELETE', 'draft')} cancel={() => setAsk(undefined)}>
                <b>{things(count(draft))} will be as before. You cannot get the changes back.</b>
              </Confirm>
            ) : ask ? (
              <Confirm yes="Save" done={() => run('POST', 'save', { confirmed: true })} cancel={() => setAsk(undefined)}>
                {kept.length > 0 && (
                  <>
                    <b>This overwrites what somebody changed on the Miniserver:</b>
                    <List of={kept} />
                  </>
                )}
                {delicate.length > 0 && (
                  <>
                    <b>This may be about doors, alarms, access or heating:</b>
                    <List of={delicate} />
                  </>
                )}
              </Confirm>
            ) : (
              <>
                <div className="acts">
                  {open && (
                    <button className="btn" onClick={() => setAsk('discard')}>
                      Discard all
                    </button>
                  )}
                  <button className="btn pri sp" disabled={!!draft?.error || checking || unsettled(outside)} onClick={save}>
                    Save
                  </button>
                </div>
                <p className="m s">Saving restarts the program of the Miniserver. That takes a few seconds.</p>
              </>
            ))}
        </Section>
      )}
      {!open && !kept.length && !unsettled(outside) && !running && !saves.data?.length && <p className="m">Nothing changed yet. Open a light or a wall switch to change it.</p>}
      {saves.error && <Wait error={saves.error} />}
      {!!saves.data?.length && (
        <Section title="Saved">
          <Saved list={saves.data} undo={!open && !kept.length && !running ? (save) => setUndoing({ save }) : undefined} />
          {saves.data.length >= shown && (
            <button className="lk" onClick={() => setShown(shown * 4)}>
              Show older saves
            </button>
          )}
          {undoing && (
            <Confirm key={undoing.save.commit + undoing.sure} yes="Undo" done={() => undo(undoing.save, undoing.sure)} cancel={() => setUndoing(undefined)}>
              <UndoWords save={undoing.save} sure={undoing.sure} />
            </Confirm>
          )}
        </Section>
      )}
    </>
  )
}

/** The bar above the search while something is unsaved. */
export function DraftBar({ draft, saving, outside, review = 'Review' }: { draft?: Draft; saving?: Saving; outside?: Outside; review?: string }) {
  const n = count(draft) + (outside?.kept.length ?? 0)
  if (saving?.running)
    return (
      <Link to="/changes" className="draft">
        <span className="st">{saving.step}</span>
      </Link>
    )
  if (unsettled(outside))
    return (
      <Link to="/changes" className="draft out">
        Something changed outside your draft
        <span className="btn sm">Review</span>
      </Link>
    )
  if (!n) return null
  if (draft?.error)
    return (
      <Link to={fixAt(draft) || '/changes'} className="draft out">
        A mistake in the source
        <span className="btn sm">Fix</span>
      </Link>
    )
  return (
    <Link to="/changes" className="draft">
      {things(n)} changed, not saved
      <span className="btn sm">{review}</span>
    </Link>
  )
}
