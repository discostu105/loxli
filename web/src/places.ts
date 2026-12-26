// Where everything is in loxli: the menu, the way back up from a page, and what the
// search finds besides the house. One list, so a place has the same name everywhere.

import { fold } from './model'
import type { IconName } from './ui'

export type SectionId = 'home' | 'rooms' | 'activity' | 'energy' | 'system' | 'config'

/** A page, or a part of one, that has a name. */
export interface Place {
  to: string
  title: string
  icon: IconName
  /** What it is for */
  sub: string
  /** Other words for it: those of Loxone Config, and German ones */
  words?: string
}

export interface MenuItem extends Place {
  id: SectionId
  /** Its pages, the first is the section itself */
  parts?: Place[]
}

const SYSTEM: Place[] = [
  { to: '/system', title: 'Miniserver', icon: 'health', sub: 'Messages, firmware, backups and the log', words: 'status zustand' },
  { to: '/devices', title: 'Devices', icon: 'device', sub: 'What is connected, and what does not answer', words: 'periphery peripherie geräte hardware tree air extension offline battery batterie status' },
  { to: '/users', title: 'Users', icon: 'user', sub: 'Who may use the house, and what each group may do', words: 'benutzer people groups gruppen rights rechte permissions password passwort kennwort nfc tag code codes door tür access zutritt login' },
]

const CONFIG: Place[] = [
  { to: '/config', title: 'Overview', icon: 'pen', sub: 'What is not saved, and what looks wrong', words: 'config loxone program programm' },
  { to: '/switches', title: 'Wall switches', icon: 'switch', sub: 'What each key does', words: 'buttons keys push taster schalter touch' },
  { to: '/automations', title: 'Automations', icon: 'clock', sub: 'What the house does by itself', words: 'rules schedules timers automatic regeln automatikregeln zeitschaltuhr zeiten' },
  { to: '/config/controls', title: 'Blocks', icon: 'gear', sub: 'Every light, blind, sensor, device and room: change, connect, create', words: 'settings properties parameters eigenschaften bausteine einstellungen' },
  { to: '/logic', title: 'Pages', icon: 'logic', sub: 'The pages of Loxone Config, with their wires', words: 'logic logik seiten programming drawing' },
  { to: '/source', title: 'Source', icon: 'code', sub: 'The program as text', words: 'lox logic code files quelltext' },
  { to: '/changes', title: 'Changes', icon: 'check', sub: 'Save or discard your draft, look at earlier saves, undo one', words: 'save discard history versions undo draft speichern verwerfen verlauf rückgängig' },
]

/** The menu. All but the last show the house and switch it, Config changes its program. */
export const MENU: MenuItem[] = [
  { id: 'home', to: '/', title: 'Home', icon: 'room', sub: 'What needs a look, and the rooms', words: 'start overview übersicht' },
  { id: 'rooms', to: '/house', title: 'Rooms', icon: 'list', sub: 'Every light, blind and sensor, to see and to switch', words: 'house controls haus räume zimmer kategorien categories' },
  { id: 'activity', to: '/activity', title: 'Activity', icon: 'activity', sub: 'What switched, and why', words: 'history events verlauf ereignisse' },
  { id: 'energy', to: '/energy', title: 'Energy', icon: 'energy', sub: 'Where the power comes from and where it goes', words: 'power solar battery meters strom verbrauch zähler photovoltaik' },
  { id: 'system', to: '/system', title: 'System', icon: 'server', sub: 'The Miniserver, its devices and its users', parts: SYSTEM },
  { id: 'config', to: '/config', title: 'Config', icon: 'pen', sub: 'Change what the house does', parts: CONFIG },
]

/** What only the search leads to: a part of a page, and what can be done there. */
const MORE: Place[] = [
  { to: '/system#messages', title: 'Messages', icon: 'look', sub: 'What the Miniserver wants somebody to see', words: 'meldungen warnings warnungen' },
  { to: '/system#backups', title: 'Backups', icon: 'file', sub: 'Make one, download it, delete it', words: 'sicherung sichern sd card sd-karte' },
  { to: '/system#firmware', title: 'Firmware', icon: 'server', sub: 'Which one runs, and whether there is a new one', words: 'update version aktualisieren restart reboot neustart' },
  { to: '/system#blocked', title: 'Blocked logins', icon: 'user', sub: 'Whom the Miniserver keeps out', words: 'firewall lockout gesperrt' },
  { to: '/system#log', title: 'Log', icon: 'file', sub: 'What the Miniserver writes down', words: 'errors fehler protokoll def.log' },
  { to: '/devices/new', title: 'Add a device', icon: 'plus', sub: 'Search for it and pair it', words: 'pairing learn tree air new gerät anlernen einlernen gerätesuche koppeln neu' },
  { to: '/users/new', title: 'Add a user', icon: 'plus', sub: 'A login for the app and the door', words: 'new people benutzer anlegen neu' },
  { to: '/users/groups/new', title: 'Add a group', icon: 'plus', sub: 'What its members may do', words: 'new rights permissions gruppe benutzergruppe rechte anlegen neu' },
  { to: '/config/new', title: 'New block', icon: 'plus', sub: 'Pick what it should do, name it, connect it', words: 'add create insert baustein anlegen einfügen neu' },
  { to: '/automations#new', title: 'New automation', icon: 'plus', sub: 'At a time, or when something happens', words: 'add create rule schedule timer regel zeitschaltuhr anlegen neu' },
  { to: '/automations#modes', title: 'Operating modes', icon: 'clock', sub: 'Holidays, and which mode is on when', words: 'betriebsarten betriebsmodus betriebszeiten urlaub feiertag vacation calendar kalender' },
]

