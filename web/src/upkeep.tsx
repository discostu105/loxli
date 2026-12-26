import { useEffect, useState } from 'react'
import { send, useLoad } from './api'
import { Asked, useChange } from './change'
import { Confirm } from './outside'
import { Icon, Row, Section, Wait } from './ui'
import { useTick } from './tick'
import { ended, size, stamp, updateText, type Backup, type Check, type Job, type Message } from './care'

// ── Messages ──────────────────────────────────────────────────────────────────

interface Inbox {
  now: Message[]
  past: Message[]
  /** How many are over; `past` has the newest */
  over: number
}

/** A message: one line, and all of it after a tap. */
function MessageCard({ m, changed }: { m: Message; changed: () => void }) {
  const [open, setOpen] = useState(false)
  const c = useChange(`messages/${m.uuid}`, changed, changed)
  const more = m.actions.filter((a) => a.id !== m.confirm)
  const where = [m.place, m.time && stamp(m.time), m.times > 1 && `${m.times} times`].filter(Boolean).join(' · ')
  return (
    <div className={`msg ${m.state === 'open' ? (m.severity >= 3 ? 'bad' : 'new') : ''}`}>
      <Icon name={m.state === 'open' ? 'look' : 'check'} />
      <div>
        <button className="msgh" aria-expanded={open} onClick={() => setOpen(!open)}>
          <span>
            <b>{[m.name, m.title].filter(Boolean).join(': ')}</b>
            <span className="m s">{where}</span>
          </span>
          <Icon name="down" />
        </button>
        {open && m.text && <p>{m.text}</p>}
        {open && m.state === 'confirmed' && <span className="m s">Confirmed. It goes when the cause is gone.</span>}
        {open && (m.actions.length > 0 || m.help) && (
          <div className="acts btns">
            {m.confirm !== null && (
              <button className="btn sm pri" disabled={c.busy} onClick={() => c.run({ action: m.confirm })}>
                Confirm
              </button>
            )}
            {more.map((a) => (
              <button key={a.id} className="btn sm" disabled={c.busy} onClick={() => c.run({ action: a.id })}>
                {a.title}
              </button>
            ))}
            {m.help && (
              <a className="lk" href={m.help} target="_blank" rel="noreferrer">
                What to do
              </a>
            )}
          </div>
        )}
        <Asked c={c} />
      </div>
    </div>
  )
}

const SHOW_MESSAGES = 4

/** What the Miniserver wants somebody to see. */
export function Messages() {
  const [all, setAll] = useState(false)
  const tick = useTick(60_000)
  const [changes, setChanges] = useState(0)
  const { data, error } = useLoad<Inbox | null>('messages', `${tick}/${changes}`)
  if (!data && !error) return null
  return (
    <Section title="Messages" id="messages">
      {!data && <Wait error={error} />}
      {data && (
        <>
          {data.now.some((m) => m.confirm !== null) && <p className="m">Confirm says that you have seen a message. It changes nothing in the house.</p>}
          <div className="card">
            {data.now.length === 0 && <Row lead={<Icon name="check" />} title="No messages" sub="The Miniserver reports nothing that needs you" />}
            {(all ? data.now : data.now.slice(0, SHOW_MESSAGES)).map((m) => (
              <MessageCard key={m.uuid} m={m} changed={() => setChanges((n) => n + 1)} />
            ))}
            {data.now.length > SHOW_MESSAGES && (
              <button className="more" aria-expanded={all} onClick={() => setAll(!all)}>
                {all ? 'Fewer' : `All ${data.now.length} messages`}
              </button>
            )}
          </div>
          {data.over > 0 && (
            <details className="fold">
              <summary>Earlier messages ({data.over})</summary>
              <div className="card">
                {data.past.map((m) => (
                  <MessageCard key={m.uuid} m={m} changed={() => {}} />
                ))}
              </div>
            </details>
          )}
        </>
      )}
    </Section>
  )
}

// ── Firewall ──────────────────────────────────────────────────────────────────

interface Firewall {
  /** How long everybody is kept out */
  lockdown: string | null
  kept: { ref: string; who: string; state: string; wrong: number | null }[]
}

