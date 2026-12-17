import { effectiveZone, localTime, zoneChoice, zoneLabel, type ZoneChoice } from './zones.ts'

const key = 'ourpanel.display.zone'
const button = document.querySelector<HTMLButtonElement>('[data-zone]')!
const picker = document.querySelector<HTMLDialogElement>('#zones')!
const search = picker.querySelector('input')!
const list = picker.querySelector<HTMLElement>('[data-zones]')!
let choice: ZoneChoice = { kind: 'device' }

function deviceZone() {
  return Intl.DateTimeFormat().resolvedOptions().timeZone
}

export function displayZone(now: Date) {
  const zone = effectiveZone(choice, deviceZone())
  const label = zoneLabel(zone, now)
  const follows = choice.kind === 'device'
  button.textContent = label + (follows ? ' *' : '')
  button.setAttribute('aria-label', `Time zone: ${label}, ${follows ? 'device' : 'pinned'}`)
  return zone
}

export function setupPicker(refresh: () => void) {
  function restore() {
    try { choice = zoneChoice(localStorage.getItem(key)) } catch { /* Keep session choice. */ }
  }
  restore()
  window.addEventListener('storage', event => {
    if (event.key === key || event.key === null) {
      restore()
      refresh()
    }
  })
  button.addEventListener('click', () => {
    const now = new Date()
    const device = deviceZone()
    const zones = new Set(['UTC', device, ...Intl.supportedValuesOf('timeZone')])
    if (choice.kind === 'pinned') zones.add(choice.zone)
    const options = document.createDocumentFragment()
    for (const value of ['', ...[...zones].sort()]) {
      const zone = value || device
      const row = document.createElement('button')
      const label = document.createElement('span')
      const city = document.createElement('small')
      const time = document.createElement('time')
      label.textContent = zoneLabel(zone, now) + (value ? '' : ' * (device)')
      city.textContent = zone.replaceAll('_', ' ')
      time.textContent = localTime(now, zone)
      label.append(city)
      row.append(label, time)
      row.value = value
      row.setAttribute('aria-pressed', String(value === (choice.kind === 'device' ? '' : choice.zone)))
      options.append(row)
    }
    list.replaceChildren(options)
    search.value = ''
    picker.showModal()
    list.scrollTop = 0
  })
  search.addEventListener('input', () => {
    const query = search.value.trim().toLowerCase().replaceAll('_', ' ')
    for (const row of list.querySelectorAll('button')) {
      row.hidden = !!row.value && !row.textContent.toLowerCase().includes(query)
    }
  })
  list.addEventListener('click', event => {
    const row = (event.target as Element).closest('button')
    if (!row) return
    choice = zoneChoice(row.value)
    try {
      if (row.value) localStorage.setItem(key, row.value)
      else localStorage.removeItem(key)
    } catch { /* The in-memory choice still applies. */ }
    picker.close()
    refresh()
  })
}
