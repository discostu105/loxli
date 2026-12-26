import { Fragment, useId, useState, type CSSProperties, type ReactNode } from 'react'
import { hm, minutes } from './autos'
import { send, useLoad } from './api'
import { Dialog } from './dialog'
import { LEVELS, TIMES, fits, noteOf, range, round, shown, timeUnit, typed, type BlockView, type Content, type Level, type Person, type Right, type Rights, type Setting } from './setting'
import { Icon, Link, Section, Wait } from './ui'

const TITLES: [Setting['section'], string][] = [
  ['main', 'Settings'],
  ['place', 'Name and room'],
  ['app', 'In the app'],
  ['record', 'Recording'],
]

/** Every setting of a block, to change them. What is in it comes after what
 * the block does. */
export function Settings({ data, busy, children }: { data: BlockView; busy: boolean; children?: ReactNode }) {
  const [open, setOpen] = useState<Setting>()
  // a block that shows nothing in the app and records nothing
  const have = data.settings.filter((s) => s.value !== null || s.default !== undefined || !s.fixed)
  const can = (s: Setting) => data.editable && !s.fixed && !s.connected
  const row = (s: Setting) => <SettingRow key={s.key} s={s} note={noteOf(s, data.settings)} uuid={data.uuid} can={can(s)} busy={busy} open={() => setOpen(s)} />
  const readOnly = !data.editable || have.some((s) => s.fixed)
  return (
    <>
      {TITLES.map(([id, title]) => {
        const all = have.filter((s) => s.section === id)
        const more = all.filter((s) => s.advanced)
        const first = all.filter((s) => !s.advanced)
        const inside = id === 'main' && children
        if (!all.length && !(id === 'app' && data.rights) && !(id === 'main' && data.facts.length)) return inside ? <Fragment key={id}>{inside}</Fragment> : null
        const section = (
          <Section id={id === 'main' ? 'settings' : id} title={title}>
            {id === 'main' &&
              data.facts.map((f) => (
                <p className="m" key={f}>
                  {f}
                </p>
              ))}
            {(first.length > 0 || (id === 'app' && data.rights)) && (
              <div className="card">
                {first.map(row)}
                {id === 'app' && data.rights && <Seen uuid={data.uuid} type={data.type} r={data.rights} hidden={data.settings.some((s) => s.key === SHOWN && s.value === false)} busy={busy} />}
              </div>
            )}
            {more.length > 0 && (
              <details className="fold">
                <summary>More settings ({more.length})</summary>
                <div className="card">{more.map(row)}</div>
              </details>
            )}
          </Section>
        )
        return (
          <Fragment key={id}>
            {section}
            {inside}
          </Fragment>
        )
      })}
      {readOnly && (
        <p className="m">
          {data.editable ? 'What has no pen can only change in Loxone Config, because the source of the project does not have this block.' : 'This can only change in the source or in Loxone Config.'}
        </p>
      )}
      {open && <SettingEditor key={open.key} uuid={data.uuid} s={open} all={data.settings} close={() => setOpen(undefined)} />}
    </>
  )
}

function SettingRow({ s, note, uuid, can, busy, open }: { s: Setting; note?: string; uuid: string; can: boolean; busy: boolean; open: () => void }) {
  const [wait, setWait] = useState(false)
  const [error, setError] = useState('')
  const id = useId()
  const about = (
    <div>
      <b id={id}>{s.name}</b>
      {s.connected ? <span className="m">The program decides this</span> : s.help && <span className="m">{s.help}</span>}
      {note && <span className="wasv">{note}</span>}
      {s.was !== undefined && <span className="wasv">Was: {shown(s, s.was)}. Not saved yet.</span>}
      {error && (
        <span className="err" role="alert">
          {error}
        </span>
      )}
    </div>
  )
  if (!can)
    return (
      <div className="row sg">
        {about}
        <span className="lv">{s.connected ? '' : shown(s)}</span>
      </div>
    )
  // one tap is enough, unless others share it
  if (s.kind === 'switch' && s.shared < 2) {
    const on = s.value === true
    const flip = async () => {
      setWait(true)
      setError('')
      try {
        await send('PUT', `settings/${uuid}`, [{ key: s.key, value: !on }])
      } catch (e) {
        setError((e as Error).message)
      }
      setWait(false)
    }
    return (
      <div className="row sg">
        {about}
        {wait && <span className="lv">Checking…</span>}
        <button className="tgl" role="switch" aria-checked={on} aria-labelledby={id} disabled={busy || wait} onClick={flip}>
          <i />
        </button>
      </div>
    )
  }
  return (
    <button className="row sg" disabled={busy} onClick={open}>
      {about}
      <span className="lv">{shown(s)}</span>
      <Icon name="pen" />
    </button>
  )
}

