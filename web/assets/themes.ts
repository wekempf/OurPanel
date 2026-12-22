import { readChoice, selectTheme, type Schedule } from './theme-choice.ts'

const key = 'ourpanel.display.theme'
const builtin = { id: 'default', name: 'OurPanel', author: 'Built-in', preview: true }
type Theme = typeof builtin
type Catalog = { themes: Record<string, Theme>, schedule: Schedule, warnings: number }
let catalog: Catalog = { themes: {}, schedule: {}, warnings: 0 }
let choice = readChoice(null)
let today = ''
let selected: string | undefined
let sheet: HTMLLinkElement | undefined
let settings: HTMLElement | undefined
let request: AbortController | undefined
let unavailable = false
let failed = false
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
  const { id, reason } = selectTheme(today, choice, catalog.schedule)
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
  warning.hidden = !unavailable && !catalog.warnings
  warning.textContent = unavailable ? 'Couldn’t refresh themes. Reopen Settings to try again.' :
    'Some theme packages or schedules couldn’t be loaded. Check the installation.'
}

function apply(force = false) {
  const { id } = selectTheme(today, choice, catalog.schedule)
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

function cards(root: HTMLElement) {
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
    card.addEventListener('click', () => {
      recovery = false
      choice = { id: theme.id, date: today }
      try { localStorage.setItem(key, `${theme.id}:${today}`) } catch { /* Session-only preference. */ }
      apply(true)
    })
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
    unavailable = false
    if (settings && openingSettings) cards(settings)
    apply(true)
  } catch {
    if (controller.signal.aborted) return
    unavailable = true
    describe()
  }
}

export function themeDay(day: string) {
  if (today === day) return
  today = day
  apply()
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
