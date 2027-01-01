import { Fragment, StrictMode, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type FormEvent, type KeyboardEvent } from 'react'
import { createRoot } from 'react-dom/client'
import { ActHost } from './act'
import { load, useLive, useLoad } from './api'
import { ConfigHome, ConfigBlocks, BlockConfig } from './config'
import { EnergyPage, type Energy } from './energy'
import { HousePage } from './house'
import { ChatPanel, isWish, useChat, type About, type Overview } from './chat'
import { ComparePage } from './compare'
import { ChangesPage, count, DraftBar, type Draft } from './changes'
import { SavePage, SaveSource } from './history'
import { AutomationsPage } from './rules'
import { SwitchesPage } from './switches'
import { SourcePage } from './ide'
import { LogicPages, LogicPageView } from './logic'
import { Atlas, AtlasContext, type Found, type Subject, type View, type Ways, type WorldMap } from './atlas'
import { useCursor } from './cursor'
import { Dialog } from './dialog'
import { loadFiles } from './language'
import { color, inRoom, isOn, kindOf, rooms, temperature, today, type House, type SourceFile } from './model'
import { ActivityPage, ControlPage, Home, RoomPage } from './pages'
import { DevicePage } from './devices'
import { Devices } from './hardware-page'
import { AddDevice, ReplaceDevice } from './pairing'
import { about, above, findPlaces, MENU, nameOf, partOf, sectionOf, type MenuItem, type Place, type SectionId, type Step } from './places'
import { SystemPage } from './system'
import { AddGroup, GroupPage } from './groups'
import { AddUser, UserPage, Users } from './users'
import type { Outside } from './outside'
import { NewBlock } from './newblock'
import { remember, useRecent } from './recent'
import { back, go, useHash, usePath } from './router'
import { Scroll, useKeyboard } from './scroll'
import { stored } from './stored'
import './style.css'
import { Icon, Link, Wait, type IconName } from './ui'
import { ChangesViews, RoomPlaces, Views } from './views'
import { canRecord } from './voice'

function Login({ done }: { done: () => void }) {
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    // from the form: password managers may fill it in without an event React sees
    const password = new FormData(e.currentTarget).get('password')
    setError('')
    setBusy(true)
    try {
      await load('login', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ password }),
      })
      done()
    } catch (e) {
      setError((e as Error).message)
      setBusy(false)
    }
  }
  return (
    <form className="login card" method="post" action="/login" onSubmit={submit}>
      <span className="logo">loxli</span>
      {/* Password managers look for a user name, and for a tap: no autoFocus, which comes before they are ready */}
      <label htmlFor="username">
        User
        <input id="username" name="username" type="text" autoComplete="username" autoCapitalize="none" spellCheck={false} defaultValue="loxli" />
      </label>
      <label htmlFor="password">
        Password
        <input id="password" name="password" type="password" autoComplete="current-password" required />
      </label>
      {error && (
        <p className="err" role="alert">
          {error === 'wrong password' ? 'That password is wrong.' : error}
        </p>
      )}
      <button type="submit" className="btn pri full" disabled={busy}>
        Log in
      </button>
    </form>
  )
}

type Hit = Pick<Found, 'title' | 'sub' | 'path' | 'other'> & { icon: IconName; code?: boolean }

const hit = ({ kind, ...f }: Found): Hit => ({ ...f, icon: kind, code: kind === 'code' })
const goal = (p: Place): Hit => ({ title: p.title, sub: p.sub, path: p.to, icon: p.icon })

/** The search, always in sight: what is in the house, and where to do something. Before
 * anything is typed, it has what was looked at last. `ask` and `chat` are there if there is
 * an assistant. */
