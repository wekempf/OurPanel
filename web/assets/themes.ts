import { readChoice, selectTheme, type Choice } from './theme-choice.ts'

const key = 'ourpanel.display.theme'
const builtin = { id: 'default', name: 'OurPanel', author: 'Built-in', preview: true }
type Theme = typeof builtin & { icons?: Record<string, string> }
type Catalog = { themes: Record<string, Theme>, symbols: [string, string, string][], warnings: number }
let catalog: Catalog = { themes: {}, symbols: [], warnings: 0 }
let scheduled: string | undefined
let zone = ''
let scheduleRequest: AbortController | undefined
let scheduleFailed = false
export const themeChoices = () => [builtin, ...Object.values(catalog.themes)]
export function icons() {
  const list = new Map<string, { name: string; symbol?: string; image?: string }>()
  for (const [key, name, symbol] of catalog.symbols) list.set(`default:${key}`, { name, symbol })
  for (const theme of Object.values(catalog.themes)) {
    for (const [key, name] of Object.entries(theme.icons ?? {})) {
      list.set(`${theme.id}:${key}`, { name, image: `/themes/${theme.id}/${key}.webp` })
    }
  }
  return list
}
let choice = readChoice(null)
let today = ''
let selected: string | undefined
let sheet: HTMLLinkElement | undefined
let settings: HTMLElement | undefined
let request: AbortController | undefined
let unavailable = false
let failed = false
let unsaved = false
let recovery = new URLSearchParams(location.search).get('theme') === 'default'

function restore() {
  try { choice = readChoice(localStorage.getItem(key)) } catch { /* Session-only preference. */ }
}
restore()
window.addEventListener('storage', event => {
  if (event.key !== key && event.key !== null) return
  restore()
  apply()
})

function describe() {
  if (!settings) return
  const { id, reason } = selectTheme(today, choice, scheduled)
  settings.querySelector<HTMLButtonElement>('[data-resume]')!.hidden = !choice.temporary || today > choice.temporary.through
  const preferred = Object.hasOwn(catalog.themes, choice.id) ? choice.id : builtin.id
  for (const button of settings.querySelectorAll<HTMLButtonElement>('[data-theme-id]')) {
    button.setAttribute('aria-pressed', String(button.value === preferred))
    button.toggleAttribute('data-current', button.value === (failed || recovery ? builtin.id : id) && button.value !== preferred)
  }
  const active = settings.querySelector<HTMLElement>('[data-active]')!
  const theme = Object.hasOwn(catalog.themes, id) ? catalog.themes[id] : builtin
  active.textContent = recovery ? 'Using OurPanel · Recovery mode' :
    failed ? 'Using OurPanel · Theme unavailable' : `Active: ${theme.name} · ${reason}`
  const warning = settings.querySelector<HTMLElement>('[data-warning]')!
  warning.hidden = !unsaved && !unavailable && !catalog.warnings && !scheduleFailed
  warning.textContent = unsaved ? 'Theme changed for now. Browser storage is unavailable. Choose the theme again to retry.' : scheduleFailed ? 'Couldn’t refresh today’s schedule.' : unavailable ? 'Couldn’t refresh themes. Reopen Settings to try again.' :
    'Some theme packages or schedules couldn’t be loaded. Check the installation.'
}

function apply(force = false) {
  const { id } = selectTheme(today, choice, scheduled)
  if (!force && selected === id) { describe(); return }
  selected = id
  sheet?.remove()
  sheet = undefined
  failed = id !== builtin.id && !Object.hasOwn(catalog.themes, id)
  if (!document.body.hasAttribute('data-built-in') && !recovery && id !== builtin.id && !failed) {
    const link = document.createElement('link')
    link.rel = 'stylesheet'
    link.href = `/themes/${id}/theme.css`
    link.onerror = () => {
      if (sheet !== link) return
      link.remove()
      failed = true
      describe()
    }
    sheet = link
    document.head.append(link)
  }
  describe()
}

export function settingsMode(active: boolean) {
  document.body.toggleAttribute('data-built-in', active)
  apply(true)
}

function save(next: Choice) {
  recovery = false
  choice = next
  const value = next.temporary ? `${next.id}:${next.temporary.id}:${next.temporary.through}` : next.id
  try { localStorage.setItem(key, value); unsaved = false } catch { unsaved = true }
  apply(true)
}

