import { useState } from 'react'
import { send, useLoad } from './api'
import { useAtlas } from './atlas'
import { link, matching, portsOf, start, type End, type Named, type Port, type Side, type Wires } from './connection'
import { Dialog } from './dialog'
import { go } from './router'
import type { BlockView } from './setting'
import { Icon, Link, Row, Section, Wait } from './ui'

const SIDES: [Side, string, string][] = [
  ['in', 'Inputs', 'What it reacts to'],
  ['out', 'Outputs', 'What it passes on'],
]

/** What goes into a block and what comes out of it, to connect it. */
export function Connections({ data, wires, draft, busy }: { data: BlockView; wires: Wires; draft: number; busy: boolean }) {
  const [open, setOpen] = useState<Side>()
  if (!SIDES.some(([side]) => portsOf(wires, side).length)) return null
  return (
    <>
      <div className="cols">
        {SIDES.map(([side, title, what]) => {
          const ports = portsOf(wires, side)
          if (!ports.length) return null
          const used = ports.filter((p) => p.ends?.length)
          return (
            <Section
              key={side}
              id={side === 'in' ? 'inputs' : 'outputs'}
              title={title}
              end={
                wires.editable &&
                ports.some((p) => !p.closed) && (
                  <button className="btn sm" disabled={busy} aria-label={side === 'in' ? 'Connect an input' : 'Connect an output'} onClick={() => setOpen(side)}>
                    <Icon name="plus" />
                    Connect
                  </button>
                )
              }
            >
              <p className="m">{used.length ? `${what}.` : `${what}. Nothing is connected yet.`}</p>
              {used.length > 0 && (
                <div className="card">
                  {used.map((p) => (
                    <PortRows key={p.key} uuid={data.uuid} side={side} port={p} editable={wires.editable} busy={busy} />
                  ))}
                </div>
              )}
            </Section>
          )
        })}
      </div>
      {open && <Connect data={data} side={open} ports={portsOf(wires, open)} draft={draft} close={() => setOpen(undefined)} />}
    </>
  )
}

function PortRows({ uuid, side, port, editable, busy }: { uuid: string; side: Side; port: Port; editable: boolean; busy: boolean }) {
  return (
    <div className="prt" role="group" aria-label={port.name}>
      <p>
        <b>{port.name}</b>
        {port.help && <span className="m">{port.help}</span>}
      </p>
      {port.ends?.map((e) => (
        <EndRow key={`${e.uuid} ${e.key} ${e.name}`} uuid={uuid} side={side} port={port} end={e} can={editable && !e.fixed} busy={busy} />
      ))}
    </div>
  )
}

function EndRow({ uuid, side, port, end, can, busy }: { uuid: string; side: Side; port: Port; end: End; can: boolean; busy: boolean }) {
  const [wait, setWait] = useState(false)
  const [error, setError] = useState('')
  const off = async () => {
    setWait(true)
    setError('')
    try {
      await send('PUT', 'connections', { disconnect: [link(side, uuid, port.key, end.uuid!, end.key)] })
    } catch (e) {
      setError((e as Error).message)
    }
    setWait(false)
  }
  const about = [end.port, end.kind !== end.name && end.kind, end.device !== end.name && end.device, end.room].filter(Boolean).join(' · ')
  return (
    <div className="end">
      <div>
        {end.uuid ? (
          <Link to={`/config/${end.uuid}`} className="lk">
            {end.name || end.kind}
          </Link>
        ) : (
          <code>{end.name}</code>
        )}
        {about && <span className="m">{about}</span>}
        {end.fixed && <span className="m">{end.fixed}</span>}
        {error && (
          <span className="err" role="alert">
            {error}
          </span>
        )}
      </div>
      {can && (
        <button className="ib" title="Disconnect" aria-label={`Disconnect ${end.name || end.kind}`} disabled={busy || wait} onClick={off}>
          {wait ? <span className="m">…</span> : <Icon name="close" />}
        </button>
      )}
    </div>
  )
}

