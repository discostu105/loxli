import { useMemo, useState } from 'react'
import { useLoad } from './api'
import { useAtlas } from './atlas'
import { PROBLEM } from './devices'
import { COLUMNS, counts, csv, filtered, inAndOut, isBad, lines, sorted, walk, type By, type Hardware, type Line, type Node, type Only } from './hardware'
import { stored } from './stored'
import { Icon, Link, Section, Wait } from './ui'

const VIEWS: [By, string][] = [
  ['connection', 'Connection'],
  ['room', 'Room'],
  ['function', 'Function'],
  ['table', 'Table'],
]

/** Where a device or an input or output has its page. */
function usePlace() {
  const atlas = useAtlas()
  return (n: Node) => (n.status === 'not-in-program' ? '/changes' : n.uuid && (n.listed ? `/device/${n.uuid}` : atlas?.pageOf(n.uuid)))
}

/** An input or output, and what is wired to it. */
function Port({ n, room }: { n: Node; room?: string }) {
  const atlas = useAtlas()
  // one name can stand for several blocks
  const uses = (n.uses ?? []).filter((u, i, all) => all.findIndex((o) => o.title === u.title) === i)
  return (
    <li className="hwp">
      <span>
        {n.title}
        {n.room && n.room !== room && <span className="m"> {n.room}</span>}
      </span>
      <span className="m">
        {uses.map((u, i) => {
          const to = atlas?.pageOf(u.uuid)
          return (
            <span key={u.uuid}>
              {i > 0 && ', '}
              {to ? (
                <Link to={to} className="lk2">
                  {u.title}
                </Link>
              ) : (
                u.title
              )}
            </span>
          )
        })}
        {!uses.length && (n.unused ? <i className="free">Unused</i> : n.in_app && 'In the app')}
      </span>
    </li>
  )
}

function Open({ to, n }: { to: string; n: Node }) {
  return (
    <Link to={to} className="lk">
      Open<span className="vh"> {n.title}</span>
    </Link>
  )
}

/** A device or a group of them, to unfold. */
function Branch({ n, all, depth = 0 }: { n: Node; all: boolean; depth?: number }) {
  const children = n.children ?? []
  const [open, setOpen] = useState(children.some((c) => c.level !== 'port'))
  const place = usePlace()
  const shown = all || open
  const to = n.level === 'device' ? place(n) : undefined
  const sub = [n.type !== n.title && n.type, n.room, inAndOut(n)].filter(Boolean).join(', ')
  const body = (
    <>
      <Icon name={n.level === 'group' ? 'list' : 'device'} />
      <span>
        <b>{n.title}</b>
        {sub && <span className="m">{sub}</span>}
        {(isBad(n) || n.older_firmware) && <span className="bad">{[n.status && PROBLEM[n.status], n.older_firmware && `older firmware than others of its kind (${n.firmware})`].filter(Boolean).join(', ')}</span>}
      </span>
    </>
  )
  return (
    <li className={isBad(n) ? 'hwn off' : 'hwn'}>
      <div className="hwr">
        {children.length > 0 ? (
          <button className="hwt" aria-expanded={shown} disabled={all} onClick={() => setOpen(!open)}>
            <i className="tw" aria-hidden="true" />
            {body}
          </button>
        ) : (
          <div className="hwt">
            <i className="tw none" />
            {body}
          </div>
        )}
        {to && <Open to={to} n={n} />}
      </div>
      {shown && children.length > 0 && <Children of={n} all={all} depth={depth + 1} />}
    </li>
  )
}

function Children({ of, all, depth = 0 }: { of: Node; all: boolean; depth?: number }) {
  return (
    <ul className={depth ? 'hwl in' : 'hwl'}>
      {of.children?.map((c, i) => (c.level === 'port' ? <Port key={c.uuid ?? i} n={c} room={of.room} /> : <Branch key={c.uuid ?? `${c.title} ${i}`} n={c} all={all} depth={depth} />))}
    </ul>
  )
}

/** A Miniserver with everything in it, a room or a function: each with a heading. */
function Tree({ tree, all }: { tree: Node[]; all: boolean }) {
  const place = usePlace()
  return tree.map((n, i) => {
    const to = n.level === 'device' ? place(n) : undefined
    return (
      <Section key={`${n.title} ${i}`} title={n.title} end={to && <Open to={to} n={n} />}>
        <div className="card">
          <Children of={n.children?.length ? n : { ...n, children: [n] }} all={all} />
        </div>
      </Section>
    )
  })
}

/** One function at a time: all relays, all keys. */
function ByFunction({ tree, filtering }: { tree: Node[]; filtering: boolean }) {
  const [chosen, choose] = useState<string>()
  const at = tree.find((g) => g.title === chosen) ?? tree[0]
  if (!at) return null
  const size = (g: Node) => {
    let n = 0
    walk(g.children ?? [], (c) => void (c.level === 'port' && !c.system && n++))
    return n || (g.children?.length ?? 0)
  }
  return (
    <>
      <div className="chips" role="group" aria-label="Function">
        {tree.map((g) => (
          <button key={g.title} className={g === at ? 'chip on' : 'chip'} aria-pressed={g === at} onClick={() => choose(g.title)}>
            {g.title} <span className="m">{size(g)}</span>
          </button>
        ))}
      </div>
      <Tree key={at.title} tree={[at]} all={filtering || size(at) <= 150} />
    </>
  )
}

