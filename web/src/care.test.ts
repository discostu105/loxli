import { describe, expect, it } from 'vitest'
import { ended, size, stamp, updateText, type Check, type Job } from './care'

const check = (more: Partial<Check>): Check => ({ at: '2026-12-25T18:00', current: '16.1.11.6', new: null, unclear: false, main: false, remote: null, ...more })

describe('firmware', () => {
  it('says what the check found', () => {
    expect(updateText(check({}))).toBe('16.1.11.6 is the newest firmware.')
    expect(updateText(check({ new: '16.2.1.4' }))).toBe('Firmware 16.2.1.4 is out. You have 16.1.11.6.')
    expect(updateText(check({ unclear: true }))).toBe('Loxone did not say which firmware is the newest.')
  })
})

describe('a job', () => {
  it('is news for an hour after it ended', () => {
    const job = { running: false, ended: 1000 } as Job
    expect(ended(job, 1000_000 + 59 * 60_000)).toBe(true)
    expect(ended(job, 1000_000 + 61 * 60_000)).toBe(false)
    expect(ended({ ...job, running: true }, 1000_000)).toBe(false)
  })
})

describe('a backup', () => {
  it('has a size people can read', () => {
    expect(size(0)).toBe('0 MB')
    expect(size(1_540_000)).toBe(`${(1.5).toLocaleString()} MB`)
    expect(size(157_600_000)).toBe('158 MB')
    expect(size(2_340_000_000)).toBe(`${(2.3).toLocaleString()} GB`)
  })

  it('has a time, and today without the date', () => {
    const now = new Date('2026-12-25T18:00')
    expect(stamp('2026-12-25T09:05', now)).toMatch(/^today, .*9.05/)
    expect(stamp(new Date('2026-12-24T09:05').getTime() / 1000, now)).toMatch(/24.*,.*9.05/)
    expect(stamp('2025-12-01', now)).toMatch(/2025/)
    expect(stamp('2026-12-24 09:05:10', now)).toMatch(/24.*,.*9.05/)
    expect(stamp('2026-12-01', now)).not.toMatch(/2026|,.*:/)
  })
})
