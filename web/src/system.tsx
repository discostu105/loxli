import { useEffect, useRef, useState } from 'react'
import { useLoad } from './api'
import { Icon, Row, Section, Wait } from './ui'

export interface SysDevice {
  name: string
  kind: string
  place: string | null
  online: boolean
  battery: number | null
  signal: number | null
  last_seen: string | null
  /** 3 offline, 2 low battery, 1 weak signal, 0 fine */
  problem: number
}

interface Counter {
  name: string
  value: number | null
  error: boolean
}

export interface SystemState {
  firmware: string
  program: string
  diag: {
    cpu: number | null
    sps: number | null
    tasks: number | null
    sd: string | null
    plc: string | null
    clock_drift: number | null
  } | null
  heap: number | null
  sdError: boolean
  devices: SysDevice[]
  counters: Counter[]
}

interface LogLine {
  time: string
  level: 'info' | 'important' | 'warning' | 'error'
  text: string
}

interface Log {
  lines: LogLine[]
  found: number
  read: number
}

/** Counts up every `ms` while the page is open. */
export function useTick(ms: number): number {
  const [n, setN] = useState(0)
  useEffect(() => {
    const t = setInterval(() => document.visibilityState === 'visible' && setN((n) => n + 1), ms)
    return () => clearInterval(t)
  }, [ms])
  return n
}

/** Lost buffers are routine under load, not an error. */
const routine = (name: string) => /no buffer|exhausted/i.test(name)

export const trouble = (d: SysDevice) =>
  !d.online ? 'offline' : d.battery !== null && d.battery < 20 ? `battery ${d.battery}%` : d.signal !== null && d.signal <= 1 ? 'weak radio signal' : ''

const SAMPLES = 60

function Spark({ values, max = 100 }: { values: number[]; max?: number }) {
  if (values.length < 2) return null
  const pts = values.map((v, i) => `${((SAMPLES - values.length + i) / (SAMPLES - 1)) * 100},${20 - (Math.min(v, max) / max) * 18}`).join(' ')
  return (
    <svg className="spk" viewBox="0 0 100 20" preserveAspectRatio="none" aria-hidden>
      <polyline points={pts} vectorEffect="non-scaling-stroke" />
    </svg>
  )
}

function clock(drift: number | null | undefined): string {
  if (drift === null || drift === undefined) return 'unknown'
  if (Math.abs(drift) < 2) return 'on time'
  const s = Math.round(drift)
  return `${Math.abs(s)} s ${s > 0 ? 'ahead' : 'behind'}`
}

function Miniserver({ s, cpu, heap }: { s: SystemState; cpu: number[]; heap: number[] }) {
  const d = s.diag
  return (
    <Section title="Miniserver">
      <div className="card">
        <div className="kv">
          <span>Firmware</span>
          <b>{s.firmware}</b>
        </div>
        <div className="kv">
          <span>Program</span>
          <b className={s.program === 'running' ? '' : 'bad'}>{d?.plc ?? s.program}</b>
        </div>
        <div className="kv">
          <span>CPU</span>
          <span className="sv2">
            <Spark values={cpu} />
            <b>{d?.cpu != null ? `${Math.round(d.cpu)}%` : '–'}</b>
          </span>
        </div>
        <div className="kv">
          <span>Memory</span>
          <span className="sv2">
            <Spark values={heap} />
            <b>{s.heap != null ? `${Math.round(s.heap)}%` : '–'}</b>
          </span>
        </div>
        {d?.tasks != null && (
          <div className="kv">
            <span>Tasks</span>
            <b>{d.tasks}</b>
          </div>
        )}
        <div className="kv">
          <span>SD card</span>
          <b className={s.sdError ? 'bad' : ''}>{s.sdError ? 'reports errors' : d?.sd ? 'fine' : 'unknown'}</b>
        </div>
        <div className="kv">
          <span>Clock</span>
          <b className={Math.abs(d?.clock_drift ?? 0) > 60 ? 'bad' : ''}>{clock(d?.clock_drift)}</b>
        </div>
      </div>
    </Section>
  )
}