/** Few choices are all visible at once. */
const FEW = 6

/** The field that a setting is typed or picked in. */
function Field({ s, value, set }: { s: Setting; value: Content | undefined; set: (v: Content | undefined) => void }) {
  const n = typeof value === 'number' ? value : typeof s.value === 'number' ? s.value : 0
  const [unit, setUnit] = useState(() => (s.unit === 's' ? timeUnit(n) : ''))
  const by = TIMES.find(([u]) => u === unit)?.[1] ?? 1
  const [text, setText] = useState(() => (typeof s.value === 'number' ? String(round(s.value / by)) : typeof s.value === 'string' ? s.value : ''))
  const pick = s.kind === 'switch' ? [true, false].map((v) => ({ value: v as Content, name: v ? 'On' : 'Off' })) : s.choices
  if (pick?.length) {
    if (pick.length <= FEW)
      return (
        <fieldset className="pickone">
          <legend className="vh">{s.name}</legend>
          {pick.map((c) => (
            <label key={String(c.value)}>
              <input type="radio" name="value" checked={value === c.value} onChange={() => set(c.value)} />
              {c.name}
            </label>
          ))}
        </fieldset>
      )
    const at = pick.findIndex((c) => c.value === value)
    return (
      <select className="field" aria-label={s.name} value={at} onChange={(e) => set(pick[Number(e.target.value)].value)}>
        {at < 0 && <option value={-1}>{shown(s, value)}</option>}
        {pick.map((c, i) => (
          <option key={String(c.value)} value={i}>
            {c.name}
          </option>
        ))}
      </select>
    )
  }
  if (s.kind === 'clock') return <input className="field" type="time" aria-label={s.name} value={typeof value === 'number' ? hm(value) : ''} onChange={(e) => set(minutes(e.target.value))} />
  if (s.kind === 'icon') return <IconPicker value={typeof value === 'string' ? value : ''} set={set} />
  if (s.kind === 'text') return <input className="field" aria-label={s.name} value={text} maxLength={s.length} autoComplete="off" onChange={(e) => (setText(e.target.value), set(e.target.value))} />
  const change = (text: string, by: number) => {
    setText(text)
    const v = typed(text)
    set(Number.isNaN(v) ? undefined : round(v * by))
  }
  return (
    <div className="num">
      {/* not type=number: phones would hide the minus */}
      <input className="field" inputMode={s.min === undefined || s.min < 0 ? 'text' : 'decimal'} aria-label={s.name} value={text} onChange={(e) => change(e.target.value, by)} />
      {unit ? (
        <select
          className="field"
          aria-label="Unit"
          value={unit}
          onChange={(e) => {
            setUnit(e.target.value)
            change(text, TIMES.find(([u]) => u === e.target.value)![1])
          }}
        >
          <option value="s">seconds</option>
          <option value="min">minutes</option>
          <option value="h">hours</option>
        </select>
      ) : (
        <span className="m">{s.kind === 'stars' ? 'of 10' : s.unit}</span>
      )}
    </div>
  )
}

/** So many icons are shown at once. */
const ICONS = 48

const Symbol = ({ name }: { name: string }) => <i className="lxi" style={{ '--pic': `url(/api/icons/${encodeURIComponent(name)})` } as CSSProperties} />

