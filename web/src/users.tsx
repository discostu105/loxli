import { useEffect, useRef, useState, type ReactNode } from 'react'
import { load, send, useLoad } from './api'
import { Confirm, type Outside } from './outside'
import { go } from './router'
import { Icon, Link, Row, Section, Wait } from './ui'
import { about, access, accessOf, fits, GIVES, KEPT, same, toldAccess, type Access, type Group, type Person, type User } from './user'

interface All {
  users: User[]
  groups: Group[]
}

/** What the server asks before it changes something. */
interface Question {
  title: string
  text: string[]
  yes: string
}

interface Answer {
  ask?: Question
  uuid?: string
  warnings?: string[]
}

const post = <T,>(path: string, body: unknown) => load<T>(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })

/** Something the Miniserver changes at once, maybe after a question. `then`
 * hears the end; `failed`, that it may be done all the same. `text` says that
 * it worked. */
function useChange(path: string, then: (a: Answer) => void, failed?: () => void, text?: string) {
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

type Change = ReturnType<typeof useChange>

/** The question of a change, and how it ended. */
const Asked = ({ c }: { c: Change }) => (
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
function TakeOver({ outside }: { outside?: Outside }) {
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

// ── The list ──────────────────────────────────────────────────────────────────

export function Users({ outside }: { outside?: Outside }) {
  const { data, error } = useLoad<All>('users')
  const off = data?.users.filter((u) => u.state === 'off') ?? []
  const row = (u: User) => <Row key={u.uuid} to={`/users/${u.uuid}`} className={u.state === 'off' ? 'offr' : ''} lead={<Icon name="user" />} title={u.name} sub={about(u)} />
  return (
    <>
      <div className="chd2">
        <div>
          <h1>Users</h1>
          <p className="m">Who may use the house, in the app and at the door.</p>
        </div>
        <div className="acts">
          <Link to="/users/new" className="btn sm">
            <Icon name="plus" />
            Add a user
          </Link>
        </div>
      </div>
      <TakeOver outside={outside} />
      {!data && <Wait error={error} />}
      {data && <div className="card">{data.users.filter((u) => u.state !== 'off').map(row)}</div>}
      {off.length > 0 && (
        <Section title="Disabled">
          <div className="card">{off.map(row)}</div>
        </Section>
      )}
    </>
  )
}

// ── Parts of both forms ───────────────────────────────────────────────────────

function Password({ label, help, value, set }: { label: string; help?: string; value: string; set: (s: string) => void }) {
  const [shown, setShown] = useState(false)
  return (
    <div className="mk1">
      <label className="lab">
        {label}
        <input className="field" type={shown ? 'text' : 'password'} value={value} autoComplete="new-password" autoCapitalize="none" spellCheck={false} onChange={(e) => set(e.target.value)} />
        {help && <span className="m">{help}</span>}
      </label>
      <label className="chk">
        <input type="checkbox" checked={shown} onChange={(e) => setShown(e.target.checked)} />
        Show it
      </label>
    </div>
  )
}

const WHEN: [Access['on'], string][] = [
  ['on', 'At any time'],
  ['limited', 'Only for a time'],
  ['off', 'Not at all: the user is disabled'],
]

function When({ value, set }: { value: Access; set: (a: Access) => void }) {
  const time = (key: 'from' | 'until', label: string) => (
    <label className="lab">
      {label}
      <input className="field" type="datetime-local" value={value[key]} onChange={(e) => set({ ...value, [key]: e.target.value })} />
    </label>
  )
  return (
    <>
      <fieldset className="pickone">
        <legend className="vh">When they get in</legend>
        {WHEN.map(([on, label]) => (
          <label key={on}>
            <input type="radio" name="when" checked={value.on === on} onChange={() => set({ ...value, on })} />
            {label}
          </label>
        ))}
      </fieldset>
      {value.on === 'limited' && (
        <>
          <div className="two">
            {time('from', 'From')}
            {time('until', 'Until')}
          </div>
          <p className="m">{fits(value) || !(value.from && value.until) ? 'One of them can stay empty.' : 'The end has to come after the start.'}</p>
        </>
      )}
    </>
  )
}

function GroupBox({ g, on, set, off, why }: { g: Group; on: boolean; set: (on: boolean) => void; off?: boolean; why?: string }) {
  return (
    <label className="chk grp">
      <input type="checkbox" checked={on} disabled={off} onChange={(e) => set(e.target.checked)} />
      <span>
        <b>{g.name}</b>
        {[g.description, GIVES[g.gives], why].filter(Boolean).map((t) => (
          <span className="m" key={t}>
            {t}
          </span>
        ))}
      </span>
    </label>
  )
}

// ── A new user ────────────────────────────────────────────────────────────────

export function AddUser({ outside }: { outside?: Outside }) {
  const { data, error } = useLoad<All>('users')
  const [name, setName] = useState('')
  const [password, setPassword] = useState('')
  const [groups, setGroups] = useState<string[]>([])
  const [when, setWhen] = useState<Access>({ on: 'on', from: '', until: '' })
  const [done, setDone] = useState<Answer>()
  const c = useChange('users', setDone)
  if (!data) return <Wait error={error} />
  if (done)
    return (
      <>
        <div>
          <h1>{name.trim()} is there</h1>
          <p className="m">The Miniserver knows the new user, and they can log in with the app.</p>
        </div>
        <Asked c={c} />
        <TakeOver outside={outside} />
        <div className="acts btns">
          <Link to={`/users/${done.uuid}`} className="btn pri" replace>
            Open {name.trim()}
          </Link>
          <Link to="/users" className="btn" replace>
            All users
          </Link>
        </div>
      </>
    )
  const missing = !name.trim() ? 'The user needs a name.' : !password ? 'The user needs a password.' : !fits(when) ? 'Say from when or until when.' : ''
  return (
    <>
      <div>
        <h1>Add a user</h1>
        <p className="m">The Miniserver adds the user right away. This does not restart the program.</p>
      </div>
      <form
        className="mk1"
        onSubmit={(e) => {
          e.preventDefault()
          if (!missing && !c.busy) c.run({ name, password, groups, access: toldAccess(when) })
        }}
      >
        <label className="lab">
          Name
          <input className="field" value={name} autoComplete="off" autoCapitalize="none" onChange={(e) => setName(e.target.value)} />
          <span className="m">They log in with it.</span>
        </label>
        <Password label="Password" value={password} set={setPassword} />
        {data.groups.length > 0 && (
          <div>
            <h3 className="lab">Groups</h3>
            <p className="m">A group decides what its members see and use. Without one, the user sees only what they are allowed by name.</p>
            {data.groups.map((g) => (
              <GroupBox key={g.uuid} g={g} on={groups.includes(g.uuid)} set={(on) => setGroups(on ? [...groups, g.uuid] : groups.filter((u) => u !== g.uuid))} />
            ))}
          </div>
        )}
        <div>
          <h3 className="lab">When they get in</h3>
          <When value={when} set={setWhen} />
        </div>
        <Asked c={c} />
        {!c.ask && (
          <div className="acts">
            <button className="btn pri" disabled={!!missing || c.busy}>
              Add
            </button>
            <span className="m">{missing}</span>
          </div>
        )}
      </form>
    </>
  )
}

// ── One user ──────────────────────────────────────────────────────────────────

/** Something to fill in that opens with a button. When closed, how it ended. */
function Fill({ open, text, ready, c, go: done, close, children }: { open: boolean; text: string; ready: boolean; c: Change; go: () => void; close: () => void; children: ReactNode }) {
  const { clear } = c
  // not what an earlier change said
  useEffect(() => {
    if (open) clear()
  }, [open])
  if (!open) return <Asked c={c} />
  return (
    <form
      className="mk1 fill"
      onSubmit={(e) => {
        e.preventDefault()
        if (ready && !c.busy && !c.ask) done()
      }}
    >
      {children}
      <Asked c={c} />
      {!c.ask && (
        <div className="acts">
          <button className="btn pri" disabled={!ready || c.busy}>
            {text}
          </button>
          <button
            type="button"
            className="btn"
            onClick={() => {
              clear()
              close()
            }}
          >
            Cancel
          </button>
        </div>
      )}
    </form>
  )
}

export function UserPage({ uuid, outside }: { uuid: string; outside?: Outside }) {
  const [again, setAgain] = useState(0)
  const { data: p, error } = useLoad<Person>(`users/${uuid}`, again)
  if (!p) return <Wait error={error} />
  const props = { p, reload: () => setAgain((n) => n + 1) }
  return (
    <>
      <Head {...props} />
      {error && (
        <p className="err" role="alert">
          {error}
        </p>
      )}
      <TakeOver outside={outside} />
      {p.elsewhere && <p className="note">This user comes from another Miniserver, which may change back what you change here.</p>}
      {p.no_password && <p className="note">This user has no password yet, so they cannot log in. Set one below: until then nothing can be saved.</p>}
      {p.needed && <p className="note">{KEPT[p.needed]}</p>}
      <div className="cols">
        <When1 {...props} />
        <Groups {...props} />
        <Passwords {...props} />
        <Tags {...props} />
        <Code {...props} />
        <Delete {...props} />
      </div>
    </>
  )
}

interface Part {
  p: Person
  reload: () => void
}

const useUser = ({ p, reload }: Part, text: string, then?: () => void) =>
  useChange(
    `users/${p.uuid}`,
    () => {
      then?.()
      reload()
    },
    reload,
    text,
  )

function Head(part: Part) {
  const { p } = part
  const [open, setOpen] = useState(false)
  const [name, setName] = useState(p.name)
  const c = useUser(part, 'The user has a new name.', () => setOpen(false))
  return (
    <div>
      <div className="chd2">
        <div>
          <h1>{p.name}</h1>
          <p className="m">{[about(p), p.description].filter(Boolean).join('. ')}</p>
        </div>
        {!p.me && p.needed !== 'unknown' && (
          <div className="acts">
            <button
              className="btn sm"
              aria-expanded={open}
              onClick={() => {
                setName(p.name)
                setOpen(!open)
              }}
            >
              <Icon name="pen" />
              Rename
            </button>
          </div>
        )}
      </div>
      <Fill open={open} text="Rename" ready={!!name.trim() && name.trim() !== p.name} c={c} go={() => c.run({ do: 'rename', name })} close={() => setOpen(false)}>
        <label className="lab">
          New name
          <input className="field" value={name} autoComplete="off" autoCapitalize="none" autoFocus onChange={(e) => setName(e.target.value)} />
          <span className="m">They log in with the new name from then on.{p.sets.length > 0 && ' Your source names them too: it follows when you take the change over.'}</span>
        </label>
      </Fill>
    </div>
  )
}

function When1(part: Part) {
  const { p } = part
  const was = accessOf(p)
  const [open, setOpen] = useState(false)
  const [value, set] = useState(was)
  const c = useUser(part, 'The access is changed.', () => setOpen(false))
  return (
    <Section title="Access">
      <div className="card">
        <div className="row sg">
          <div>
            <b>{access(p)}</b>
            <span className="m">In the app, and at the door with a tag or a code.{p.deleted_at_end && ' The Miniserver deletes the user at the end.'}</span>
          </div>
          {!p.needed && !open && (
            <button
              className="btn sm"
              onClick={() => {
                set(was)
                setOpen(true)
              }}
            >
              Change
            </button>
          )}
        </div>
      </div>
      <Fill open={open} text="Change" ready={fits(value) && !same(was, value)} c={c} go={() => c.run({ do: 'access', ...toldAccess(value) })} close={() => setOpen(false)}>
        <When value={value} set={set} />
      </Fill>
    </Section>
  )
}

function Groups(part: Part) {
  const { p } = part
  const c = useUser(part, 'The groups are changed.')
  if (!p.groups.length) return null
  return (
    <Section title="Groups">
      <p className="m s">A group decides what its members see and use.</p>
      <div className="card grps">
        {p.groups.map((g) => (
          <GroupBox
            key={g.uuid}
            g={g}
            on={g.member}
            off={c.busy || !!g.needed}
            why={g.needed ? (g.needed === 'admin' ? `${p.name} is the last administrator who always gets in.` : 'loxli would lock itself out.') : undefined}
            set={(on) => c.run({ do: on ? 'join' : 'leave', group: g.uuid })}
          />
        ))}
      </div>
      <Asked c={c} />
    </Section>
  )
}

const PASSWORDS = [
  { do: 'password', title: 'Password', sub: 'To log in with the app and the website', done: 'The new password is set.' },
  { do: 'visu-password', title: 'Visualization password', sub: 'The app asks for it before it uses a secured block', done: 'The new visualization password is set.' },
]

function Passwords(part: Part) {
  const kinds = PASSWORDS.filter((k) => k.do !== 'password' || !part.p.me)
  return (
    <Section title="Passwords">
      <div className="card">
        {kinds.map((k) => (
          <OnePassword key={k.do} part={part} kind={k} />
        ))}
      </div>
    </Section>
  )
}

function OnePassword({ part, kind }: { part: Part; kind: (typeof PASSWORDS)[number] }) {
  const [open, setOpen] = useState(false)
  const [password, setPassword] = useState('')
  const close = () => {
    setOpen(false)
    setPassword('')
  }
  const c = useUser(part, kind.done, close)
  return (
    <div className="prt">
      <div className="row sg">
        <div>
          <b>{kind.title}</b>
          <span className="m">{kind.sub}</span>
        </div>
        {!open && (
          <button className="btn sm" onClick={() => setOpen(true)}>
            Set a new one
          </button>
        )}
      </div>
      <Fill open={open} text="Set" ready={!!password} c={c} go={() => c.run({ do: kind.do, password })} close={close}>
        <Password label={`New ${kind.title.toLowerCase()}`} help="It replaces the one they have now." value={password} set={setPassword} />
      </Fill>
    </div>
  )
}

/** The reading of a tag on the server. */
interface Reading {
  id: number
  runs: boolean
  left: number
  tag: { id: string; taken: string | null } | null
  error: string | null
  warning: string | null
}

/** Let a Code Touch read a tag. The server ends it when no page asks for it. */
function useReader(found: (id: string) => void) {
  const [r, setR] = useState<Reading>()
  const [error, setError] = useState('')
  const mine = useRef<number>(undefined)
  const hear = useRef(found)
  hear.current = found
  const take = (r: Reading) => {
    mine.current = r.id
    setR(r)
    setError('')
    if (r.tag && !r.tag.taken) hear.current(r.tag.id)
  }
  const running = !!r?.runs
  useEffect(() => {
    if (!running) return
    const fail = (e: Error) => setError(e.message)
    const t = setInterval(
      () =>
        load<Reading>('tag').then((now) => {
          if (now.id === mine.current) return take(now)
          setR(undefined)
          setError('Somebody else started to read a tag.')
        }, fail),
      1000,
    )
    return () => {
      clearInterval(t)
      send('DELETE', 'tag').catch(() => {})
    }
  }, [running])
  return {
    reading: running,
    left: r?.left ?? 0,
    warning: r?.warning,
    error: error || r?.error || r?.tag?.taken || '',
    start: (reader: string) => {
      setError('')
      post<Reading>('tag', { reader }).then(take, (e: Error) => setError(e.message))
    },
    stop: () => setR(undefined),
  }
}

function Tags(part: Part) {
  const { p } = part
  const [open, setOpen] = useState(false)
  const c = useUser(part, 'The NFC tags are changed.', () => setOpen(false))
  return (
    <Section title="NFC tags">
      <p className="m s">Whoever holds one to a Code Touch gets in where this user may.</p>
      {(p.tags.length > 0 || !open) && <div className="card">
        {p.tags.map((t) => (
          <div className="row sg" key={t.id}>
            <div>
              <b>{t.name || 'Without a name'}</b>
              <span className="m">{t.id}</span>
            </div>
            <button className="btn sm" aria-label={`Remove ${t.name}`} disabled={c.busy} onClick={() => c.run({ do: 'remove-tag', id: t.id })}>
              Remove
            </button>
          </div>
        ))}
        {!open && (
          <button className="row" onClick={() => setOpen(true)}>
            <Icon name="plus" />
            <div>
              <b>Add a tag</b>
            </div>
          </button>
        )}
      </div>}
      {open ? <NewTag p={p} c={c} close={() => setOpen(false)} /> : <Asked c={c} />}
    </Section>
  )
}

function NewTag({ p, c, close }: { p: Person; c: Change; close: () => void }) {
  const [id, setId] = useState('')
  const [name, setName] = useState('')
  const r = useReader(setId)
  return (
    <Fill open text="Add" ready={!!id.trim() && !!name.trim() && !r.reading} c={c} go={() => c.run({ do: 'add-tag', id, name })} close={close}>
      {r.reading ? (
        <div className="note" role="status">
          <b className="srch">Hold the tag to the Code Touch now</b>
          <p>It ends by itself in {r.left} seconds.</p>
          <button type="button" className="btn sm" onClick={r.stop}>
            Stop
          </button>
        </div>
      ) : (
        p.readers.length > 0 && (
          <div>
            <h3 className="lab">Read the tag</h3>
            <div className="acts btns">
              {p.readers.map((t) => (
                <button type="button" className="btn" key={t.uuid} onClick={() => r.start(t.uuid)}>
                  At {[t.name, t.room].filter(Boolean).join(', ')}
                </button>
              ))}
            </div>
          </div>
        )
      )}
      {r.error && (
        <p className="err" role="alert">
          {r.error}
        </p>
      )}
      {r.warning && <p className="note wrap">{r.warning}</p>}
      <label className="lab">
        ID of the tag
        <input className="field" value={id} autoComplete="off" autoCapitalize="characters" spellCheck={false} placeholder="04 A1 B2 C3 D4 E5 F6" onChange={(e) => setId(e.target.value)} />
        <span className="m">{p.readers.length > 0 ? 'Reading the tag fills it in. You can also type it.' : 'No Code Touch here can read a tag, so type it. An NFC app on the phone shows it as the serial number.'}</span>
      </label>
      <label className="lab">
        Name
        <input className="field" value={name} autoComplete="off" onChange={(e) => setName(e.target.value)} />
        <span className="m">To tell it from the others, such as Key ring.</span>
      </label>
    </Fill>
  )
}

function Code(part: Part) {
  const { p } = part
  const [open, setOpen] = useState(false)
  const [code, setCode] = useState('')
  const close = () => {
    setOpen(false)
    setCode('')
  }
  const c = useUser(part, 'The access code is changed.', close)
  return (
    <Section title="Access code">
      <div className="card">
        <div className="row sg">
          <div>
            <b>{p.code ? 'Has a code' : 'No code'}</b>
            <span className="m">To type at a Code Touch.{p.code && ' The Miniserver does not show it.'}</span>
          </div>
          {!open && (
            <div className="acts btns end2">
              {p.code && (
                <button className="btn sm" disabled={c.busy} onClick={() => c.run({ do: 'remove-code' })}>
                  Remove
                </button>
              )}
              <button className="btn sm" onClick={() => setOpen(true)}>
                {p.code ? 'Set a new one' : 'Set a code'}
              </button>
            </div>
          )}
        </div>
      </div>
      <Fill open={open} text="Set" ready={/^\d{2,8}$/.test(code)} c={c} go={() => c.run({ do: 'set-code', code })} close={close}>
        <label className="lab">
          New code
          <input className="field" value={code} inputMode="numeric" autoComplete="off" maxLength={8} autoFocus onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))} />
          <span className="m">2 to 8 digits. Longer ones are harder to guess.</span>
        </label>
      </Fill>
    </Section>
  )
}

function Delete(part: Part) {
  const { p } = part
  const c = useChange(`users/${p.uuid}`, () => go('/users', true), part.reload)
  if (p.needed || p.elsewhere) return null
  return (
    <Section title="Delete">
      <p className="m s">To keep somebody out for a while, disable them instead: everything they have stays.</p>
      {!c.ask && (
        <div className="acts">
          <button className="btn del" disabled={c.busy} onClick={() => c.run({ do: 'delete' })}>
            Delete {p.name}
          </button>
        </div>
      )}
      <Asked c={c} />
    </Section>
  )
}
