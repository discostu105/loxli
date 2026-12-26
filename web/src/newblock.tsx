import { useState } from 'react'
import { load, useLoad } from './api'
import { asked, kindsFor, missing, pageOf, type Form, type Kind, type Kinds, type Need } from './connection'
import { typing } from './dialog'
import { go, useHash } from './router'
import { Icon, Link, Row, Section, Wait } from './ui'

/** Everything that can be created. */
export function NewBlock({ type, draft, busy }: { type?: string; draft: number; busy: boolean }) {
  const { data, error } = useLoad<Kinds>('kinds', draft)
  const on = useHash().slice(1)
  if (!data) return <Wait error={error} />
  const kind = data.kinds.find((k) => k.type === type)
  if (kind) return <Make key={kind.type} all={data} kind={kind} on={on} busy={busy} />
  return type ? <p className="m">loxli cannot create this.</p> : <Pick kinds={data.kinds} />
}

function Pick({ kinds }: { kinds: Kind[] }) {
  const [query, setQuery] = useState('')
  const found = kindsFor(kinds, query)
  const groups = [...new Set(kinds.map((k) => k.group))]
  // a group of users has a form of its own, with the rights
  const row = (k: Kind) => <Row key={k.type} to={k.type === 'UserGroup' ? '/users/groups/new' : `/config/new/${k.type}`} lead={<Icon name="plus" />} title={k.name} sub={k.help} />
  return (
    <>
      <div>
        <h1>New block</h1>
        <p className="m">What should it do? You name it and connect it next.</p>
      </div>
      <div className="lgf">
        <input id="flt" className="field" autoFocus={typing()} value={query} placeholder="Search, such as light, timer or mail" aria-label="Search the kinds of blocks" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setQuery('')} />
      </div>
      {query.trim() ? (
        found.length ? (
          <div className="card">{found.map(row)}</div>
        ) : (
          <p className="m">
            Nothing matches. Tree and Air devices are added on{' '}
            <Link to="/devices/new" className="lk">
              Devices
            </Link>
            . An Extension can only be added in Loxone Config.
          </p>
        )
      ) : (
        <>
          <Section title="Often used">
            <div className="card">{kinds.filter((k) => k.common).map(row)}</div>
          </Section>
          <section className="sec">
            <h2>All kinds</h2>
            <div>
              {groups.map((g) => {
                const own = kinds.filter((k) => k.group === g)
                return (
                  <details className="fold" key={g}>
                    <summary>
                      {g} ({own.length})
                    </summary>
                    <div className="card">{own.map(row)}</div>
                  </details>
                )
              })}
            </div>
          </section>
        </>
      )}
    </>
  )
}

/** The page is a new one. */
const FRESH = ' '