const item = (id: SectionId) => MENU.find((m) => m.id === id)!

/** Everything with a name, the menu first. */
const ALL: Place[] = [...MENU, ...MENU.flatMap((m) => m.parts?.slice(1) ?? []), ...MORE]

/** The section a page belongs to. */
export function sectionOf([page = '', , sub]: string[]): SectionId | undefined {
  if (page === '') return 'home'
  if (page === 'room') return sub === 'logic' || sub === 'source' ? 'config' : 'rooms'
  if (page === 'house' || page === 'control') return 'rooms'
  if (page === 'activity' || page === 'energy') return page
  if (['system', 'devices', 'device', 'users'].includes(page)) return 'system'
  if (['config', 'switches', 'automations', 'logic', 'source', 'changes', 'save'].includes(page)) return 'config'
}

export interface Step {
  to: string
  title: string
}

/** The pages above a page, the topmost first. `room` is the room of a control, `title` the name of a device. */
export function above([page = '', id, sub]: string[], { room, title }: { room?: Step; title?: string } = {}): Step[] {
  const step = ({ to, title }: Place): Step => ({ to, title })
  const at = (to: string) => step(ALL.find((p) => p.to === to)!)
  const config = step(item('config'))
  const system = step(item('system'))
  switch (page) {
    case 'control':
      return [at('/house'), ...(room ? [room] : [])]
    case 'room':
      return sub ? [config, at(`/${sub}`)] : [at('/house')]
    case 'activity':
      return id ? [at('/activity')] : []
    case 'devices':
    case 'users':
      return id ? [system, at(`/${page}`)] : [system]
    case 'device':
      return [system, at('/devices'), ...(sub ? [{ to: `/device/${id}`, title: title || 'Device' }] : [])]
    case 'config':
      if (!id) return []
      if (id === 'controls') return [config]
      return [config, at('/config/controls'), ...(id === 'new' && sub ? [{ to: '/config/new', title: 'New block' }] : [])]
    case 'switches':
    case 'automations':
      return [config]
    case 'logic':
    case 'source':
    case 'changes':
      return id ? [config, at(`/${page}`)] : [config]
    case 'save':
      return [config, at('/changes'), ...(sub ? [{ to: `/save/${id}`, title: 'Save' }] : [])]
  }
  return []
}

/** The page of the menu that a page belongs to: itself, or the one it opened from. */
export const partOf = (path: string[]): string => {
  const here = `/${path.join('/')}`
  return ALL.some((p) => p.to === here) && !MORE.some((p) => p.to === here) ? here : (above(path).findLast((s) => ALL.some((p) => p.to === s.to) && s.to !== '/config/new')?.to ?? here)
}

/** The name of a page of the menu. */
export const nameOf = (to: string) => ALL.find((p) => p.to === to)?.title

/** The places that fit what was typed: those with that name, and those with such a word. */
export function findPlaces(query: string, max = 4): { place: Place; named: boolean }[] {
  const words = fold(query).split(/\s+/).filter(Boolean)
  if (!words.length) return []
  const starts = (text: string, w: string) => fold(text).split(/[\s,]+/).some((t) => t.startsWith(w))
  const fit = (p: Place) => (words.every((w) => starts(p.title, w)) ? 0 : words.every((w) => starts(`${p.title} ${p.words ?? ''}`, w)) ? 1 : 2)
  return ALL.map((place) => ({ place, at: fit(place) }))
    .filter((x) => x.at < 2)
    .sort((a, b) => a.at - b.at)
    .slice(0, max)
    .map(({ place, at }) => ({ place, named: at === 0 }))
}

// What people type to do something, which is in no name.
const DOING = new Set(
  'on off up down open close switch turn change set make how to the a my in of and an aus ein auf zu schalten einschalten ausschalten ändern einstellen machen der die das im wie warmer cooler colder brighter darker wärmer kälter heller dunkler höher'.split(' ').map(fold),
)

/** A query without what somebody wants to do with it: "all lights off" is about all lights. */
export function about(query: string): string | undefined {
  const words = query.split(/\s+/).filter(Boolean)
  const left = words.filter((w) => !DOING.has(fold(w)))
  return left.length && left.length < words.length ? left.join(' ') : undefined
}
