import { openPage, finishPage } from './pages.ts'
import { effectiveZone, localTime, zoneChoice, zoneLabel, type ZoneChoice } from './zones.ts'

const key = 'ourpanel.display.zone'
const button = document.querySelector<HTMLButtonElement>('[data-zone]')!
const picker = document.querySelector<HTMLElement>('#zones')!
const search = picker.querySelector('input')!
const list = picker.querySelector<HTMLElement>('[data-zones]')!
let choice: ZoneChoice = { kind: 'device' }

function deviceZone() {
  return Intl.DateTimeFormat().resolvedOptions().timeZone
}

export function displayZone(now: Date) {
  const device = deviceZone()
  const zone = effectiveZone(choice, device)
  const label = zoneLabel(zone, now)
  const follows = choice.kind === 'device'
  button.textContent = label + (follows ? ' *' : '')
  button.setAttribute('aria-label', `Time zone: ${label}, ${follows ? 'device' : 'pinned'}`)
  if (!picker.hidden) {
    for (const row of list.querySelectorAll('button')) {
      updatePreview(row, now, device)
    }
  }
  return zone
}

function updatePreview(row: HTMLButtonElement, now: Date, device: string) {
  const zone = row.value || device
  if (row.dataset.previewZone !== zone) {
    row.dataset.previewZone = zone
    const label = row.querySelector('span')!
    const city = document.createElement('small')
    city.textContent = zone.replaceAll('_', ' ')
    label.replaceChildren(zoneLabel(zone, now) + (row.value ? '' : ' * (device)'), city)
  }
  row.querySelector('time')!.textContent = localTime(now, zone)
  row.setAttribute('aria-pressed', String(row.value === (choice.kind === 'device' ? '' : choice.zone)))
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
      const row = document.createElement('button')
      row.append(document.createElement('span'), document.createElement('time'))
      row.value = value
      updatePreview(row, now, device)
      options.append(row)
    }
    list.replaceChildren(options)
    search.value = ''
    openPage(picker, button)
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
    finishPage(picker)
    refresh()
  })
}