/** So many blocks are shown at once. */
const FOUND = 30

interface Listed extends Named {
  takes?: boolean
  gives?: boolean
}

/** Connect a block with another one. */
function Connect({ data, side, ports, draft, close }: { data: BlockView; side: Side; ports: Port[]; draft: number; close: () => void }) {
  const [own, setOwn] = useState(() => start(ports, side))
  const [other, setOther] = useState<Listed>()
  const [picked, setPicked] = useState<string>()
  const far = side === 'in' ? 'out' : 'in'
  const there = useLoad<Wires>(other ? `connections/${other.uuid}` : null, draft)
  const theirs = there.data ? portsOf(there.data, far) : []
  const at = picked ?? start(theirs, far)
  const port = ports.find((p) => p.key === own)
  const name = data.title || data.kind
  // an output may go to many, an input is best told what to do by one
  const taken = (side === 'in' ? port : other && theirs.find((p) => p.key === at))?.ends ?? []
  return (
    <Dialog
      kind="Connect"
      title={side === 'in' ? `What ${name} reacts to` : `What ${name} passes on`}
      doneText="Connect"
      ready={!!own && !!other && !!at}
      done={() => send('PUT', 'connections', { connect: [link(side, data.uuid, own, other!.uuid, at)] })}
      close={close}
    >
      <PortField label={`${side === 'in' ? 'Input' : 'Output'} of ${name}`} side={side} ports={ports} value={own} set={setOwn} />
      {port?.value !== undefined && <p className="m">It is set to {port.value} now. The connection replaces that.</p>}
      <div className="fgr">
        <span className="lab">{side === 'in' ? 'From which block' : 'To which block'}</span>
        {other ? (
          <>
            <div className="end pickd">
              <div>
                <b>{other.name || other.kind}</b>
                <span className="m">{[other.kind !== other.name && other.kind, other.device !== other.name && other.device, other.room].filter(Boolean).join(' · ')}</span>
              </div>
              <button type="button" className="btn sm" onClick={() => (setOther(undefined), setPicked(undefined))}>
                Change
              </button>
            </div>
            {!there.data && <Wait error={there.error} />}
            {there.data && <PortField label={side === 'in' ? 'Its output' : 'Its input'} side={far} ports={theirs} value={at} set={setPicked} />}
          </>
        ) : (
          <Blocks not={data.uuid} room={data.room} can={side === 'in' ? 'gives' : 'takes'} draft={draft} pick={setOther} />
        )}
      </div>
      {taken.length > 0 && (
        <div className="note" role="status">
          <b>Something is connected to this input already</b>
          <p>{taken.map((e) => [e.name || e.kind, e.port, e.room].filter(Boolean).join(', ')).join(' and ')}. It stays, so both act on it then. Disconnect it if this should replace it.</p>
        </div>
      )}
    </Dialog>
  )
}

/** Pick an input or an output. */
function PortField({ label, side, ports, value, set }: { label: string; side: Side; ports: Port[]; value: string; set: (key: string) => void }) {
  const port = ports.find((p) => p.key === value)
  const some = (more: boolean) =>
    ports
      .filter((p) => !!p.more === more)
      .map((p) => (
        <option key={p.key} value={p.key} disabled={!!p.closed}>
          {p.name}
          {p.closed ? ' (set by its template)' : ''}
        </option>
      ))
  const rare = some(true)
  const usual = some(false)
  return (
    <label className="lab">
      {label}
      <select className="field" value={value} onChange={(e) => set(e.target.value)}>
        {!value && <option value="">{side === 'in' ? 'Pick an input' : 'Pick an output'}</option>}
        {usual}
        {rare.length > 0 && usual.length > 0 ? <optgroup label="More">{rare}</optgroup> : rare}
      </select>
      {port?.help && <span className="m">{port.help}</span>}
    </label>
  )
}