function Search(p: { house: House; atlas: Atlas; menu: MenuItem[]; view: View | 'config'; here: string; again: unknown; ask?: (text: string) => void; chat?: () => void; speak?: () => void }) {
  const { house, atlas, menu, view, here, again, ask, chat, speak } = p
  const [query, setQuery] = useState('')
  const [pick, setPick] = useState<number>()
  const [open, setOpen] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const [files, setFiles] = useState<SourceFile[]>([])
  const recent = useRecent()
  const typed = !!query.trim()
  useEffect(() => {
    let gone = false
    // without them, it finds the rest
    if (typed) loadFiles().then((f) => f && !gone && setFiles(f.files), () => {})
    return () => {
      gone = true
    }
  }, [typed, again])
  const found = useMemo(() => {
    if (!typed) return recent.filter((f) => f.path !== here).slice(0, 5).map(hit)
    const look = (query: string) => {
      const places = findPlaces(query).filter((x) => x.place.to !== '/energy' || menu.some((m) => m.id === 'energy'))
      const by = (named: boolean) => places.filter((x) => x.named === named).map((x) => goal(x.place))
      // a place with this name, then the house, then what may be meant
      return [...by(true), ...atlas.find(house, files, query, view).map(hit), ...by(false)]
    }
    const all = look(query)
    const less = about(query)
    return all.length || !less ? all : look(less)
  }, [typed, recent, here, query, atlas, house, files, view, menu])
  const rows = found.length + (ask && typed ? 1 : 0)
  const at = pick ?? (!typed ? undefined : ask && isWish(query, found.length) ? found.length : 0)
  const label = ask ? 'Find or ask something' : 'Find something'
  useEffect(() => {
    const key = (e: globalThis.KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 'k') {
        e.preventDefault()
        input.current?.focus()
      }
    }
    addEventListener('keydown', key)
    return () => removeEventListener('keydown', key)
  }, [])
  const done = () => {
    setQuery('')
    setPick(undefined)
    setOpen(false)
    input.current?.blur()
  }
  const show = (path: string) => {
    done()
    go(path)
  }
  const tell = () => {
    if (!ask) return
    ask(query)
    done()
  }
  const key = (e: KeyboardEvent) => {
    if (e.key === 'Escape') return query ? setQuery('') : done()
    const other = at !== undefined && found[at]?.other
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && other) {
      e.preventDefault()
      return show(other)
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step && rows) {
      e.preventDefault()
      setPick(at === undefined ? (step > 0 ? 0 : rows - 1) : (at + step + rows) % rows)
    }
  }
  const config = view === 'config'
  return (
    <form
      className="ask"
      role="search"
      onFocus={() => setOpen(true)}
      onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setOpen(false)}
      onSubmit={(e) => {
        e.preventDefault()
        if (at === undefined) return
        if (found[at]) show(found[at].path)
        else tell()
      }}
    >
      {open && (
        // a tap keeps the focus, or the list is gone before it counts
        <div className="card srl" onMouseDown={(e) => e.preventDefault()}>
          {!typed && (
            <p className="m srh">{found.length ? 'Looked at last' : 'Type a name, or what you want to do: backup, new automation, add a user'}</p>
          )}
          {found.map((f, i) => (
            <div key={f.path} ref={i === pick ? seen : undefined} className={`row rq ${i === at ? 'pk' : ''} ${f.code ? 'cd' : ''}`}>
              <button type="button" className="rql" onClick={() => show(f.path)}>
                <Icon name={f.icon} />
                <div>
                  <b>{f.title}</b>
                  <span className="m">{f.sub}</span>
                </div>
              </button>
              {f.other && typed && (
                <button type="button" className="ib oth" title={`${config ? 'See it live' : 'Change it in Config'} (Ctrl Enter)`} aria-label={`${f.title}: ${config ? 'see it live' : 'change it in Config'}`} onClick={() => show(f.other!)}>
                  <Icon name={config ? 'room' : 'pen'} />
                </button>
              )}
            </div>
          ))}
          {typed && ask && (
            <button type="button" className={`row asks ${at === found.length ? 'pk' : ''}`} onClick={tell}>
              <Icon name="chat" />
              <div>
                <b>Ask the assistant</b>
                <span className="m">{query}</span>
              </div>
            </button>
          )}
          {typed && !ask && !found.length && <p className="m none">Nothing found</p>}
        </div>
      )}
      <Icon name="find" />
      <input
        ref={input}
        value={query}
        placeholder={label}
        aria-label={label}
        autoComplete="off"
        onChange={(e) => {
          setQuery(e.target.value)
          setPick(undefined)
        }}
        onKeyDown={key}
      />
      <kbd aria-hidden="true">Ctrl K</kbd>
      {speak && !query && (
        <button type="button" className="ib" aria-label="Speak to the assistant" onClick={speak}>
          <Icon name="mic" />
        </button>
      )}
      {chat && (
        <button type="button" className="ib" aria-label="Assistant" onClick={chat}>
          <Icon name="chat" />
        </button>
      )}
    </form>
  )
}

