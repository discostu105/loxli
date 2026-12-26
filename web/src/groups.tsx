import { useState } from 'react'
import { load, send, useLoad } from './api'
import { Asked, TakeOver, useChange } from './change'
import { Dialog } from './dialog'
import { comesAlong, formOf, may, NEW, sameForm, tick, type GroupForm, type Right, type UserGroup } from './group'
import type { Outside } from './outside'
import { go } from './router'
import { Icon, Link, Row, Section, Wait } from './ui'
import type { Needed, User } from './user'

// The groups of users. What members may do is part of the program, so a change
// waits in the draft. Who is a member is up to the Miniserver, at once.

const UNSAVED = { new: 'Not saved yet', changed: 'Changed, not saved yet' }

/** The groups on the page of the users. */
export function GroupList({ draft }: { draft: number }) {
  const { data, error } = useLoad<{ groups: UserGroup[]; rights: Right[]; fixed?: string }>('groups', draft)
  // nobody can be in the group of nobody
  const groups = data?.groups.filter((g) => !g.built_in || g.everything) ?? []
  return (
    <Section
      title="Groups"
      id="groups"
      end={
        data &&
        !data.fixed && (
          <Link to="/users/groups/new" className="btn sm">
            <Icon name="plus" />
            Add a group
          </Link>
        )
      }
    >
      <p className="m s">What a group may do, all its members may do.</p>
      {!data && <Wait error={error} />}
      {data && (
        <div className="card">
          {groups.map((g) => (
            <Row key={g.uuid} to={`/users/groups/${g.uuid}`} lead={<Icon name="users" />} title={g.name} sub={may(g, data.rights)} end={g.draft && <span className="m">{UNSAVED[g.draft]}</span>} />
          ))}
        </div>
      )}
    </Section>
  )
}

// ── The form ──────────────────────────────────────────────────────────────────

function Tick({ r, on, along, busy, set }: { r: Right; on: boolean; along?: string; busy: boolean; set: (on: boolean) => void }) {
  return (
    <label className="chk grp">
      <input type="checkbox" checked={on} disabled={busy || !!along} onChange={(e) => set(e.target.checked)} />
      <span>
        <b>{r.name}</b>
        {(along || r.help) && <span className="m">{along ? `Comes along with “${along}”` : r.help}</span>}
      </span>
    </label>
  )
}

/** The rights to tick, those about the house first. */
function Ticks({ all, form, list, busy, set }: { all: Right[]; form: GroupForm; list: 'rights' | 'denies'; busy: boolean; set: (f: GroupForm) => void }) {
  const along = (r: Right) => (comesAlong(form, list, r) ? all.find((w) => w.word === r.with)?.name : undefined)
  const row = (r: Right) => (
    <div key={r.word}>
      <Tick r={r} on={form[list].includes(r.word)} along={along(r)} busy={busy} set={(on) => set(tick(form, list, r.word, on, all))} />
      {list === 'rights' && r.warning && form.rights.includes(r.word) && !along(r) && <p className="note tight">{r.warning}</p>}
    </div>
  )
  return (
    <>
      <div className="card grps">{all.filter((r) => !r.care).map(row)}</div>
      <h3 className="lab over">To look after the Miniserver</h3>
      <div className="card grps">{all.filter((r) => r.care).map(row)}</div>
    </>
  )
}

