import { useEffect, useRef, useState, type ReactNode } from 'react'
import { load, send, useLoad } from './api'
import { EMPTY, ends, numbersOf, pageOf, runs, sorted, STAYS, told, type Fields, type Found, type Job } from './pair'
import { go, useHash } from './router'
import type { BlockView } from './setting'
import { Icon, Link, Row, Section, Wait } from './ui'

interface Base {
  serial: string
  name: string
}

type Tech = 'tree' | 'air'

interface Search {
  tech?: Tech
  /** One base only */
  base?: string
  /** The device that is to be replaced */
  replaces?: string
}

const post = <T,>(path: string, body: unknown) => load<T>(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })

/** The search of this page. The server ends it when no page asks for it. */
function useJob(replaces: string | null) {
  const [job, setJob] = useState<Job>()
  const [error, setError] = useState('')
  const mine = useRef<number>(undefined)
  const take = (j: Job) => {
    mine.current = j.id
    setJob(j)
    setError('')
  }
  const fail = (e: Error) => setError(e.message)
  // one that runs already, after the page was loaded again
  useEffect(() => {
    let gone = false
    load<Job>('pairing').then((j) => !gone && mine.current === undefined && runs(j) && j.replaces === replaces && take(j), () => {})
    return () => {
      gone = true
    }
  }, [replaces])
  const running = runs(job)
  useEffect(() => {
    if (!running) return
    const t = setInterval(
      () =>
        load<Job>('pairing').then((j) => {
          if (j.id === mine.current) return take(j)
          mine.current = undefined
          setJob(undefined)
          setError('Somebody started another search.')
        }, fail),
      1500,
    )
    return () => clearInterval(t)
  }, [running])
  const searching = useRef(false)
  searching.current = job?.step === 'searching'
  useEffect(
    () => () => {
      if (searching.current) send('DELETE', 'pairing').catch(() => {})
    },
    [],
  )
  return {
    job,
    error: error || job?.error || '',
    start: (what: Search) => post<Job>('pairing', what).then(take, fail),
    stop: () => send('DELETE', 'pairing').catch(fail),
    pair: (f: Found, body: unknown) => post<Job>(`pairing/${mine.current}/${encodeURIComponent(f.serial)}`, body).then(take, fail),
    again: () => {
      mine.current = undefined
      setJob(undefined)
      setError('')
    },
  }
}

type Search1 = ReturnType<typeof useJob>

const Problem = ({ text }: { text: string }) =>
  text ? (
    <p className="err" role="alert">
      {text}
    </p>
  ) : null

const Mode = () => (
  <ul className="nms">
    <li>It has to be in pairing mode: its status light flashes red, green and orange.</li>
    <li>With a battery: take the battery out and put it in again. If it has a pairing button, hold it for 5 seconds right after that.</li>
    <li>Without a battery: switch its power off for 10 seconds. Pairing mode starts about 2 minutes after the power is back.</li>
  </ul>
)

const Cable = () => (
  <ul className="nms">
    <li>It shows up by itself once it is connected and has power.</li>
    <li>A device that is still paired with another Miniserver does not show up.</li>
  </ul>
)

const Tips = ({ tech }: { tech: Tech }) => (tech === 'air' ? <Mode /> : <Cable />)

/** What is searched, and what was found. */
function Finding({ s, page, tech, restart }: { s: Search1; page: string; tech: Tech; restart: () => void }) {
  const job = s.job!
  const on = job.step === 'searching'
  const { fit, other } = sorted(job.found)
  const row = (f: Found) => (
    <Row
      key={f.serial}
      to={pageOf(page, f)}
      lead={<Icon name="device" />}
      title={f.name ?? f.kind}
      sub={[f.name && f.kind, f.serial, f.via].filter(Boolean).join(', ')}
    />
  )
  return (
    <>
      <div className="card nowc" role="status">
        <Icon name={on ? 'find' : 'look'} />
        <div>
          <b className={on ? 'srch' : ''}>{on ? 'Searching' : job.found.length ? 'The search has ended' : 'No new device showed up'}</b>
          {on && <span className="m">{[job.on && `On ${job.on}`, ends(job.left)].filter(Boolean).join('. ')}.</span>}
        </div>
        <button className="btn sm" onClick={on ? s.stop : restart}>
          {on ? 'Stop' : 'Search again'}
        </button>
      </div>
      <Problem text={s.error} />
      {job.warnings.map((w) => (
        <p className="note wrap" key={w}>
          {w}
        </p>
      ))}
      {fit.length > 0 && (
        <Section title={job.replaces ? 'Fits' : 'Found'}>
          <div className="card">{fit.map(row)}</div>
        </Section>
      )}
      {other.length > 0 && (
        <Section title="Another kind of device">
          <div className="card">{other.map(row)}</div>
        </Section>
      )}
      {!job.found.length && (
        <Section title={on ? 'While you wait' : 'What to check'}>
          <Tips tech={tech} />
        </Section>
      )}
    </>
  )
}