/** Find a block by its name, room or kind. */
function Blocks({ not, room, can, draft, pick }: { not: string; room?: string; can: 'takes' | 'gives'; draft: number; pick: (b: Listed) => void }) {
  const { data, error } = useLoad<{ blocks: Listed[] }>('blocks', `pick ${draft}`)
  const [query, setQuery] = useState('')
  if (!data) return <Wait error={error} />
  const found = matching(
    data.blocks.filter((b) => b[can] && b.uuid !== not),
    query,
    room,
  )
  return (
    <>
      <input
        className="field"
        value={query}
        placeholder="Search by name, room or kind"
        aria-label="Search the blocks"
        autoComplete="off"
        onChange={(e) => setQuery(e.target.value)}
        // it would send the form
        onKeyDown={(e) => {
          if (e.key !== 'Enter') return
          e.preventDefault()
          if (query && found.length) pick(found[0])
        }}
      />
      <div className="card pks">
        {found.slice(0, FOUND).map((b) => (
          <button type="button" className="row" key={b.uuid} onClick={() => pick(b)}>
            <div>
              <b>{b.name || b.kind}</b>
              <span className="m">{[b.kind !== b.name && b.kind, b.device !== b.name && b.device, b.room].filter(Boolean).join(' · ')}</span>
            </div>
          </button>
        ))}
      </div>
      {found.length > FOUND && <p className="m">{found.length - FOUND} more. Search to find them.</p>}
      {!found.length && <p className="m">Nothing matches.</p>}
      <p className="m">
        Not there yet?{' '}
        <Link to="/config/new" className="lk">
          Create a block
        </Link>{' '}
        first.
      </p>
    </>
  )
}

/** What can go into a block. */
export function Adds({ data, wires }: { data: BlockView; wires: Wires }) {
  if (!wires.adds?.length) return null
  return (
    <Section title="Add to it">
      <div className="card">
        {wires.adds.map((a) => (
          <Row key={a.type} to={`/config/new/${a.type}#${data.uuid}`} lead={<Icon name="plus" />} title={a.name} />
        ))}
      </div>
    </Section>
  )
}

/** So many names are listed. */
const NAMES = 8

function Names({ of }: { of: string[] }) {
  const names = [...new Set(of)]
  return (
    <ul className="nms">
      {names.slice(0, NAMES).map((n) => (
        <li key={n}>{n}</li>
      ))}
      {names.length > NAMES && <li className="m">and {names.length - NAMES} more</li>}
    </ul>
  )
}

/** Delete a block, after a look at what goes with it. */
export function Delete({ data, wires, busy }: { data: BlockView; wires: Wires; busy: boolean }) {
  const [open, setOpen] = useState(false)
  const unknown = useAtlas()?.isNew(data.uuid)
  const { can, why, also = [] } = wires.delete
  const name = data.title || data.kind
  const gone = new Set(also.map((a) => a.uuid))
  const ends = [...wires.inputs, ...wires.outputs].flatMap((p) => p.ends ?? []).filter((e) => e.uuid && e.uuid !== data.uuid && !gone.has(e.uuid))
  if (!can) return <p className="m">It cannot be deleted here. {why}</p>
  return (
    <div>
      <button className="btn sm del" disabled={busy} onClick={() => setOpen(true)}>
        Delete {name}
      </button>
      {open && (
        <Dialog
          kind="Delete"
          title={`Delete ${name}?`}
          doneText="Delete"
          done={async () => {
            await send('DELETE', `blocks/${data.uuid}`)
            go('/config/controls', true)
          }}
          close={() => setOpen(false)}
        >
          {also.length > 0 && (
            <div>
              <p>This goes with it:</p>
              <Names of={also.map((a) => a.name)} />
            </div>
          )}
          {ends.length > 0 && (
            <div>
              <p>These are no longer connected with it:</p>
              <Names of={ends.map((e) => e.name || e.kind || '')} />
            </div>
          )}
          <p className="m">{unknown ? 'It was never saved, so nothing changes in the house.' : 'The house keeps it until you save.'}</p>
        </Dialog>
      )}
    </div>
  )
}
