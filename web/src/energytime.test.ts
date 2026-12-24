import { describe, expect, it } from 'vitest'
import { energy, kilo, labeled, marks, placed, runs, step, within, type PowerPoint } from './energytime'

const point = (t: string): PowerPoint => ({ t, production: 1, consumption: 1, grid: 0, battery: 0, from: null })

describe('energy over time', () => {
  it('writes kilowatt hours, whatever the unit', () => {
    expect(kilo(1500, 'W')).toBe(1.5)
    expect(energy(1.5, 'kW')).toBe(`${(1.5).toLocaleString()} kWh`)
    expect(energy(0.02, null)).toBe('0 kWh')
    expect(energy(212.798, 'kW')).toBe('213 kWh')
  })

  it('steps by its own length, and not past today', () => {
    expect(step({ days: 7, until: '2026-12-24' }, -1, '2026-12-24')).toEqual({ days: 7, until: '2026-12-17' })
    expect(step({ days: 7, until: '2026-12-20' }, 1, '2026-12-24')).toEqual({ days: 7, until: '2026-12-24' })
    expect(step({ days: 1, until: '2026-12-31' }, 1, '2027-02-01').until).toBe('2027-01-01')
  })

  it('knows the days of a period', () => {
    const week = { days: 7, until: '2026-12-24' }
    expect(within(week, '2026-12-18')).toBe(true)
    expect(within(week, '2026-12-17')).toBe(false)
    expect(within(week, '2026-12-25')).toBe(false)
  })

  it('marks round values up to the highest', () => {
    expect(marks(9.8)).toEqual([0, 2.5, 5, 7.5, 10])
    expect(marks(51.5)).toEqual([0, 20, 40, 60])
    expect(marks(0.3)).toEqual([0, 0.1, 0.2, 0.3])
    expect(marks(0)).toEqual([0, 1])
  })

  it('places a value in the middle of its quarter hour', () => {
    const p = placed([point('2026-12-12 00:00:00'), point('2026-12-12 12:00:00')], '2026-12-12')
    expect(p[0].x).toBeCloseTo(7.5 / 1440)
    expect(p[1].x).toBeCloseTo(0.5 + 7.5 / 1440)
  })

  it('leaves gaps where nothing was recorded', () => {
    expect(runs([1, 2, 0, 0, 3], (n) => n > 0)).toEqual([[1, 2], [3]])
    expect(runs([], () => true)).toEqual([])
  })

  it('labels a week in full, a month by the week', () => {
    expect([0, 3, 6].every((i) => labeled(i, 7))).toBe(true)
    expect(Array.from({ length: 30 }, (_, i) => i).filter((i) => labeled(i, 30))).toEqual([1, 8, 15, 22, 29])
  })
})