/** Look which one it is. */
function Flash({ job, f }: { job: Job; f: Found }) {
  const [on, setOn] = useState(false)
  const [failed, setFailed] = useState('')
  const flash = () => {
    setOn(true)
    setFailed('')
    send('POST', `pairing/${job.id}/${encodeURIComponent(f.serial)}/flash`)
      .catch((e: Error) => setFailed(e.message))
      .finally(() => setOn(false))
  }
  // the Miniserver reaches it only while it searches
  if (job.step !== 'searching') return null
  return (
    <div>
      <button type="button" className="btn" disabled={on} onClick={flash}>
        {on ? 'Flashing…' : 'Make it flash'}
      </button>
      <p className="m">To see which one it is.</p>
      <Problem text={failed} />
    </div>
  )
}

const What = ({ title, f }: { title: string; f: Found }) => (
  <div>
    <h1>{title}</h1>
    <p className="m">
      {f.kind}, serial number {f.serial}
    </p>
  </div>
)

function Paired({ s, children }: { s: Search1; children: ReactNode }) {
  const { done, warnings } = s.job!
  if (!done) return null
  return (
    <>
      <div>
        <h1>{done.replaced ? 'Replaced' : 'Paired'}</h1>
        <p className="m">
          {done.name}: {done.kind}, serial number {done.serial}
        </p>
      </div>
      {warnings.map((w) => (
        <p className="note wrap" key={w}>
          {w}
        </p>
      ))}
      <Section title="One more step">
        <p>
          The Miniserver works with the device now, but your program does not have it yet. Take it over, and it stays. Until then nothing
          can be saved.
        </p>
        <div className="acts btns">
          <Link to="/changes" className="btn pri">
            Take it over
          </Link>
          {children}
        </div>
        {!done.replaced && <p className="m">Then connect it in Config: open the device there to see its inputs and outputs.</p>}
      </Section>
    </>
  )
}

// ── A new device ──────────────────────────────────────────────────────────────

const NEW = '/devices/new'

/** Search for a new device and pair it. */
export function AddDevice() {
  const s = useJob(null)
  const [what, setWhat] = useState<Search>({ tech: 'tree' })
  const hash = useHash()
  const start = (w: Search) => {
    setWhat(w)
    s.start(w)
  }
  const { job } = s
  const another = () => {
    s.again()
    go(NEW, true)
  }
  if (job?.step === 'done')
    return (
      <Paired s={s}>
        <button className="btn" onClick={another}>
          Add another
        </button>
      </Paired>
    )
  const chosen = job?.found.find((f) => pageOf('', f) === hash)
  if (job && chosen) return <Pair key={chosen.serial} s={s} job={job} f={chosen} />
  return (
    <>
      <div>
        <h1>Add a device</h1>
        <p className="m">loxli searches for devices your Miniserver does not know yet. You pick one, name it and pair it.</p>
      </div>
      {job ? <Finding s={s} page={NEW} tech={what.tech!} restart={() => start(what)} /> : <Where start={start} error={s.error} />}
    </>
  )
}

function Where({ start, error }: { start: (s: Search) => void; error: string }) {
  const { data, error: failed } = useLoad<Record<Tech, Base[]>>('pairing/places')
  if (!data) return <Wait error={failed} />
  const part = (tech: Tech, title: string, sub: string, one: string) =>
    data[tech].length > 0 && (
      <div>
        <div className="card">
          <button className="row" onClick={() => start({ tech })}>
            <Icon name="find" />
            <div>
              <b>{title}</b>
              <span className="m">{sub}</span>
            </div>
          </button>
        </div>
        {data[tech].length > 1 && (
          <details className="fold">
            <summary>
              {one} ({data[tech].length})
            </summary>
            <div className="card">
              {data[tech].map((b) => (
                <button className="row" key={b.serial} onClick={() => start({ tech, base: b.serial })}>
                  <Icon name="device" />
                  <div>
                    <b>{b.name || b.serial}</b>
                    <span className="m">{b.serial}</span>
                  </div>
                </button>
              ))}
            </div>
          </details>
        )}
      </div>
    )
  return (
    <>
      <Problem text={error} />
      {part('tree', 'Search for a Tree device', 'It is connected by cable', 'Search on one Tree connection only')}
      {part('air', 'Search for an Air device', 'It is connected by radio', 'Search with one Air base only')}
      {!data.tree.length && !data.air.length && <p className="note">The Miniserver has no Tree connection and no Air base.</p>}
    </>
  )
}