/** Whom the Miniserver keeps out after wrong passwords. */
export function Blocked() {
  const tick = useTick(30_000)
  const [changes, setChanges] = useState(0)
  const { data, error } = useLoad<Firewall | null>('firewall', `${tick}/${changes}`)
  const again = () => setChanges((n) => n + 1)
  const c = useChange('firewall', again, again, 'Done.')
  if (!data && !error) return null
  return (
    <Section title="Blocked logins" id="blocked">
      <p className="m">After wrong passwords the Miniserver keeps an address or a user name out for a while.</p>
      {!data && <Wait error={error} />}
      {data && (
        <div className="card">
          {data.lockdown && (
            <Row
              lead={<Icon name="look" />}
              title="Everybody is kept out"
              sub={`Too many wrong logins. It ends in ${data.lockdown}.`}
              end={
                <button className="btn sm end2" disabled={c.busy} onClick={() => c.run({ do: 'lockdown' })}>
                  End it now
                </button>
              }
            />
          )}
          {data.kept.map((k) => (
            <Row
              key={k.ref}
              lead={<Icon name="user" />}
              title={k.who}
              sub={[k.state, k.wrong && (k.wrong === 1 ? '1 wrong login' : `${k.wrong} wrong logins`)].filter(Boolean).join(' · ')}
              end={
                <button className="btn sm end2" disabled={c.busy} aria-label={`Let ${k.who} in`} onClick={() => c.run({ do: 'one', ref: k.ref })}>
                  Let in
                </button>
              }
            />
          ))}
          {!data.lockdown && data.kept.length === 0 && <Row lead={<Icon name="check" />} title="Nobody is blocked" />}
          {data.kept.length > 1 && (
            <button className="more" disabled={c.busy} onClick={() => c.run({ do: 'all' })}>
              Let everybody in
            </button>
          )}
        </div>
      )}
      <Asked c={c} />
    </Section>
  )
}

// ── What runs ─────────────────────────────────────────────────────────────────

export interface Upkeep {
  job: Job | null
  check: Check | null
}

export type Care = ReturnType<typeof useUpkeep>

/** The backup, update or restart that runs, and the last one. */
export function useUpkeep() {
  const [ms, setMs] = useState(15_000)
  const [changes, setChanges] = useState(0)
  const { data } = useLoad<Upkeep>('upkeep', `${useTick(ms)}/${changes}`)
  const running = !!data?.job?.running
  useEffect(() => setMs(running ? 1500 : 15_000), [running])
  return { job: data?.job ?? undefined, check: data?.check ?? undefined, running, again: () => setChanges((n) => n + 1) }
}

function Progress({ job, again }: { job: Job; again: () => void }) {
  const [stopping, setStopping] = useState(false)
  const part = job.part === null ? undefined : Math.round(job.part * 100)
  return (
    <div className="job">
      <p role={part === undefined ? 'status' : undefined}>
        <b>{stopping && job.can_stop ? 'Stopping…' : job.step}</b>
      </p>
      {part !== undefined && (
        <span className="bar" role="progressbar" aria-label="How much is done" aria-valuenow={part} aria-valuemin={0} aria-valuemax={100}>
          <i style={{ width: `${part}%` }} />
        </span>
      )}
      <p className="m s">It goes on when you close this page.</p>
      {job.can_stop && (
        <button
          className="btn sm"
          disabled={stopping}
          onClick={() => {
            setStopping(true)
            send('DELETE', 'upkeep').then(again, () => setStopping(false))
          }}
        >
          {job.kind === 'backup' ? 'Stop' : 'Stop waiting'}
        </button>
      )}
    </div>
  )
}

const End = ({ job }: { job: Job }) => (
  <>
    {job.error && (
      <p className="err" role="alert">
        {job.error}
      </p>
    )}
    {job.done && (
      <p className="ok" role="status">
        <Icon name="check" />
        {job.done}
      </p>
    )}
    {job.notes.map((n) => (
      <p className="note wrap" key={n}>
        {n}
      </p>
    ))}
  </>
)

// ── Firmware and restart ──────────────────────────────────────────────────────

