import { describe, expect, it } from 'vitest'
import { range, series, shift, span, summary, ticks, climateRank } from './curves'

const data = {
  names: ['Temperatur'],
  points: [
    { t: '2026-12-12 00:00:00', v: [20.5] },
    { t: '2026-12-12 12:00:00', v: [18] },
    { t: '2026-12-12 18:00:00', v: [22.25] },
    { t: '2026-12-13 00:30:00', v: [30] },
  ],
}

describe('curves', () => {
  it('steps over days and months', () => {
    expect(shift('2026-12-31', 1)).toBe('2027-01-01')
    expect(shift('2026-03-01', -1)).toBe('2026-02-28')
    expect(shift('2026-01', -1)).toBe('2025-12')
    expect(shift('2026-12', 1)).toBe('2027-01')
  })

  it('places the values of a day, and leaves out the next day', () => {
    const s = series(data, 0, '2026-12-12')
    expect(s.map((p) => p.x)).toEqual([0, 0.5, 0.75])
    const sum = summary(s)!
    expect(sum.low.y).toBe(18)
    expect(sum.high.t).toBe('2026-12-12 18:00:00')
    expect(sum.average).toBeCloseTo(20.25)
    expect(sum.last.y).toBe(22.25)
  })

  it('has room around the values, also for a flat line', () => {
    const [lo, hi] = range(series(data, 0, '2026-12-12'))
    expect(lo).toBeLessThan(18)
    expect(hi).toBeGreaterThan(22.25)
    const flat = range([{ x: 0, y: 0, t: '' }])
    expect(flat[1]).toBeGreaterThan(flat[0])
    expect(summary([])).toBeUndefined()
  })

  it('marks hours of a day and days of a month', () => {
    expect(ticks('2026-12-12').map((t) => t.label)).toEqual(['00:00', '06:00', '12:00', '18:00'])
    expect(ticks('2026-02').map((t) => t.label)).toEqual(['1', '8', '15', '22'])
    expect(span('2026-12').length).toBe(31 * 86_400_000)
  })
})

describe('climate rank', () => {
  it('puts temperature, humidity and CO2 first', () => {
    const formats = ['%.0fppm', '%.1f', '%.0f%%', '%.1f°C', null]
    expect([...formats].sort((a, b) => climateRank(a) - climateRank(b))).toEqual(['%.1f°C', '%.0f%%', '%.0fppm', '%.1f', null])
  })
})