/** Keep what the arrow keys picked in sight. */
const seen = (el: HTMLElement | null) => el?.scrollIntoView({ block: 'nearest' })

/** The sidebar of a wide screen. */
function Rail(p: { house?: House; menu: MenuItem[]; section?: SectionId; part: string; room?: string; unsaved: number; theme: string; flip: () => void; help: () => void }) {
  const [mini, setMini] = useState(stored('rail') === 'mini')
  const [folded, setFolded] = useState(stored('rooms') === 'folded')
  const resize = () => {
    stored('rail', mini ? 'full' : 'mini')
    setMini(!mini)
  }
  const fold = () => {
    stored('rooms', folded ? 'open' : 'folded')
    setFolded(!folded)
  }
  return (
    <nav className={mini ? 'rail mini' : 'rail'} aria-label="Main">
      <Link to="/" className="logo">
        <span>loxli</span>
      </Link>
      <div className="rb">
        <span className="rg">See and switch</span>
        {p.menu.map((m, i) => {
          const open = m.id === p.section
          const parts = open && !mini ? (m.parts?.slice(1) ?? []) : []
          const below = parts.some((s) => s.to === p.part)
          return (
            <Fragment key={m.id}>
              {m.id === 'config' && <span className="rg">Change the program</span>}
              <Link to={m.to} className={`ri ${below ? 'in' : open ? 'on' : ''} ${m.id === 'config' ? 'cfg' : ''}`} current={open && !below} title={mini ? m.title : undefined}>
                <Icon name={m.icon} />
                <span>{m.title}</span>
                {m.id === 'config' && p.unsaved > 0 && !parts.length && <em aria-label={`${p.unsaved} not saved`}>{p.unsaved}</em>}
                <kbd aria-hidden="true">{i + 1}</kbd>
              </Link>
              {parts.length > 0 && (
                <div className={m.id === 'config' ? 'rs cfg' : 'rs'} role="group" aria-label={m.title}>
                  {parts.map((s) => (
                    <Link key={s.to} to={s.to} className={s.to === p.part ? 'ri on' : 'ri'} current={s.to === p.part}>
                      <span>{s.title}</span>
                      {s.to === '/changes' && p.unsaved > 0 && <em aria-label={`${p.unsaved} not saved`}>{p.unsaved}</em>}
                    </Link>
                  ))}
                </div>
              )}
            </Fragment>
          )
        })}
        {/* they lead out of Config and System */}
        {p.house && !mini && p.section !== 'config' && p.section !== 'system' && (
          <>
            <button className="rh" aria-expanded={!folded} onClick={fold}>
              Rooms
              <Icon name="down" />
            </button>
            {rooms(p.house)
              .filter((r) => !folded || r.uuid === p.room)
              .map((r) => {
                const lit = inRoom(p.house!, r.uuid).find((c) => kindOf(c) === 'light' && isOn(c, p.house!.values))
                return (
                  <Link key={r.uuid} to={`/room/${r.uuid}`} className={r.uuid === p.room ? 'ri on' : 'ri'}>
                    <i className="dot" style={lit && ({ '--c': color(lit, p.house!.values) } as CSSProperties)} />
                    <span>{r.name}</span>
                    {lit && <small className="vh">light on</small>}
                    <small className="tn">{temperature(p.house!, r.uuid)}</small>
                  </Link>
                )
              })}
          </>
        )}
      </div>
      <div className="rf">
        <button className="ri" onClick={p.help} aria-label="Keyboard shortcuts" title={mini ? 'Keyboard shortcuts' : undefined}>
          <Icon name="keys" />
          <span>Shortcuts</span>
          <kbd aria-hidden="true">?</kbd>
        </button>
        <button className="ri" onClick={p.flip} aria-label="Switch between light and dark">
          <Icon name="theme" />
          <span>{p.theme === 'dark' ? 'Light' : 'Dark'}</span>
        </button>
        <button className="ri" onClick={resize} aria-label={mini ? 'Expand the sidebar' : 'Collapse the sidebar'}>
          <Icon name="panel" />
          <span>Collapse</span>
        </button>
      </div>
    </nav>
  )
}