interface Offer {
  rooms: { uuid: string; name: string }[]
  switchboards: string[]
}

/** Not the name of a switchboard: it has a slash. */
const FRESH = '/new'

function Pair({ s, job, f }: { s: Search1; job: Job; f: Found }) {
  const { data, error } = useLoad<Offer>(`pairing/${job.id}/${encodeURIComponent(f.serial)}`)
  const [form, setForm] = useState<Fields>({ ...EMPTY, name: f.name ?? '' })
  const [fresh, setFresh] = useState(false)
  const busy = job.step === 'pairing'
  const set = (more: Partial<Fields>) => setForm((v) => ({ ...v, ...more }))
  const text = (key: keyof Fields, label: string, help?: string) => (
    <label className="lab">
      {label}
      <input className="field" value={form[key]} autoComplete="off" onChange={(e) => set({ [key]: e.target.value })} />
      {help && <span className="m">{help}</span>}
    </label>
  )
  const number = (key: 'row' | 'column', label: string) => (
    <label className="lab">
      {label}
      <input className="field" type="number" min={1} max={100} value={form[key]} onChange={(e) => set({ [key]: e.target.value })} />
    </label>
  )
  const takes = (key: Found['takes'][number]) => f.takes.includes(key)
  if (!data) return <Wait error={error} />
  return (
    <>
      <What title="Pair this device" f={f} />
      <Flash job={job} f={f} />
      <form
        className="mk1"
        onSubmit={(e) => {
          e.preventDefault()
          if (!busy && form.name.trim()) s.pair(f, told(f, form))
        }}
      >
        {text('name', 'Name')}
        {takes('room') && (
          <label className="lab">
            Room
            <select className="field" value={form.room} onChange={(e) => set({ room: e.target.value })}>
              <option value="">No room</option>
              {data.rooms.map((r) => (
                <option key={r.uuid} value={r.uuid}>
                  {r.name}
                </option>
              ))}
            </select>
          </label>
        )}
        {takes('place') && text('place', 'Where it is mounted', 'Such as Ceiling or Next to the door. It may stay empty.')}
        {takes('switchboard') && (
          <label className="lab">
            Switchboard
            <select
              className="field"
              value={fresh ? FRESH : form.switchboard}
              onChange={(e) => {
                setFresh(e.target.value === FRESH)
                set({ switchboard: e.target.value === FRESH ? '' : e.target.value })
              }}
            >
              <option value="">None</option>
              {data.switchboards.map((b) => (
                <option key={b} value={b}>
                  {b}
                </option>
              ))}
              <option value={FRESH}>A new one…</option>
            </select>
          </label>
        )}
        {fresh && text('switchboard', 'Name of the new switchboard')}
        {form.switchboard.trim() && takes('row') && number('row', 'Row in the switchboard')}
        {form.switchboard.trim() && takes('column') && number('column', 'Position in the row')}
        {text('description', 'Description', 'A note for yourself. It may stay empty.')}
        <p className="m">The Miniserver pairs it right away, not when you save.</p>
        <Problem text={s.error} />
        <div className="acts">
          <button className="btn pri" disabled={busy || !form.name.trim()}>
            {busy ? 'Pairing…' : 'Pair'}
          </button>
          <span className="m" role="status">
            {busy ? 'This can take a minute. Leave the device where it is.' : !form.name.trim() && 'It needs a name.'}
          </span>
        </div>
      </form>
    </>
  )
}

// ── A new device for an old one ───────────────────────────────────────────────

interface Old {
  uuid: string
  title: string
  type: string
  serial: string | null
  /** The settings that say which device it is, if no search finds it */
  numbers: string[]
}

const Instead = ({ old }: { old: Old }) => (
  <div>
    <h1>Replace {old.title}</h1>
    <p className="m">For a device that is broken. A new one of the same kind takes its place: name, room and connections stay.</p>
  </div>
)

/** Put a new device in the place of one that is broken. */
export function ReplaceDevice({ uuid, draft }: { uuid: string; draft: number }) {
  const { data: old, error } = useLoad<Old>(`devices/${uuid}`, draft)
  if (!old) return <Wait error={error} />
  return old.numbers.length ? <NewNumber old={old} draft={draft} /> : <SearchNew old={old} />
}

