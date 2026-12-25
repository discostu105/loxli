import { useEffect, useState } from 'react'
import { send, useLoad, type Loaded } from './api'
import type { Draft } from './changes'
import { ComparePage, SourceLink } from './compare'
import { lines, type Changed, type Save } from './saves'
import { Confirm, List, MoodList } from './outside'
import { go } from './router'
import { clock, day, when } from './time'
import { Icon, Link, Section, Wait } from './ui'
import { Places } from './views'

/** The server's answer to something delicate */
export const UNSURE = 'This needs a confirmation.'

/** Load saves, and again while loxli reads what old ones changed. */
function usePending<T>(path: string | null, again: unknown, pending: (data: T) => boolean): Loaded<T> {
  const [tick, setTick] = useState(0)
  const got = useLoad<T>(path, `${again} ${tick}`)
  const wait = got.data !== undefined && pending(got.data)
  useEffect(() => {
    if (!wait) return
    const t = setTimeout(() => setTick((n) => n + 1), 1500)
    return () => clearTimeout(t)
  }, [wait, tick])
  return got
}

export const useSaves = (query: string | null, again: unknown) => usePending<Save[]>(query === null ? null : `saves${query}`, again, (l) => l.some((s) => s.pending))

/** Changes in words, by what they are about. */
export function Words({ of }: { of: Changed }) {
  return (
    <>
      {of.lights.map((l) => (
        <div className="ch" key={l.uuid}>
          <div className="cht">
            <Link to={`/control/${l.uuid}`} className="b">
              {l.title}
            </Link>
            <Places of={l.uuid} />
          </div>
          <MoodList of={l.moods} />
        </div>
      ))}
      {of.groups.map((g, i) => (
        <div className="ch" key={i}>
          <div className="cht">
            {g.to ? (
              <Link to={g.to} className="b">
                {g.title}
              </Link>
            ) : (
              <b className="b">{g.title}</b>
            )}
            <Places of={g.at} />
          </div>
          <List of={g.lines} />
        </div>
      ))}
      {!!of.other.length && (
        <div className="ch">
          <b className="b">Also</b>
          <ul>
            {of.other.map((o, i) => (
              <li key={i} className="cht">
                <span>{o}</span>
                <Places of={of.other_at?.[i]} />
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  )
}

/** What a save changed, in a few lines. */
function Brief({ save, max = 2 }: { save: Save; max?: number }) {
  const all = lines(save.changes)
  if (save.pending) return <span className="m">Reading what it changed…</span>
  return (
    <>
      {all.slice(0, max).map((l, i) => (
        <span className="m" key={i}>
          {l}
        </span>
      ))}
      {all.length > max && <span className="m">and {all.length - max} more</span>}
    </>
  )
}

/** The saves, by day. `undo` is there while nothing else is going on. */
export function Saved({ list, undo }: { list: Save[]; undo?: (commit: string) => void }) {
  const days = [...new Set(list.map((s) => day(s.ts)))]
  return days.map((d) => (
    <div className="svd" key={d}>
      <h3>{d}</h3>
      <div className="card">
        {list
          .filter((s) => day(s.ts) === d)
          .map((s) => (
            <div className="row sv" key={s.commit}>
              <Link to={`/save/${s.commit}`}>
                <b>{s.subject}</b>
                <span className="m tn">{s.undone ? `${clock(s.ts)}, undone` : clock(s.ts)}</span>
                <Brief save={s} />
              </Link>
              {undo && s.can_undo && (
                <button className="btn sm" onClick={() => undo(s.commit)} aria-label={`Undo ${s.subject}`}>
                  Undo
                </button>
              )}
            </div>
          ))}
      </div>
    </div>
  ))
}

/** A save among what switched. */
export function SaveEvent({ save }: { save: Save }) {
  return (
    <Link to={`/save/${save.commit}`} className="row ev sv">
      <Icon name="check" />
      <div>
        <b>{save.subject}</b>
        <span className="m">{[save.undone ? 'Saved, undone later' : 'Saved', ...lines(save.changes).slice(0, 1)].join('. ')}</span>
      </div>
      <span className="m tn">{clock(save.ts)}</span>
    </Link>
  )
}

/** The saves that changed a control. */
export function ChangedHere({ uuid, again }: { uuid: string; again: unknown }) {
  const got = useSaves(`?control=${encodeURIComponent(uuid)}`, again)
  const [all, setAll] = useState(false)
  // a save loxli still reads may not be about this control
  const data = got.data?.filter((s) => !s.pending)
  if (!data?.length) return null
  return (
    <Section title="What changed here">
      <div className="card">
        {(all ? data : data.slice(0, 3)).map((s) => (
          <Link to={`/save/${s.commit}`} className="row sv" key={s.commit}>
            <div>
              {lines(s.changes, uuid).map((l, i) => (
                <b key={i}>{l}</b>
              ))}
              <span className="m">{s.undone ? `${when(s.ts)}, undone later` : when(s.ts)}</span>
            </div>
          </Link>
        ))}
      </div>
      {!all && data.length > 3 && (
        <button className="lk" onClick={() => setAll(true)}>
          Show {data.length - 3} more
        </button>
      )}
    </Section>
  )
}

interface Whole {
  save: Save
  files: Draft['files']
}

const useSave = (commit: string, again: unknown) => usePending<Whole>(`saves/${commit}`, again, (w) => w.save.pending)

/** One save: what it changed, and the way to its source. `idle`: nothing is unsaved or being saved. */
export function SavePage({ commit, idle, again }: { commit: string; idle: boolean; again: unknown }) {
  const { data, error } = useSave(commit, again)
  const [problem, setProblem] = useState('')
  const [ask, setAsk] = useState(false)
  if (!data) return <Wait error={error} />
  const { save, files } = data
  const undo = (confirmed: boolean) => {
    setProblem('')
    setAsk(false)
    send('POST', `saves/${commit}/undo`, confirmed ? { confirmed } : undefined).then(
      // where the save shows how far it is
      () => go('/changes'),
      (e: Error) => (e.message === UNSURE ? setAsk(true) : setProblem(e.message)),
    )
  }
  const words = save.changes && lines(save.changes).length > 0
  return (
    <>
      <div>
        <h1>{save.subject}</h1>
        <p className="m">
          Saved {when(save.ts)}
          {save.undone && ', undone later'}
        </p>
      </div>
      {save.pending ? (
        <p className="m" role="status">
          Reading what it changed…
        </p>
      ) : words ? (
        <div className="card">
          <Words of={save.changes!} />
        </div>
      ) : (
        <p className="m">{save.changes ? 'It changed nothing in the program.' : 'loxli cannot tell what this save changed in the program. The source shows it.'}</p>
      )}
      {Object.keys(files).length > 0 && (
        <div className="card">
          <SourceLink files={files} to={`/save/${commit}/source`} />
        </div>
      )}
      {problem && (
        <div className="note" role="alert">
          <b>That did not work</b>
          <p>{problem}</p>
        </div>
      )}
      {ask ? (
        <Confirm yes="Undo" done={() => undo(true)} cancel={() => setAsk(false)}>
          <b>This may be about doors, alarms, access or heating. Undo it?</b>
        </Confirm>
      ) : (
        save.can_undo && (
          <>
            <div className="acts">
              <button className="btn" disabled={!idle} onClick={() => undo(false)}>
                Undo this save
              </button>
            </div>
            <p className="m s">{idle ? 'Undo is a save too. It restarts the program of the Miniserver.' : 'Save or discard your changes first.'}</p>
          </>
        )
      )}
    </>
  )
}

/** The source before and after a save. */
export function SaveSource({ commit }: { commit: string }) {
  const { data, error } = useSave(commit, 0)
  if (!data) return <Wait error={error} />
  return <ComparePage files={data.files} none="This save changed no source." open="Open" />
}
