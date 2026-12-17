import { effectiveMode, preference, untilNextMinute } from './display.ts'

import { displayZone, setupPicker } from './zone-picker.ts'
import { localDay, localTime } from './zones.ts'
import { mountCalendar } from './calendar.ts'
import { mountWhiteboard } from './whiteboard.ts'

const key = 'ourpanel.display.mode'
const selector = document.querySelector<HTMLSelectElement>('[data-mode-selector]')!
const clock = document.querySelector<HTMLTimeElement>('[data-clock]')!
const date = document.querySelector<HTMLTimeElement>('[data-date]')!
let zone: string
let today: string
let updateCalendar: ((zone: string, today: string) => void) | undefined
let timer: number

function refresh() {
  const now = new Date()
  const choice = preference(selector.value)
  zone = displayZone(now)
  today = localDay(now, zone)
  const hour = new Intl.DateTimeFormat('en', { timeZone: zone, hourCycle: 'h23', hour: 'numeric' })
  document.documentElement.dataset.mode = effectiveMode(choice, Number(hour.format(now)))
  document.querySelector<HTMLElement>('[data-mode-icon]')!.dataset.symbol = choice
  clock.textContent = localTime(now, zone)
  date.textContent = new Intl.DateTimeFormat(undefined, {
    timeZone: zone, weekday: 'long', month: 'long', day: 'numeric',
  }).format(now)
  updateCalendar?.(zone, today)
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
setupPicker(refresh)
window.addEventListener('pageshow', restore)
window.addEventListener('focus', refresh)
document.addEventListener('click', event => {
  if (event.target instanceof HTMLDialogElement) {
    const rect = event.target.getBoundingClientRect()
    if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) {
      event.target.close()
    }
  }
})
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) refresh()
})
restore()
document.querySelector<HTMLElement>('[data-header]')!.hidden = false

const navigation = document.querySelector('nav')!
const content = document.querySelector<HTMLElement>('#content')!
const loading = document.querySelector<HTMLElement>('[data-loading]')!
const error = document.querySelector<HTMLElement>('[data-error]')!

// History misses use a separate HTMX request, not the boosted navigation link.
let historyRequest: XMLHttpRequest | undefined
document.addEventListener('htmx:historyCacheMiss', event => {
  historyRequest?.abort()
  const { xhr } = (event as CustomEvent<{ xhr: XMLHttpRequest }>).detail
  historyRequest = xhr
  xhr.timeout = 10_000
  xhr.addEventListener('loadend', () => {
    if (historyRequest !== xhr) return
    historyRequest = undefined
    if (xhr.status < 200 || xhr.status >= 400) error.hidden = false
  })
})

navigation.addEventListener('htmx:beforeRequest', () => {
  historyRequest?.abort()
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
  const board = page.querySelector<HTMLElement>('.board')
  if (board) mountWhiteboard(board, lifetime.signal)
  const calendar = page.querySelector<HTMLElement>('.calendar')
  updateCalendar = calendar ? mountCalendar(calendar, zone, today, lifetime.signal) : undefined
  return page
}
mountPage()
content.addEventListener('htmx:afterSwap', event => {
  if (event.target === content) mountPage().focus({ preventScroll: true })
})