/** An icon of the app, by its picture. */
function IconPicker({ value, set }: { value: string; set: (v: string) => void }) {
  const { data, error } = useLoad<string[]>('icons')
  const [query, setQuery] = useState('')
  if (!data) return <Wait error={error} />
  const words = query.toLowerCase().split(/[\s-]+/).filter(Boolean)
  const fit = data.filter((n) => words.every((w) => n.includes(w)))
  // the one it has comes first
  const list = [...(words.length || !data.includes(value) ? [] : [value]), ...fit.filter((n) => words.length || n !== value)].slice(0, ICONS)
  return (
    <>
      <input className="field" value={query} placeholder="Search in English, such as lamp or door" aria-label="Search the icons" autoComplete="off" onChange={(e) => setQuery(e.target.value)} />
      <div className="icg" role="group" aria-label="Icons">
        <button type="button" aria-pressed={value === 'none'} onClick={() => set('none')}>
          <span className="lxi no-i" />
          No icon of its own
        </button>
        {list.map((n) => (
          <button type="button" key={n} aria-pressed={n === value} onClick={() => set(n)}>
            <Symbol name={n} />
            {n.replaceAll('-', ' ')}
          </button>
        ))}
      </div>
      {fit.length > ICONS && <p className="m">{fit.length - ICONS} more. Search to find them.</p>}
      {!fit.length && <p className="m">No icon has this name.</p>}
    </>
  )
}

export function SettingEditor({ uuid, s, all: others = [], close }: { uuid: string; s: Setting; all?: Setting[]; close: () => void }) {
  const [value, setValue] = useState<Content | undefined>(s.value ?? undefined)
  const [all, setAll] = useState<boolean>()
  // a new field for another start value
  const [from, setFrom] = useState(s)
  const ok = fits(s, value)
  const limits = s.kind === 'number' ? range(s) : ''
  const use = (v: Content) => {
    setValue(v)
    setFrom({ ...s, value: v })
  }
  return (
    <Dialog title={s.name} close={close} ready={ok && (s.shared < 2 || all !== undefined)} done={() => send('PUT', `settings/${uuid}`, [{ key: s.key, value, all: all ?? false }])}>
      {s.help && <p className="m">{s.help}</p>}
      <Field key={String(from.value)} s={from} value={value} set={setValue} />
      {limits && <p className={ok || value === undefined ? 'm' : 'err'}>{limits}</p>}
      {noteOf(s, others, value) && (
        <p className="wasv" role="status">
          {noteOf(s, others, value)}
        </p>
      )}
      {s.kind === 'text' && !s.empty && value === '' && <p className="err">It needs a text.</p>}
      {[
        ['Before', s.was],
        ['Normally', s.default],
      ].map(
        ([word, v]) =>
          v !== undefined &&
          v !== value &&
          fits(s, v) && (
            <p className="m" key={String(word)}>
              {String(word)}: {shown(s, v)}{' '}
              <button type="button" className="lk" onClick={() => use(v)}>
                Use this
              </button>
            </p>
          ),
      )}
      {s.shared > 1 && (
        <fieldset className="pickone">
          <legend className="m">{s.shared} blocks share this, because they come from one template.</legend>
          <label>
            <input type="radio" name="all" checked={all === false} onChange={() => setAll(false)} />
            Change only this one
          </label>
          <label>
            <input type="radio" name="all" checked={all === true} onChange={() => setAll(true)} />
            Change all {s.shared}
          </label>
          {all === undefined && value !== s.value && <p className="m">Pick one of the two, then you are done.</p>}
        </fieldset>
      )}
      {!s.key.startsWith('.') && (
        <p className="m src">
          In the source: <code>{s.key}</code>
          {s.loxone && s.loxone !== s.key && (
            <>
              . In Loxone Config: <code>{s.loxone}</code>
            </>
          )}
        </p>
      )}
    </Dialog>
  )
}

// ── Who sees it ───────────────────────────────────────────────────────────────

const words = (l: Level) => LEVELS.find(([x]) => x === l)![1].toLowerCase()
const list = (rights: Right[]) => rights.map((r) => (r.level === 'everywhere' ? r.name : `${r.name} (${words(r.level)})`)).join(', ')

/** The setting that shows a block in the app at all. */
const SHOWN = 'Visu'