function cards(root: HTMLElement) {
  const temporary = root.querySelector<HTMLSelectElement>('[data-temporary]')!
  const through = root.querySelector<HTMLInputElement>('[data-through]')!
  temporary.replaceChildren(new Option('No override', ''), ...themeChoices().map(theme => new Option(theme.name, theme.id)))
  through.min = today
  const active = choice.temporary && choice.temporary.through >= today ? choice.temporary : undefined
  temporary.value = active?.id ?? ''
  through.value = active?.through ?? today
  const form = root.querySelector<HTMLFormElement>('.temporary-theme')!
  function update() {
    if (!temporary.value) {
      save({ id: choice.id })
      through.value = today
    } else if (through.reportValidity()) {
      save({ id: choice.id, temporary: { id: temporary.value, through: through.value } })
    }
  }
  temporary.onchange = update
  through.onchange = () => { if (temporary.value) update() }
  form.onsubmit = event => { event.preventDefault(); update() }
  root.querySelector<HTMLButtonElement>('[data-resume]')!.onclick = () => { temporary.value = ''; update() }
  const grid = root.querySelector('.theme-grid')!
  const themes = Object.values(catalog.themes).sort((a, b) => a.name.localeCompare(b.name))
  grid.replaceChildren(...[builtin, ...themes].map(theme => {
    const card = document.createElement('button')
    card.value = card.dataset.themeId = theme.id
    const preview = document.createElement('span')
    preview.className = 'preview'
    if (theme.preview) {
      const image = new Image()
      image.alt = ''
      image.loading = 'lazy'
      image.onerror = () => image.remove()
      image.src = theme === builtin ? '/assets/day.webp' : `/themes/${theme.id}/preview.webp`
      preview.append(image)
    }
    const name = document.createElement('strong')
    name.textContent = theme.name
    const author = document.createElement('small')
    author.textContent = theme.author
    card.append(preview, name, author)
    card.addEventListener('click', () => save({ ...choice, id: theme.id }))
    return card
  }))
}

async function discover(openingSettings: boolean) {
  request?.abort()
  const controller = new AbortController()
  request = controller
  const path = openingSettings ? '/settings/themes' : '/themes'
  try {
    const response = await fetch(`${path}?preferred=${encodeURIComponent(choice.id)}`, {
      signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10_000)]),
    })
    if (!response.ok) throw new Error('Theme catalog unavailable')
    const result: Catalog = await response.json()
    if (controller.signal.aborted) return
    catalog = result
    document.dispatchEvent(new Event('ourpanel:catalog'))
    unavailable = false
    if (settings && openingSettings) cards(settings)
    apply(true)
  } catch {
    if (controller.signal.aborted) return
    unavailable = true
    describe()
  }
}

export async function refreshSchedule() {
  if (!document.body.hasAttribute('data-decorations') || !today || document.hidden) return
  scheduleRequest?.abort()
  const controller = scheduleRequest = new AbortController()
  const tomorrow = new Date(`${today}T00:00:00Z`)
  tomorrow.setUTCDate(tomorrow.getUTCDate() + 1)
  const params = new URLSearchParams({ start: today, end: tomorrow.toISOString().slice(0, 10), zone })
  try {
    const response = await fetch(`/calendar/appearance?${params}`, {
      headers: { 'X-OurPanel-Calendar': '1' }, cache: 'no-store', redirect: 'error',
      signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]),
    })
    if (!response.ok) throw new Error()
    const days = await response.json()
    if (controller.signal.aborted) return
    scheduled = days[today]?.theme
    scheduleFailed = false
    apply()
  } catch {
    if (!controller.signal.aborted) { scheduleFailed = true; describe() }
  }
}

export function themeDay(day: string, displayZone: string) {
  if (today !== day || zone !== displayZone) {
    today = day
    zone = displayZone
    scheduled = undefined
    if (choice.temporary && today > choice.temporary.through) {
      save({ id: choice.id })
      if (settings) cards(settings)
    }
    if (settings) settings.querySelector<HTMLInputElement>('[data-through]')!.min = today
    apply()
  }
  void refreshSchedule()
}

export function mountThemes(root: HTMLElement | null, signal: AbortSignal) {
  if (root) {
    settings = root
    signal.addEventListener('abort', () => { settings = undefined }, { once: true })
    cards(root)
    describe()
  }
  if (root || !request) void discover(Boolean(root))
}