/** Under the Miniserver: is there a new firmware, and start it anew. */
export function Firmware({ care }: { care: Care }) {
  const { job, check, running, again } = care
  const look = useChange('firmware/check', again)
  const install = useChange('firmware/install', again)
  const restart = useChange('restart', again)
  if (job?.running && job.kind !== 'backup') return <Progress key={job.id} job={job} again={again} />
  const busy = running || look.busy || install.busy || restart.busy
  const start = (c: typeof look) => {
    for (const x of [look, install, restart]) x.clear()
    c.run({})
  }
  const text = check && updateText(check)
  return (
    <div className="job">
      {job && job.kind !== 'backup' && ended(job) && <End job={job} />}
      {text && (
        <p className={check.new ? '' : 'm'}>
          {check.new ? <b>{text}</b> : text} <span className="m s">Checked {stamp(check.at)}.</span>
        </p>
      )}
      {check?.remote && (
        <p className="note">
          Remote Connect needs firmware {check.remote[0]} or newer from {stamp(check.remote[1])}.
        </p>
      )}
      <div className="acts btns">
        {check?.new && (
          <button className="btn sm pri" disabled={busy} onClick={() => start(install)}>
            Install {check.new}
          </button>
        )}
        <button className="btn sm" disabled={busy} onClick={() => start(look)}>
          {check ? 'Check again' : 'Check for new firmware'}
        </button>
        <button className="btn sm" disabled={busy} onClick={() => start(restart)}>
          Restart
        </button>
      </div>
      {!check && <p className="m s">The check tells Loxone the serial number and the firmware of your Miniserver.</p>}
      <Asked c={look} />
      <Asked c={install} />
      <Asked c={restart} />
    </div>
  )
}

// ── Backups ───────────────────────────────────────────────────────────────────

export function Backups({ care }: { care: Care }) {
  const { job, running, again } = care
  const mine = job?.kind === 'backup' ? job : undefined
  const [changes, setChanges] = useState(0)
  const { data, error } = useLoad<Backup[]>('backups', `${mine?.id}/${mine?.running}/${changes}`)
  const make = useChange('backups', again)
  const [gone, setGone] = useState<Backup>()
  const [failed, setFailed] = useState('')
  const remove = (b: Backup) => {
    setGone(undefined)
    setFailed('')
    send('DELETE', `backups/${b.name}`)
      .catch((e: Error) => setFailed(e.message))
      .finally(() => setChanges((n) => n + 1))
  }
  return (
    <Section title="Backups" id="backups">
      <p className="m">A copy of the files on the Miniserver: the program, users, statistics and logs. The house keeps working meanwhile, only saving waits.</p>
      {!data && <Wait error={error} />}
      {data && (
        <div className="card">
          {mine?.running ? (
            <Progress key={mine.id} job={mine} again={again} />
          ) : (
            <div className="job">
              {mine && ended(mine) && <End job={mine} />}
              <div className="acts">
                <button className="btn sm" disabled={running || make.busy} onClick={() => make.run({})}>
                  Make a backup
                </button>
              </div>
              <Asked c={make} />
            </div>
          )}
          {data.map((b) => (
            <Row
              key={b.name}
              lead={<Icon name={b.broken || b.incomplete ? 'look' : 'file'} />}
              title={b.created === null ? b.name : stamp(b.created)}
              sub={b.broken ? `Cannot be read · ${size(b.bytes)}` : [b.incomplete && 'Not complete', size(b.bytes), `${b.files} files`, b.firmware && `firmware ${b.firmware}`].filter(Boolean).join(' · ')}
              end={
                <span className="acts end2">
                  <a className="btn sm" href={`/api/backups/${b.name}`} download>
                    Download
                  </a>
                  <button className="btn sm del" onClick={() => setGone(b)}>
                    Delete
                  </button>
                </span>
              }
            />
          ))}
        </div>
      )}
      {failed && (
        <p className="err" role="alert">
          {failed}
        </p>
      )}
      {gone && (
        <Confirm yes="Delete" done={() => remove(gone)} cancel={() => setGone(undefined)}>
          <b>Delete the backup{gone.created === null ? '' : ` from ${stamp(gone.created)}`}?</b>
          <p>It cannot be brought back.</p>
        </Confirm>
      )}
      <p className="m s">
        A backup holds keys and the hashes of passwords, so keep it to yourself. loxli can put back the program, but not yet a whole backup: it is for having the files when the SD card fails.
      </p>
    </Section>
  )
}