/** Who sees a block in the app. */
function Seen({ uuid, type, r, hidden, busy }: { uuid: string; type: string; r: Rights; hidden: boolean; busy: boolean }) {
  const [open, setOpen] = useState(false)
  // "Never" takes somebody away whom the room or the category lets see it
  const not = r.own.filter((o) => o.level === 'never')
  const seeing = r.own.filter((o) => o.level !== 'never')
  const from = r.inherited.map((i) => ({ ...i, rights: i.rights.filter((x) => !not.some((n) => id(n) === id(x))) })).filter((i) => i.rights.length)
  const place = type === 'Place' ? 'what is in this room' : type === 'Category' ? 'what is in this category' : 'it'
  const lines: ReactNode[] = [
    seeing.length > 0 && list(seeing),
    ...from.map((i) => (
      <>
        From the {i.kind} <Link to={`/config/${i.uuid}`} className="lk">{i.name}</Link>: {list(i.rights)}
      </>
    )),
    r.all.length > 0 && `Always: ${r.all.join(', ')}`,
  ].filter(Boolean)
  return (
    <div className="row sg seen">
      <div>
        <b>Who sees {place}</b>
        {lines.map((l, i) => (
          <span className="m" key={i}>
            {l}
          </span>
        ))}
        {!lines.length && <span className="m">Nobody</span>}
        {not.length > 0 && <span className="m">Not: {not.map((n) => n.name).join(', ')}</span>}
        {hidden && <span className="wasv">The app does not show it to anybody: “Show in the app” is off.</span>}
      </div>
      {r.editable && (
        <button className="btn sm" disabled={busy} onClick={() => setOpen(true)}>
          Change
        </button>
      )}
      {open && <RightsEditor uuid={uuid} place={place} r={r} close={() => setOpen(false)} />}
    </div>
  )
}

/** A right of the room and of the category is one. */
const once = (rights: Right[]) => rights.filter((r, i) => rights.findIndex((o) => id(o) === id(r) && o.level === r.level) === i)

const id = (p: Person) => `${p.kind} ${p.name}`

function RightsEditor({ uuid, place, r, close }: { uuid: string; place: string; r: Rights; close: () => void }) {
  const [own, setOwn] = useState(r.own)
  const free = r.people.filter((p) => !own.some((o) => id(o) === id(p)))
  const from = r.inherited.filter((i) => i.rights.length)
  const some = (kind: Person['kind'], label: string) => {
    const these = free.filter((p) => p.kind === kind)
    return (
      these.length > 0 && (
        <optgroup label={label}>
          {these.map((p) => (
            <option key={id(p)} value={id(p)}>
              {p.name}
            </option>
          ))}
        </optgroup>
      )
    )
  }
  return (
    <Dialog title={`Who sees ${place}`} close={close} done={() => send('PUT', `settings/${uuid}/rights`, own)}>
      {from.length > 0 && (
        <p className="m">
          Its {from.map((i) => i.kind).join(' and ')} let these see it already: {list(once(from.flatMap((i) => i.rights)))}. Add others here. "Never" takes somebody away.
        </p>
      )}
      {!own.length && <p>Nobody else yet.</p>}
      {own.map((o, i) => (
        <div className="who" key={id(o)}>
          <span>
            {o.name}
            <span className="m">{o.kind === 'group' ? 'Group' : 'User'}</span>
          </span>
          <select className="field" aria-label={`From where ${o.name} sees it`} value={o.level} onChange={(e) => setOwn(own.map((x, j) => (j === i ? { ...x, level: e.target.value as Level } : x)))}>
            {LEVELS.map(([l, name]) => (
              <option key={l} value={l}>
                {name}
              </option>
            ))}
          </select>
          <button type="button" className="ib" aria-label={`Remove ${o.name}`} onClick={() => setOwn(own.filter((_, j) => j !== i))}>
            <Icon name="close" />
          </button>
        </div>
      ))}
      {free.length > 0 && (
        <select
          className="field"
          aria-label="Add a group or user"
          value=""
          onChange={(e) => {
            const p = free.find((p) => id(p) === e.target.value)
            if (p) setOwn([...own, { ...p, level: 'everywhere' }])
          }}
        >
          <option value="">Add a group or user…</option>
          {some('group', 'Groups')}
          {some('user', 'Users')}
        </select>
      )}
    </Dialog>
  )
}