/** The menu at the bottom of a phone. */
function Tabs({ menu, section, unsaved }: { menu: MenuItem[]; section?: SectionId; unsaved: number }) {
  return (
    <nav className="navbar" aria-label="Main">
      {menu.map((m) => (
        <Link key={m.id} to={m.to} className={`${m.id === section ? 'on' : ''} ${m.id === 'config' ? 'cfg' : ''}`} current={m.id === section}>
          <Icon name={m.icon} />
          {m.title}
          {m.id === 'config' && unsaved > 0 && <em aria-label={`${unsaved} not saved`}>{unsaved}</em>}
        </Link>
      ))}
    </nav>
  )
}

/** The pages of a section, where no sidebar shows them. */
function Parts({ of, part, unsaved, label }: { of: Place[]; part: string; unsaved: number; label: string }) {
  return (
    <nav className={`ctabs ${label === 'Config' ? 'many' : ''}`} aria-label={label}>
      {of.map((p) => (
        <Link key={p.to} to={p.to} current={p.to === part} className={p.to === part ? 'on' : ''}>
          {p.title}
          {p.to === '/changes' && unsaved > 0 && <em>{unsaved}</em>}
        </Link>
      ))}
    </nav>
  )
}

/** Where a page is: the pages above it, and its own name once its heading is out of sight. */
function Crumbs({ steps, title }: { steps: Step[]; title?: string }) {
  if (!steps.length && !title) return null
  return (
    <nav className="crumbs" aria-label="Where you are">
      {steps.map((s) => (
        <Link key={s.to} to={s.to}>
          {s.title}
        </Link>
      ))}
      {title && <span aria-hidden="true">{title}</span>}
    </nav>
  )
}

/** What `useKeys` and the search listen to. */
function Keys({ menu, close }: { menu: MenuItem[]; close: () => void }) {
  const list: [string, string][] = [
    ['Ctrl K', 'Find something, from everywhere'],
    ['Ctrl Enter', 'In the search: open it the other way, live or in Config'],
    ['/', 'The filter of the page, or the search'],
    ...menu.map((m, i): [string, string] => [String(i + 1), m.title]),
    ['n', 'On a control: now'],
    ['c', 'On a control: its history'],
    ['w', 'On a control: why it switched'],
    ['e', 'On a control: change it in Config'],
    ['?', 'This list'],
  ]
  return (
    <Dialog title="Keyboard shortcuts" kind="Help" close={close}>
      <dl className="kys">
        {list.map(([k, what]) => (
          <Fragment key={k}>
            <dt>
              <kbd>{k}</kbd>
            </dt>
            <dd>{what}</dd>
          </Fragment>
        ))}
      </dl>
    </Dialog>
  )
}