function Make({ all, kind, on, busy }: { all: Kinds; kind: Kind; on: string; busy: boolean }) {
  const [form, setForm] = useState<Form>({
    name: '',
    on: kind.on?.some((o) => o.uuid === on) ? on : kind.on?.length === 1 ? kind.on[0].uuid : '',
    room: '',
    category: '',
    page: all.pages.length === 1 ? all.pages[0].title : '',
    fresh: false,
    values: Object.fromEntries(kind.needs.map((n) => [n.key, n.value || (n.is === 'date' ? new Date().toLocaleDateString('sv-SE') : '')])),
  })
  const [own, setOwn] = useState(false)
  const [error, setError] = useState('')
  const [wait, setWait] = useState(false)
  const set = (more: Partial<Form>) => setForm((f) => ({ ...f, ...more }))
  const lacks = missing(kind, form)
  // the room says on which page, until somebody picks one
  const room = (room: string) => set({ room, ...(!own && all.pages.length > 1 && { page: pageOf(all, room) ?? '' }) })
  const submit = async () => {
    if (lacks || wait || busy) return
    setWait(true)
    setError('')
    try {
      const { uuid } = await load<{ uuid: string }>('blocks', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(asked(kind, form)) })
      go(`/config/${uuid}`, true)
    } catch (e) {
      setError((e as Error).message)
      setWait(false)
    }
  }
  if (kind.on && !kind.on.length)
    return (
      <>
        <Head kind={kind} />
        <p className="note">It belongs to something that the program does not have yet: {kind.into}. Create that first.</p>
      </>
    )
  return (
    <>
      <Head kind={kind} />
      <form
        className="mk1"
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        <label className="lab">
          Name
          <input className="field" autoFocus value={form.name} autoComplete="off" onChange={(e) => set({ name: e.target.value })} />
        </label>
        {kind.on && (
          <Choice label={`Part of which ${kind.into?.toLowerCase() ?? 'block'}`} none="Pick one" value={form.on} set={(on) => set({ on })} list={kind.on.map((o) => [o.uuid, o.name])} />
        )}
        {kind.needs.map((n) => (
          <NeedField key={n.key} n={n} modes={all.modes} value={form.values[n.key] ?? ''} set={(v) => set({ values: { ...form.values, [n.key]: v } })} />
        ))}
        {kind.placed && (
          <>
            <Choice label="Room" none="No room" value={form.room} set={room} list={all.rooms.map((r) => [r, r])} />
            <Choice label="Category" none="No category" value={form.category} set={(category) => set({ category })} list={all.categories.map((c) => [c, c])} />
          </>
        )}
        {kind.page && (
          <>
            <Choice
              label="Page in Loxone Config"
              help="Only where it is drawn. It works the same on every page."
              none="Pick a page"
              value={form.fresh ? FRESH : form.page}
              set={(page) => (setOwn(true), set(page === FRESH ? { fresh: true, page: form.room } : { fresh: false, page }))}
              list={[...all.pages.map((p): [string, string] => [p.title, p.title]), ...(all.new_page && kind.placed ? [[FRESH, 'A new page…'] as [string, string]] : [])]}
            />
            {form.fresh && (
              <label className="lab">
                Name of the new page
                <input className="field" value={form.page} autoComplete="off" onChange={(e) => set({ page: e.target.value })} />
              </label>
            )}
          </>
        )}
        {error && (
          <p className="err" role="alert">
            {error}
          </p>
        )}
        <div className="acts">
          <button className="btn pri" disabled={!!lacks || wait || busy}>
            {wait ? 'Checking…' : 'Create'}
          </button>
          {lacks && <span className="m">{lacks}</span>}
        </div>
      </form>
    </>
  )
}

const Head = ({ kind }: { kind: Kind }) => (
  <div>
    <h1>New: {kind.name}</h1>
    {kind.help && <p className="m">{kind.help}</p>}
  </div>
)

function Choice({ label, help, none, value, set, list }: { label: string; help?: string; none: string; value: string; set: (v: string) => void; list: [string, string][] }) {
  return (
    <label className="lab">
      {label}
      <select className="field" value={value} onChange={(e) => set(e.target.value)}>
        <option value="">{none}</option>
        {list.map(([v, name]) => (
          <option key={v} value={v}>
            {name}
          </option>
        ))}
      </select>
      {help && <span className="m">{help}</span>}
    </label>
  )
}

function NeedField({ n, modes, value, set }: { n: Need; modes: Kinds['modes']; value: string; set: (v: string) => void }) {
  if (n.is === 'mode') return <Choice label={n.name} help={n.help} none="Pick an operating mode" value={value} set={set} list={modes.map((m) => [m.uuid, m.name])} />
  if (n.is === 'yes')
    return (
      <label className="chk">
        <input type="checkbox" checked={value === 'yes'} onChange={(e) => set(e.target.checked ? 'yes' : '')} />
        {n.name}
      </label>
    )
  return (
    <label className="lab">
      {n.name}
      <div className="num">
        <input className="field" type={n.is === 'date' ? 'date' : 'text'} inputMode={n.is === 'seconds' ? 'decimal' : undefined} value={value} autoComplete="off" onChange={(e) => set(e.target.value)} />
        {n.is === 'seconds' && <span className="m">seconds</span>}
      </div>
      {n.help && <span className="m">{n.help}</span>}
    </label>
  )
}