function Form({ all, was, text, rightsFixed, deniesFixed, done }: { all: Right[]; was: GroupForm; text: string; rightsFixed?: string; deniesFixed?: string; done: (f: GroupForm) => Promise<unknown> }) {
  const [form, setForm] = useState(was)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const fresh = was === NEW
  const same = !fresh && sameForm(was, form)
  const lacks = form.name.trim() ? '' : 'The group needs a name.'
  const set = (f: GroupForm) => {
    setError('')
    setForm(f)
  }
  const name = (
    <label className="lab">
      Name
      <input className="field" value={form.name} autoComplete="off" autoFocus={fresh} onChange={(e) => set({ ...form, name: e.target.value })} />
    </label>
  )
  return (
    <form
      className="mk1 wide"
      onSubmit={(e) => {
        e.preventDefault()
        if (lacks || same || busy) return
        setBusy(true)
        setError('')
        done(form).catch((e: Error) => {
          setError(e.message)
          setBusy(false)
        })
      }}
    >
      {fresh && name}
      <section>
        <h2>What members may do</h2>
        <p className="m s">
          Which lights, blinds and doors they see is up to each room and block:{' '}
          <Link to="/config/controls" className="lk">
            Blocks
          </Link>
          , “Who sees it”.
        </p>
        {rightsFixed && <p className="note">{rightsFixed}</p>}
        <Ticks all={all} form={form} list="rights" busy={busy || !!rightsFixed} set={set} />
      </section>
      <details className="fold" open={was.denies.length > 0}>
        <summary>What members never may</summary>
        <p className="m s">Somebody in several groups may do what any of them allows. What you tick here stays forbidden all the same.</p>
        {(rightsFixed || deniesFixed) && <p className="note">{rightsFixed ?? deniesFixed}</p>}
        <Ticks all={all} form={form} list="denies" busy={busy || !!(rightsFixed || deniesFixed)} set={set} />
      </details>
      <details className="fold" open={!!was.description || was.silent}>
        <summary>{fresh ? 'More settings' : 'Name and more settings'}</summary>
        <div className="mk1">
          {!fresh && name}
          <label className="lab">
            Display name
            <input className="field" value={form.description} autoComplete="off" onChange={(e) => set({ ...form, description: e.target.value })} />
            <span className="m">Can stay empty.</span>
          </label>
          <label className="chk grp">
            <input type="checkbox" checked={!form.silent} disabled={busy} onChange={(e) => set({ ...form, silent: !e.target.checked })} />
            <span>
              <b>Push messages about the state of the system</b>
              <span className="m">Members get them on the phone</span>
            </span>
          </label>
        </div>
      </details>
      {error && (
        <p className="err" role="alert">
          {error}
        </p>
      )}
      <div className="acts">
        <button className="btn pri" disabled={!!lacks || same || busy}>
          {busy ? 'Checking…' : text}
        </button>
        <span className="m">{lacks || (same ? '' : 'It waits in your draft until you save.')}</span>
      </div>
      <details className="fold">
        <summary>What Loxone Config calls these rights</summary>
        <dl className="names">
          {all.map((r) => (
            <div key={r.word}>
              <dt>{r.name}</dt>
              <dd className="m">{r.label}</dd>
            </div>
          ))}
        </dl>
      </details>
    </form>
  )
}

// ── A new group ───────────────────────────────────────────────────────────────

export function AddGroup() {
  const { data, error } = useLoad<{ rights: Right[]; fixed?: string }>('groups')
  return (
    <>
      <div>
        <h1>Add a group</h1>
        <p className="m">For people who may do the same, such as the children or guests. You add the members after saving it.</p>
      </div>
      {!data && <Wait error={error} />}
      {data?.fixed && <p className="note">{data.fixed}</p>}
      {data && !data.fixed && (
        <Form
          all={data.rights}
          was={NEW}
          text="Create"
          done={async (form) => {
            const { uuid } = await load<{ uuid: string }>('groups', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(form) })
            go(`/users/groups/${uuid}`, true)
          }}
        />
      )}
    </>
  )
}

// ── One group ─────────────────────────────────────────────────────────────────

interface View extends UserGroup {
  all: Right[]
  /** Why it cannot change, its rights, or what it forbids */
  fixed?: string
  fixed_rights?: string
  fixed_denies?: string
  delete: { can: boolean; why?: string }
}

