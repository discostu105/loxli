import { useState } from 'react'
import { Quick } from './act'
import { byName, fold, isOn, kindOf, type Control, type House, type Kind } from './model'
import { stored } from './stored'
import { ControlRow, Link, Section } from './ui'

type By = 'room' | 'category' | 'kind'

const KINDS: Record<Kind, string> = { light: 'Lights', blind: 'Blinds', climate: 'Climate', sensor: 'Sensors', switch: 'Switches', energy: 'Energy', other: 'More' }

/** Every control of the house, to see and to switch. */
export function HousePage({ house }: { house: House }) {
  const [query, setQuery] = useState('')
  const [on, setOn] = useState(false)
  const [by, setBy] = useState<By>((stored('group') as By) ?? 'room')
  const room = new Map(house.rooms.map((r) => [r.uuid, r.name]))
  const cat = new Map(house.cats.map((c) => [c.uuid, c.name]))
  const where = (c: Control) => room.get(c.room ?? '') ?? 'No room'
  const group = (c: Control) => (by === 'room' ? where(c) : by === 'category' ? (cat.get(c.cat ?? '') ?? 'No category') : KINDS[kindOf(c)])
  const words = fold(query).split(/\s+/).filter(Boolean)
  const shown = house.controls.filter((c) => (!on || isOn(c, house.values)) && words.every((w) => fold(`${c.name} ${where(c)} ${cat.get(c.cat ?? '') ?? ''}`).includes(w))).sort(byName)
  const groups = [...new Set(shown.map(group))].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }))
  const pick = (b: By) => {
    stored('group', b)
    setBy(b)
  }
  const roomOf = (name: string) => house.rooms.find((r) => r.name === name)?.uuid
  return (
    <>
      <div>
        <h1>House</h1>
        <p className="m">{shown.length === house.controls.length ? `${shown.length} controls` : `${shown.length} of ${house.controls.length} controls`}</p>
      </div>
      <div className="lgf">
        <input id="flt" className="field" value={query} placeholder="Filter by name or room" aria-label="Filter the controls" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setQuery('')} />
        <button className={on ? 'chip on' : 'chip'} aria-pressed={on} onClick={() => setOn(!on)}>
          On now
        </button>
        <div className="seg" role="group" aria-label="Group by">
          {(['room', 'category', 'kind'] as const).map((b) => (
            <button key={b} className={by === b ? 'on' : ''} onClick={() => pick(b)}>
              {b[0].toUpperCase() + b.slice(1)}
            </button>
          ))}
        </div>
      </div>
      {!shown.length && <p className="m">Nothing matches. Clear the filter to see every control.</p>}
      <div className="cols">
        {groups.map((g) => {
          const to = by === 'room' && roomOf(g)
          return (
            <Section
              key={g}
              title={g}
              end={
                to && (
                  <Link to={`/room/${to}`} className="lk">
                    Open
                  </Link>
                )
              }
            >
              <div className="card">
                {shown
                  .filter((c) => group(c) === g)
                  .map((c) => (
                    <ControlRow key={c.uuid} c={c} house={house} sub={by === 'room' ? undefined : where(c)} quick={<Quick c={c} house={house} />} />
                  ))}
              </div>
            </Section>
          )
        })}
      </div>
    </>
  )
}