function Table({ tree, functions }: { tree: Node[]; functions: Record<string, string> }) {
  const [by, setBy] = useState<keyof Line>()
  const [down, setDown] = useState(false)
  const place = usePlace()
  const rows = useMemo(() => {
    const all = lines(tree, functions)
    return by ? sorted(all, by, down) : all
  }, [tree, functions, by, down])
  const sort = (c: keyof Line) => {
    setDown(by === c && !down)
    setBy(c)
  }
  const save = () => {
    // Excel reads the umlauts only with this mark
    const url = URL.createObjectURL(new Blob(['\ufeff', csv(rows)], { type: 'text/csv' }))
    const a = document.createElement('a')
    a.href = url
    a.download = 'hardware.csv'
    a.click()
    setTimeout(() => URL.revokeObjectURL(url), 1000)
  }
  return (
    <>
      <div className="acts hwx">
        <span className="m">{rows.length} lines</span>
        <button className="btn sm" onClick={save}>
          Save as CSV
        </button>
      </div>
      <div className="hw-table" tabIndex={0} role="region" aria-label="All inputs and outputs">
        <table>
          <thead>
            <tr>
              {COLUMNS.map(([key, title]) => (
                <th key={key} scope="col" aria-sort={by === key ? (down ? 'descending' : 'ascending') : undefined}>
                  <button onClick={() => sort(key)}>
                    {title}
                    {by === key && <span aria-hidden="true">{down ? ' ↓' : ' ↑'}</span>}
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((l, i) => {
              const to = l.of && place(l.of)
              return (
                <tr key={`${l.uuid} ${i}`}>
                  {COLUMNS.map(([key]) => (
                    <td key={key}>{key === 'device' && to ? <Link to={to}>{l.device}</Link> : key === 'used' && l.unused ? <i className="free">Unused</i> : key === 'status' && l.status ? PROBLEM[l.status as keyof typeof PROBLEM] || 'working' : String(l[key] ?? '')}</td>
                  ))}
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
    </>
  )
}

/** All devices with their inputs and outputs, in several ways. */
export function Devices() {
  const [by, setBy] = useState<By>(() => VIEWS.find(([v]) => v === stored('hardware'))?.[0] ?? 'connection')
  const [query, setQuery] = useState('')
  const [only, setOnly] = useState<Only>()
  const { data, error } = useLoad<Hardware>(`hardware?by=${by === 'table' ? 'connection' : by}`)
  const all = useMemo(() => counts(data?.tree ?? []), [data])
  const shown = useMemo(() => (data ? filtered(data.tree, query, only, data.functions) : []), [data, query, only])
  const pick = (v: By) => {
    stored('hardware', v)
    setBy(v)
  }
  const chips: [Only, string, number][] = [
    ['problems', 'Problems', all.problems],
    ['unused', 'Unused', all.unused],
    ['older', 'Older firmware', all.older],
  ]
  const filtering = !!query.trim() || !!only
  return (
    <>
      <div className="chd2">
        <div>
          <h1>Devices</h1>
          {data && (
            <p className="m">
              {all.devices} devices{all.problems > 0 && `, ${all.problems} with problems`}
            </p>
          )}
        </div>
        <div className="acts">
          <Link to="/devices/new" className="btn sm">
            <Icon name="plus" />
            Add a device
          </Link>
        </div>
      </div>
      <div className="lgf">
        <input id="flt" className="field" value={query} placeholder="Filter by name, room or kind" aria-label="Filter the devices" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setQuery('')} />
        <div className="seg" role="group" aria-label="Show by">
          {VIEWS.map(([v, title]) => (
            <button key={v} className={by === v ? 'on' : ''} aria-pressed={by === v} onClick={() => pick(v)}>
              {title}
            </button>
          ))}
        </div>
      </div>
      <div className="chips" role="group" aria-label="Show only">
        {chips.map(
          ([v, title, n]) =>
            (n > 0 || only === v) && (
              <button key={v} className={only === v ? 'chip on' : 'chip'} aria-pressed={only === v} onClick={() => setOnly(only === v ? undefined : v)}>
                {title} <span className="m">{n}</span>
              </button>
            ),
        )}
      </div>
      {data?.no_status && (
        <p className="note" role="alert">
          The Miniserver did not tell which devices work: {data.no_status}
        </p>
      )}
      {!data && <Wait error={error} />}
      {data && !shown.length && <p className="m">Nothing matches. Clear the filter to see every device.</p>}
      {data && shown.length > 0 && (by === 'table' ? <Table tree={shown} functions={data.functions} /> : by === 'function' ? <ByFunction tree={shown} filtering={filtering} /> : <Tree key={by} tree={shown} all={filtering} />)}
    </>
  )
}