export function GroupPage({ uuid, draft, outside }: { uuid: string; draft: number; outside?: Outside }) {
  const { data: g, error } = useLoad<View>(`groups/${uuid}`, draft)
  if (!g) return <Wait error={error} />
  const form = formOf(g)
  return (
    <>
      <div>
        <h1>{g.name}</h1>
        <p className="m">{['A group of users', g.description].filter(Boolean).join('. ')}</p>
      </div>
      {error && (
        <p className="err" role="alert">
          {error}
        </p>
      )}
      <TakeOver outside={outside} />
      {g.draft && (
        <div className="note cdr">
          <div>
            <b>{UNSAVED[g.draft]}</b>
            <p>{g.draft === 'new' ? 'The Miniserver does not know this group before you save.' : 'The Miniserver still works with the group as it was.'}</p>
          </div>
          <Link to="/changes" className="btn sm">
            Look at your draft
          </Link>
        </div>
      )}
      {(!g.built_in || g.everything) && <Members g={g} draft={draft} />}
      {g.fixed ? (
        <Section title="What members may do">
          <p className="m s">{g.fixed}</p>
          <Fixed g={g} />
        </Section>
      ) : (
        <Form key={JSON.stringify(form)} all={g.all} was={form} text="Change" rightsFixed={g.fixed_rights} deniesFixed={g.fixed_denies} done={(f) => send('PUT', `groups/${uuid}`, f)} />
      )}
      {!g.fixed && <Delete g={g} />}
    </>
  )
}

function Fixed({ g }: { g: View }) {
  const list = (words: string[]) => g.all.filter((r) => words.includes(r.word)).map((r) => <Row key={r.word} lead={<Icon name="check" />} title={r.name} sub={r.help} />)
  if (g.everything || !g.rights.length) return <p>{may(g, g.all)}.</p>
  return (
    <>
      <div className="card">{list(g.rights)}</div>
      {g.denies.length > 0 && (
        <>
          <h3 className="lab over">What they never may</h3>
          <div className="card">{list(g.denies)}</div>
        </>
      )}
    </>
  )
}

interface Member extends User {
  member: boolean
  needed: Needed
}

function Members({ g, draft }: { g: View; draft: number }) {
  const [again, setAgain] = useState(0)
  const { data, error } = useLoad<{ there: boolean; users: Member[] }>(`groups/${g.uuid}/members`, `${draft} ${again}`)
  const reload = () => setAgain((n) => n + 1)
  return (
    <Section title="Members">
      {!data && <Wait error={error} />}
      {data && !data.there && <p className="m">You can add members once the group is saved.</p>}
      {data?.there && (
        <>
          <p className="m s">A change here counts right away, without saving.</p>
          <div className="card grps">
            {data.users.map((u) => (
              <MemberTick key={u.uuid} g={g} u={u} reload={reload} />
            ))}
          </div>
        </>
      )}
    </Section>
  )
}

function MemberTick({ g, u, reload }: { g: View; u: Member; reload: () => void }) {
  const c = useChange(`users/${u.uuid}`, reload, reload)
  const why = u.needed ? (u.needed === 'admin' ? 'The last administrator who always gets in' : 'loxli would lock itself out') : u.state === 'off' ? 'Disabled' : ''
  return (
    <div>
      <label className="chk grp">
        <input type="checkbox" checked={u.member} disabled={c.busy || !!u.needed} onChange={(e) => c.run({ do: e.target.checked ? 'join' : 'leave', group: g.uuid })} />
        <span>
          <b>{u.name}</b>
          {why && <span className="m">{why}</span>}
        </span>
      </label>
      <Asked c={c} />
    </div>
  )
}

function Delete({ g }: { g: View }) {
  const [open, setOpen] = useState(false)
  if (!g.delete.can) return g.delete.why ? <p className="m">It cannot be deleted here. {g.delete.why}</p> : null
  return (
    <Section title="Delete">
      <div className="acts">
        <button className="btn del" onClick={() => setOpen(true)}>
          Delete {g.name}
        </button>
      </div>
      {open && (
        <Dialog
          kind="Delete"
          title={`Delete ${g.name}?`}
          doneText="Delete"
          done={async () => {
            await send('DELETE', `blocks/${g.uuid}`)
            go('/users', true)
          }}
          close={() => setOpen(false)}
        >
          <p>{g.draft === 'new' ? 'It was never saved, so nothing changes in the house.' : 'The Miniserver keeps it until you save. Blocks that name it no longer do.'}</p>
        </Dialog>
      )}
    </Section>
  )
}
