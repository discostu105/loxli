// "Find a key": press it on the wall, and its editor opens.

import { useEffect, useState } from 'react'
import { load, type ApiError } from './api'
import { go } from './router'
import { Link } from './ui'

interface Pressed {
  /** The number of the latest sign */
  seq: number
  /** Newest first */
  keys: { uuid: string; name: string }[]
  /** What switched without a key that loxli knows */
  others: { control: string; title: string; by: string }[]
  /** In the first answer: how many keys a press cannot find */
  silent?: number
}

const EVERY = 1000
/** Nobody waits longer at a switch */
const GIVE_UP = 2 * 60 * 1000

/** Which keys a press does not find. */
export const silentText = (n: number): string =>
  n === 0
    ? ''
    : n === 1
      ? '1 key cannot be found this way: it does nothing yet, or only switches a switch. Pick it from the switches below.'
      : `${n} keys cannot be found this way: they do nothing yet, or only switch a switch. Pick them from the switches below.`

/** What switched, and what the Miniserver says did it. */
export const otherText = (o: Pressed['others'][number]): string =>
  `${o.title} switched${o.by ? `, by ${o.by}` : ''}. That was no key that loxli knows.`

export function FindKey() {
  const [on, setOn] = useState(false)
  const [others, setOthers] = useState<Pressed['others']>([])
  const [note, setNote] = useState('')
  const [silent, setSilent] = useState(0)
  useEffect(() => {
    if (!on) return
    let gone = false
    let timer = 0
    // signs count from the first answer on
    let from: number | undefined
    const began = Date.now()
    const ask = () =>
      load<Pressed>(from === undefined ? 'pressed' : `pressed?after=${from}`).then(
        (got) => {
          if (gone) return
          from ??= got.seq
          if (got.silent !== undefined) setSilent(got.silent)
          if (got.keys.length) {
            setOn(false)
            go(`/switches#${got.keys[0].uuid}`)
            return
          }
          setOthers(got.others)
          if (Date.now() - began > GIVE_UP) {
            setOn(false)
            setNote('No key was noticed.')
            return
          }
          timer = window.setTimeout(ask, EVERY)
        },
        (e: ApiError) => {
          if (gone) return
          setOn(false)
          setNote(e.message)
        },
      )
    ask()
    return () => {
      gone = true
      clearTimeout(timer)
    }
  }, [on])
  const start = () => {
    setOthers([])
    setNote('')
    setOn(true)
  }
  if (!on)
    return (
      <div className="find">
        <button className="btn" onClick={start}>
          Find a key
        </button>
        {note && (
          <p className="m s" role="status">
            {note} loxli notices a key when it switches a light or a blind, or when its input is shown in the app.
          </p>
        )}
      </div>
    )
  return (
    <div className="card find on" role="status">
      <div className="ch">
        <div className="hd">
          <b className="b">Press the key on the wall</b>
          <button className="btn sm" onClick={() => setOn(false)}>
            Stop
          </button>
        </div>
        <span className="m s">Its page opens a few seconds after it switched a light or a blind.</span>
        {silent > 0 && <span className="s">{silentText(silent)}</span>}
      </div>
      {others.map((o) => (
        <div className="ch" key={o.control}>
          <span className="s">{otherText(o)}</span>
          <Link to={`/control/${o.control}`} className="lk">
            What can switch {o.title}
          </Link>
        </div>
      ))}
    </div>
  )
}