/** The keys of a wide screen, as in `loxli tui`: the sections by number, and the views of a control. */
function useKeys(menu: MenuItem[], page: string, id: string | undefined, help: () => void) {
  useEffect(() => {
    const key = (e: globalThis.KeyboardEvent) => {
      const t = e.target as HTMLElement
      if (e.ctrlKey || e.metaKey || e.altKey || t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || document.querySelector('dialog[open]')) return
      const n = Number(e.key)
      if (n >= 1 && n <= menu.length) return go(menu[n - 1].to)
      if (e.key === '/') {
        e.preventDefault()
        return (document.getElementById('flt') ?? document.querySelector<HTMLElement>('.ask input'))?.focus()
      }
      if (e.key === '?') return help()
      if (page !== 'control' || !id) return
      const to = { n: `/control/${id}`, c: `/control/${id}#history`, w: `/control/${id}#why`, e: `/config/${id}` }[e.key]
      if (to) go(to, e.key !== 'e')
    }
    addEventListener('keydown', key)
    return () => removeEventListener('keydown', key)
  }, [menu, page, id, help])
}

/** What the user looks at, for the assistant. */
function seenAs({ kind, id }: Subject, ways: Ways): About | undefined {
  if (kind === 'thing') return ways.title ? { title: ways.title, page: ways.control ?? ways.config ?? '', block: id } : undefined
  if (kind === 'room') return { title: ways.title, page: `/room/${id}` }
  const file = ways.source?.split('#')[0]
  return file ? { title: ways.title || decodeURIComponent(file.slice('/source/'.length)), page: file } : undefined
}