function SearchNew({ old }: { old: Old }) {
  const { uuid } = old
  const s = useJob(uuid)
  const hash = useHash()
  const page = `/device/${uuid}/replace`
  const tech = old.type === 'LoxAIRDevice' ? 'air' : 'tree'
  const start = () => s.start({ replaces: uuid })
  const { job } = s
  if (job?.step === 'done')
    return (
      <Paired s={s}>
        <Link to={`/device/${uuid}`} className="btn">
          Back to the device
        </Link>
      </Paired>
    )
  const chosen = job?.found.find((f) => pageOf('', f) === hash)
  if (job && chosen) return <Swap s={s} job={job} f={chosen} old={old} />
  return (
    <>
      <Instead old={old} />
      {job ? (
        <Finding s={s} page={page} tech={tech} restart={start} />
      ) : (
        <>
          <Section title="First">
            <Tips tech={tech} />
          </Section>
          <Problem text={s.error} />
          <div>
            <button className="btn pri" onClick={start}>
              Search for the new device
            </button>
          </div>
        </>
      )}
    </>
  )
}

function Swap({ s, job, f, old }: { s: Search1; job: Job; f: Found; old: Old }) {
  const [sure, setSure] = useState(false)
  const busy = job.step === 'pairing'
  return (
    <>
      <What title={`Replace ${old.title}`} f={f} />
      <Flash job={job} f={f} />
      <p>
        This device takes the place of {old.title}
        {old.serial && ` (${old.serial})`}. The old one no longer works with this Miniserver. This happens right away, not when you save.
      </p>
      {f.against && (
        <div className="note">
          <p>{f.against}</p>
          <label className="chk">
            <input type="checkbox" checked={sure} onChange={(e) => setSure(e.target.checked)} />
            Replace it anyway
          </label>
        </div>
      )}
      <Problem text={s.error} />
      <div className="acts">
        <button className="btn pri" disabled={busy || (!!f.against && !sure)} onClick={() => s.pair(f, { confirmed: sure })}>
          {busy ? 'Replacing…' : 'Replace'}
        </button>
        {busy && (
          <span className="m" role="status">
            This can take a minute. Leave the device where it is.
          </span>
        )}
      </div>
    </>
  )
}

/** A new Intercom or 1-Wire device goes in by its number. That is a change of the program. */
function NewNumber({ old, draft }: { old: Old; draft: number }) {
  const { data, error } = useLoad<BlockView>(`settings/${old.uuid}`, draft)
  const [typed, setTyped] = useState<Record<string, string>>({})
  const [failed, setFailed] = useState('')
  const [step, setStep] = useState<'type' | 'wait' | 'done'>('type')
  if (!data) return <Wait error={error} />
  const fields = data.settings.filter((s) => old.numbers.includes(s.key))
  const edits = numbersOf(fields, typed)
  const submit = () => {
    if (!edits.length || step === 'wait') return
    setStep('wait')
    setFailed('')
    send('PUT', `settings/${old.uuid}`, edits).then(
      () => setStep('done'),
      (e: Error) => {
        setFailed(e.message)
        setStep('type')
      },
    )
  }
  if (step === 'done')
    return (
      <>
        <Instead old={old} />
        <div className="card nowc" role="status">
          <Icon name="check" />
          <div>
            <b>The new device is in your draft</b>
            <span className="m">Connect it, then save. From then on the Miniserver talks to the new one.</span>
          </div>
        </div>
        <div className="acts">
          <Link to="/changes" className="btn pri">
            Review and save
          </Link>
          <Link to={`/device/${old.uuid}`} className="btn">
            Back to the device
          </Link>
        </div>
      </>
    )
  if (!data.editable || !fields.length || fields.some((s) => s.fixed))
    return (
      <>
        <Instead old={old} />
        <p className="note">loxli cannot change the number of this device. Change it in Loxone Config.</p>
      </>
    )
  return (
    <>
      <Instead old={old} />
      <form
        className="mk1"
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        {fields.map((s, i) => (
          <label className="lab" key={s.key}>
            {s.name}
            <input
              className="field"
              autoFocus={i === 0}
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              value={typed[s.key] ?? (STAYS.has(s.key) ? String(s.value ?? '') : '')}
              onChange={(e) => setTyped({ ...typed, [s.key]: e.target.value })}
            />
            <span className="m">{HINT[s.key] ?? s.help}</span>
            {!STAYS.has(s.key) && s.value && <span className="m">The old one has {String(s.value)}.</span>}
          </label>
        ))}
        <Problem text={failed} />
        <div className="acts">
          <button className="btn pri" disabled={!edits.length || step === 'wait'}>
            {step === 'wait' ? 'Checking…' : 'Replace'}
          </button>
          <span className="m">This is a change of your program. Nothing happens before you save it.</span>
        </div>
      </form>
    </>
  )
}

const HINT: Record<string, string> = {
  MAC: '12 digits and letters. It is on the device, sometimes as its MAC address.',
  Addr: 'Its IP address or its name in your network. It stays if the new device gets the same one.',
  ROMID: '16 digits and letters. Look on the sensor or on its bag. If it is not there, Loxone Config can find it: “1-Wire Learn” on the 1-Wire Extension.',
}