function DeviceHealth({ devices }: { devices: SysDevice[] }) {
  const bad = devices.filter((d) => d.problem > 0).sort((a, b) => b.problem - a.problem || a.name.localeCompare(b.name))
  return (
    <Section title="Devices">
      <div className="card">
        {bad.length === 0 && <Row lead={<Icon name="check" />} title={`All ${devices.length} devices are well`} />}
        {bad.map((d, i) => (
          <Row key={i} className="dv off" lead={<Icon name="device" />} title={d.name} sub={[trouble(d), d.kind, d.place].filter(Boolean).join(', ')} />
        ))}
        <Row to="/devices" lead={<Icon name="list" />} title="All devices" sub="Against the program: missing and replaced ones" />
      </div>
    </Section>
  )
}

function Network({ counters, first }: { counters: Counter[]; first?: Counter[] }) {
  const errors = counters.filter((c) => c.error && !routine(c.name))
  const was = (name: string) => first?.find((c) => c.name === name)?.value ?? null
  const newer = errors.filter((c) => c.value !== null && was(c.name) !== null && c.value > was(c.name)!)
  const ever = errors.filter((c) => (c.value ?? 0) > 0)
  return (
    <Section title="Bus and network">
      <div className="card">
        {newer.length > 0 ? (
          newer.map((c) => <Row key={c.name} className="dv off" lead={<Icon name="look" />} title={c.name} sub={`${c.value! - was(c.name)!} new since you opened this page`} />)
        ) : (
          <Row lead={<Icon name="check" />} title="No new errors" sub={ever.length ? `Since the last start: ${ever.map((c) => `${c.name} ${c.value}`).join(', ')}` : 'None since the last start'} />
        )}
      </div>
    </Section>
  )
}

const LEVELS: [string, string][] = [
  ['', 'All'],
  ['warning', 'Warnings'],
  ['error', 'Errors'],
]

function LogView() {
  const [find, setFind] = useState('')
  const [level, setLevel] = useState('')
  const [query, setQuery] = useState('')
  useEffect(() => {
    const t = setTimeout(() => setQuery(find.trim()), 300)
    return () => clearTimeout(t)
  }, [find])
  const tick = useTick(30_000)
  const { data, error } = useLoad<Log>(`system/log?level=${level}&find=${encodeURIComponent(query)}`, tick)
  const day = new Date().toLocaleDateString('sv-SE')
  return (
    <Section title="Log">
      <div className="lgf">
        <input className="field" value={find} placeholder="Find in the log" aria-label="Find in the log" onChange={(e) => setFind(e.target.value)} />
        <div className="seg" role="group" aria-label="Level">
          {LEVELS.map(([k, label]) => (
            <button key={k} className={level === k ? 'on' : ''} onClick={() => setLevel(k)}>
              {label}
            </button>
          ))}
        </div>
      </div>
      {!data ? (
        <Wait error={error} />
      ) : (
        <div className="card lg">
          {data.lines.length === 0 && <p className="m pad">No line fits.</p>}
          {data.lines.map((l, i) => (
            <div key={i} className={`lgl ${l.level}`}>
              <time>{l.time.startsWith(day) ? l.time.slice(11, 19) : l.time.slice(5, 16)}</time>
              <span>{l.text}</span>
            </div>
          ))}
          {data.found > data.lines.length && <p className="m pad">{data.found - data.lines.length} older lines are not shown. Find narrows them down.</p>}
        </div>
      )}
    </Section>
  )
}

export function SystemPage() {
  const tick = useTick(5000)
  const { data, error } = useLoad<SystemState>('system', tick)
  const [cpu, setCpu] = useState<number[]>([])
  const [heap, setHeap] = useState<number[]>([])
  const first = useRef<Counter[]>(undefined)
  useEffect(() => {
    if (!data) return
    first.current ??= data.counters
    const add = (v: number | null | undefined) => (a: number[]) => (v == null ? a : [...a, v].slice(-SAMPLES))
    setCpu(add(data.diag?.cpu))
    setHeap(add(data.heap))
  }, [data])
  return (
    <>
      <div>
        <h1>System</h1>
        <p className="m">How the Miniserver and its devices are</p>
      </div>
      {!data && <Wait error={error} />}
      {data && (
        <div className="cols">
          <Miniserver s={data} cpu={cpu} heap={heap} />
          <div className="sec2">
            <DeviceHealth devices={data.devices} />
            <Network counters={data.counters} first={first.current} />
          </div>
        </div>
      )}
      <LogView />
      <p className="m">Firmware updates and restarts stay with Loxone Config and the Loxone app.</p>
    </>
  )
}