function App() {
  const [open, setOpen] = useState<boolean>()
  const [theme, setTheme] = useState(stored('theme') ?? 'dark')
  const live = useLive(open === true)
  useKeyboard()
  const draft = useLoad<Draft>(open && live.house ? 'draft' : null, live.draft).data
  const outside = useLoad<Outside>(open && live.house ? 'outside' : null, live.outside).data
  const overview = useLoad<Overview>(open && live.house ? 'ai' : null).data
  const energy = useLoad<Energy>(open && live.house ? 'energy' : null).data
  // a house without meters has no Energy
  const menu = useMemo(() => MENU.filter((m) => m.id !== 'energy' || !energy || !!energy.flow || energy.top.length > 0), [energy])
  const ai = overview?.on ?? false
  const speech = canRecord && (overview?.speech ?? false)
  const chat = useChat()
  const talking = ai && chat.open
  const path = usePath()
  const [page = '', id, sub] = path
  const section = sectionOf(path)
  const [keys, setKeys] = useState(false)
  const help = useCallback(() => setKeys(true), [])
  useKeys(menu, page, id, help)
  const hash = useHash()
  // the heading of the page, once it is scrolled out of sight
  const [past, setPast] = useState('')
  const cursor = useCursor()
  const house = live.house
  const again = `${live.draft} ${live.outside} ${live.saving?.running}`
  const { data: map, error: mapError } = useLoad<WorldMap>(open && house ? 'map' : null, again)
  const { rooms: houseRooms, controls: houseControls } = house ?? {}
  const atlas = useMemo(
    () => houseRooms && houseControls && new Atlas(map ?? { things: [], refs: {}, pages: [] }, { rooms: houseRooms, controls: houseControls }),
    [map, houseRooms, houseControls],
  )
  const file = path.slice(1).join('/')
  const at = atlas?.at(path, hash, page === 'source' && cursor?.file === file ? cursor.line : undefined)
  const ways = at && atlas?.ways(at.subject)
  const about = at && ways && seenAs(at.subject, ways)

  const here = location.pathname + (page === 'logic' ? location.hash : '')
  const subject = at?.subject.kind
  const title = ways?.title
  useEffect(() => {
    document.title = title || nameOf(partOf(path)) || 'loxli'
    if (!title || !subject || subject === 'file') return
    const kind = subject === 'page' ? 'logic' : subject === 'room' ? 'room' : control ? kindOf(control) : page === 'device' ? 'device' : 'other'
    const of = section === 'config' ? { config: 'Settings', logic: 'Page of Loxone Config', source: 'Source' }[page] : undefined
    remember({ title, sub: [of, subject === 'thing' ? near?.name : of ? undefined : 'Room'].filter(Boolean).join(', '), path: here, kind })
  }, [here, title, subject])

  useEffect(() => {
    load<{ ok: boolean }>('session').then(
      (s) => setOpen(s.ok),
      () => setOpen(true),
    )
  }, [])
  useEffect(() => {
    if (live.locked) setOpen(false)
  }, [live.locked])
  useEffect(() => {
    document.documentElement.dataset.theme = theme
  }, [theme])

  const control = page === 'control' ? house?.controls.find((c) => c.uuid === id) : undefined
  const room = page === 'activity' ? id : ways?.room
  const near = control && house?.rooms.find((r) => r.uuid === control.room)
  // the page glows in the color of the light
  const lit =
    house &&
    (control ?? house.controls.find((c) => page === 'room' && c.room === id && kindOf(c) === 'light' && isOn(c, house.values)))
  const glow = house && lit && kindOf(lit) === 'light' && isOn(lit, house.values) ? color(lit, house.values) : '#69c350'
  useEffect(() => {
    document.documentElement.style.setProperty('--lamp', glow)
  }, [glow])

  if (open === undefined) return null
  if (!open) return <Login done={() => setOpen(true)} />

  const flip = () => {
    const next = theme === 'dark' ? 'light' : 'dark'
    stored('theme', next)
    setTheme(next)
  }
  // it scrolls by itself
  const comparing = page === 'changes' && id === 'source'
  // a save, and its source
  const saved = page === 'save' && !!id
  const full = comparing || (saved && sub === 'source') || page === 'source' || (page === 'logic' && !!id)
  const props = house && { house, fresh: live.activity, draft: live.draft, busy: live.saving?.running ?? false }
  const steps = above(path, { room: near && { to: `/room/${near.uuid}`, title: near.name }, title: ways?.title })
  // Config's own pages, above them a bar with all of them where the sidebar has none
  const tabs = steps.length < 2 && !full && page !== 'save' ? MENU.find((m) => m.id === section)?.parts : undefined
  const part = partOf(path)
  const body = !props ? (
    <Wait error={live.error} />
  ) : page === '' ? (
    <Home {...props} ask={ai ? chat.ask : undefined} />
  ) : page === 'room' && atlas && id && (sub === 'logic' || sub === 'source') ? (
    map ? (
      <RoomPlaces atlas={atlas} room={id} name={ways?.title ?? ''} what={sub} again={again} />
    ) : (
      <Wait error={mapError} />
    )
  ) : page === 'room' ? (
    <RoomPage {...props} room={id ?? ''} />
  ) : page === 'control' ? (
    <ControlPage key={id} {...props} uuid={id ?? ''} />
  ) : page === 'house' ? (
    <HousePage house={props.house} />
  ) : page === 'energy' ? (
    <EnergyPage />
  ) : page === 'config' && !id ? (
    <ConfigHome draft={draft} outside={outside} saving={live.saving} />
  ) : page === 'config' && id === 'controls' ? (
    <ConfigBlocks house={props.house} again={again} />
  ) : page === 'config' && id === 'new' ? (
    <NewBlock type={sub} draft={live.draft} busy={props.busy} />
  ) : page === 'config' ? (
    <BlockConfig key={id} {...props} uuid={id ?? ''} />
  ) : page === 'activity' ? (
    <ActivityPage {...props} room={id} />
  ) : page === 'automations' ? (
    <AutomationsPage {...props} mode={today(props.house).mode} />
  ) : page === 'switches' ? (
    <SwitchesPage {...props} />
  ) : page === 'devices' && id === 'new' ? (
    <AddDevice />
  ) : page === 'devices' ? (
    <Devices />
  ) : page === 'users' && id === 'new' ? (
    <AddUser outside={outside} />
  ) : page === 'users' && id === 'groups' && sub === 'new' ? (
    <AddGroup />
  ) : page === 'users' && id === 'groups' && sub ? (
    <GroupPage key={sub} uuid={sub} draft={live.draft} outside={outside} />
  ) : page === 'users' && id && id !== 'groups' ? (
    <UserPage key={id} uuid={id} outside={outside} />
  ) : page === 'users' ? (
    <Users outside={outside} draft={live.draft} />
  ) : page === 'system' ? (
    <SystemPage />
  ) : page === 'device' && id && sub === 'replace' ? (
    <ReplaceDevice key={id} uuid={id} draft={live.draft} />
  ) : page === 'device' ? (
    <DevicePage key={id} {...props} uuid={id ?? ''} />
  ) : comparing ? (
    <ComparePage files={draft?.files} />
  ) : saved && sub === 'source' ? (
    <SaveSource key={id} commit={id} />
  ) : saved ? (
    <SavePage key={id} commit={id} idle={!count(draft) && !outside?.kept.length && !props.busy} again={again} />
  ) : page === 'changes' ? (
    <ChangesPage draft={draft} saving={live.saving} fresh={live.draft} outside={outside} />
  ) : page === 'source' ? (
    <SourcePage again={again} />
  ) : page === 'logic' ? (
    !id ? (
      <LogicPages again={again} />
    ) : (
      <LogicPageView house={props.house} uuid={id} again={again} draft={live.draft} />
    )
  ) : (
    <p className="m">This page does not exist.</p>
  )
  return (
    <AtlasContext value={atlas}>
      <div className={talking ? 'frame talk' : 'frame'}>
        <Rail house={house} menu={menu} section={section} part={part} room={room} unsaved={count(draft)} theme={theme} flip={flip} help={help} />
        <main className="app">
          <div className={`top ${steps.length ? '' : 'root'} ${section === 'config' ? 'cfg' : ''}`}>
            {steps.length || full ? (
              <button className="ib" aria-label="Back" onClick={() => back(steps.at(-1)?.to ?? '/')}>
                <Icon name="back" />
              </button>
            ) : (
              <span className="logo only-small">loxli</span>
            )}
            <Crumbs steps={steps} title={full ? ways?.title : past} />
            {at && section === 'config' ? (
              <Views ways={ways} view={at.view} />
            ) : page === 'changes' && (comparing || count(draft) > 0) ? (
              <ChangesViews source={comparing} />
            ) : (
              saved && <ChangesViews source={sub === 'source'} at={`/save/${id}`} />
            )}
            <span className="sp" />
            {/* an old save is not the draft */}
            {section === 'config' && !saved && <span className="mode">You edit the draft, not the house</span>}
            <span className="only-small">
              <button className="ib" aria-label="Switch between light and dark" onClick={flip}>
                <Icon name="theme" />
              </button>
            </span>
          </div>
          {house && (live.error || !house.online) && (
            <p className="note" role="status">
              {live.error ??
                (house.restarting
                  ? 'The Miniserver restarts its program. Live values come back in about a minute.'
                  : 'The Miniserver is not connected. Values may be old.')}
            </p>
          )}
          {full ? (
            body
          ) : (
            <Scroll key={path.join('/')} path={path.join('/')} past={setPast}>
              {tabs && <Parts of={tabs} part={part} unsaved={count(draft)} label={section === 'config' ? 'Config' : 'System'} />}
              {body}
            </Scroll>
          )}
        </main>
        {house && (
          <div className="dock">
            {(page !== 'changes' || comparing) && <DraftBar draft={draft} saving={live.saving} outside={outside} review={comparing ? 'Save or discard' : undefined} />}
            {atlas && <Search house={house} atlas={atlas} menu={menu} view={section !== 'config' ? 'control' : at && at.view !== 'control' ? at.view : 'config'} here={here} again={live.draft} ask={ai ? chat.ask : undefined} chat={ai ? (chat.open ? chat.hide : chat.show) : undefined} speak={speech ? chat.speak : undefined} />}
          </div>
        )}
        {house && <Tabs menu={menu} section={section} unsaved={count(draft)} />}
        <ActHost />
        {keys && <Keys menu={menu} close={() => setKeys(false)} />}
        {talking && <ChatPanel chat={chat} news={live.news} fresh={live.again + live.draft} saving={live.saving} about={about} speech={speech} />}
      </div>
    </AtlasContext>
  )
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
