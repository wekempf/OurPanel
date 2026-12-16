import { effectiveMode, preference, untilNextMinute } from './display.ts'

const key = 'ourpanel.display.mode'
const selector = document.querySelector<HTMLSelectElement>('[data-mode-selector]')!
const clock = document.querySelector<HTMLTimeElement>('[data-clock]')!
const date = document.querySelector<HTMLTimeElement>('[data-date]')!
const clockFormat = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' })
const dateFormat = new Intl.DateTimeFormat(undefined, { weekday: 'long', month: 'long', day: 'numeric' })
let timer: number

function refresh() {
  const now = new Date()
  const choice = preference(selector.value)
  document.documentElement.dataset.mode = effectiveMode(choice, now.getHours())
  document.querySelector<HTMLElement>('[data-mode-icon]')!.dataset.symbol = choice
  clock.textContent = clockFormat.format(now)
  date.textContent = dateFormat.format(now)
  clock.dateTime = date.dateTime = now.toISOString()
  window.clearTimeout(timer)
  timer = window.setTimeout(refresh, untilNextMinute(now))
}

function restore() {
  try {
    selector.value = preference(localStorage.getItem(key))
  } catch {
    // Storage can be disabled on a kiosk. Keep the in-memory selection.
  }
  refresh()
}

selector.addEventListener('change', () => {
  refresh()
  try {
    localStorage.setItem(key, selector.value)
  } catch {
    // The change still applies for this session.
  }
})
window.addEventListener('storage', event => {
  if (event.key === key || event.key === null) restore()
})
window.addEventListener('pageshow', restore)
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) refresh()
})
restore()
document.querySelector<HTMLElement>('[data-header]')!.hidden = false

const navigation = document.querySelector('nav')!
const content = document.querySelector<HTMLElement>('#content')!
const loading = document.querySelector<HTMLElement>('[data-loading]')!
const error = document.querySelector<HTMLElement>('[data-error]')!

navigation.addEventListener('htmx:beforeRequest', () => {
  error.hidden = true
  loading.hidden = false
  content.setAttribute('aria-busy', 'true')
})
navigation.addEventListener('htmx:afterRequest', event => {
  loading.hidden = true
  content.removeAttribute('aria-busy')
  error.hidden = !(event as CustomEvent).detail.failed
})
for (const name of ['htmx:timeout', 'htmx:sendError', 'htmx:swapError']) {
  document.addEventListener(name, () => { error.hidden = false })
}

document.addEventListener('htmx:beforeTransition', event => {
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) event.preventDefault()
})

function mountPage() {
  const page = content.querySelector<HTMLElement>('[data-page]')!
  for (const link of navigation.querySelectorAll('a')) {
    if (link.pathname === page.dataset.page) link.setAttribute('aria-current', 'page')
    else link.removeAttribute('aria-current')
  }
  const lifetime = new AbortController()
  page.addEventListener('htmx:beforeCleanupElement', event => {
    if (event.target === page) lifetime.abort()
  }, { signal: lifetime.signal })
  // Keep page-owned listeners out of the persistent shell after a swap.
  page.addEventListener('focusin', () => { error.hidden = true }, { signal: lifetime.signal })
  return page
}
mountPage()
content.addEventListener('htmx:afterSwap', event => {
  if (event.target === content) mountPage().focus({ preventScroll: true })
})
