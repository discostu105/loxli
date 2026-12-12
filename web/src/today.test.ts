import { describe, expect, it } from 'vitest'
import { onSince, today, type Activity, type House } from './model'

const act = (ts: number, what: string): Activity => ({ control: 'c', ts, what, triggerType: 'logic' })

describe('on since', () => {
  it('is the event after the last switch-off', () => {
    const acts = [act(30, "Stimmung 'Gedimmt' aktiviert"), act(20, 'Präsenz erkannt'), act(10, 'Beleuchtung abgeschaltet'), act(5, 'Präsenz erkannt')]
    expect(onSince(acts)).toBe(20)
    expect(onSince([act(9, 'Switched off'), act(1, 'on')])).toBeUndefined()
    expect(onSince([act(9, "Stimmung 'Aus' aktiviert")])).toBeUndefined()
    expect(onSince([act(30, 'Präsenz erkannt'), act(9, "Stimmung 'Aus' aktiviert")])).toBe(30)
  })

  it('does not know when the events do not go back far enough', () => {
    expect(onSince([act(30, 'Präsenz erkannt')])).toBeUndefined()
    expect(onSince([])).toBeUndefined()
  })
})

describe('today', () => {
  it('names the mode and the sun', () => {
    const h = {
      globals: { operatingMode: 'm', sunrise: 'r', sunset: 's' },
      modes: { '8': 'Samstag' },
      values: { m: 8, r: 465, s: 965 },
    } as unknown as House
    expect(today(h)).toEqual({ mode: 'Samstag', sunrise: '07:45', sunset: '16:05' })
    expect(today({ values: {} } as unknown as House)).toEqual({ mode: undefined, sunrise: undefined, sunset: undefined })
  })
})
