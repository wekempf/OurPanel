import { effectiveMode, preference, untilNextMinute } from './display.ts'

import { displayZone, setupPicker } from './zone-picker.ts'
import { localDay, localTime } from './zones.ts'
import { mountCalendar } from './calendar.ts'
import { mountWhiteboard } from './whiteboard.ts'
import { cancelConfirmation, openPage } from './pages.ts'
import { mountThemes, themeDay, settingsMode } from './themes.ts'
import { mountIdentity } from './identity.ts'
import { mountWeather } from './weather.ts'
import { mountSleep } from './sleep.ts'
import { mountTasks } from './tasks.ts'

const key = 'ourpanel.display.mode'
let choice = preference(null)
const clock = document.querySelector<HTMLTimeElement>('[data-clock]')!
const date = document.querySelector<HTMLTimeElement>('[data-date]')!
let zone: string
let today: string
const weatherZone = mountWeather()
let updateTasks: ((zone: string, today: string) => void) | undefined
let updateCalendar: ((zone: string, today: string) => void) | undefined
let timer: number

const compactHeader = matchMedia('(width < 35rem), (height < 26rem) and (width < 60rem)')
function displayDate(now: Date) {
  const length = compactHeader.matches ? 'short' : 'long'
  date.textContent = new Intl.DateTimeFormat(undefined, {
    timeZone: zone, weekday: length, month: length, day: 'numeric',
  }).format(now)
}
compactHeader.addEventListener('change', () => displayDate(new Date()))

function refresh() {
  const now = new Date()
  zone = displayZone(now)
  weatherZone?.(zone)
  today = localDay(now, zone)
  const hour = new Intl.DateTimeFormat('en', { timeZone: zone, hourCycle: 'h23', hour: 'numeric' })
  document.documentElement.dataset.mode = effectiveMode(choice, Number(hour.format(now)))
  themeDay(today, zone)
  for (const button of document.querySelectorAll<HTMLElement>('[data-choice]')) {
    button.setAttribute('aria-pressed', String(button.dataset.choice === choice))
  }
  clock.textContent = localTime(now, zone)
  displayDate(now)
  updateCalendar?.(zone, today)
  updateTasks?.(zone, today)
  clock.dateTime = date.dateTime = now.toISOString()
  window.clearTimeout(timer)
  timer = window.setTimeout(refresh, untilNextMinute(now))
}

function restore() {
  try {
    choice = preference(localStorage.getItem(key))
  } catch {
    // Storage can be disabled on a kiosk. Keep the in-memory selection.
  }
  refresh()
}

function changeMode(value: string) {
  choice = preference(value)
  refresh()
  try { localStorage.setItem(key, choice) } catch { /* Session-only preference. */ }
}
window.addEventListener('storage', event => {
  if (event.key === key || event.key === null) restore()
})
setupPicker(refresh)
window.addEventListener('pageshow', restore)
window.addEventListener('focus', refresh)
document.addEventListener('click', event => {
  if (event.target instanceof HTMLDialogElement && event.target.id === 'sleep-display') {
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
if (document.body.hasAttribute('data-installed')) {
  mountIdentity()
  installedSettings()
  mountSleep()
  watchDesignation()
}

// Keep the dashboard mounted beneath Settings, including unsaved ink. The
// direct /settings URL remains available without a previous dashboard.
function installedSettings() {
  const page = document.getElementById('preferences')
  if (!page) return
  const link = document.querySelector<HTMLAnchorElement>('.settings-link')!
  const appearance = page.querySelector<HTMLElement>('.appearance')!
  bindModes(appearance)
  document.addEventListener('click', event => {
    if (event.defaultPrevented || !(event.target instanceof Element) || !link.contains(event.target)) return
    if (event.ctrlKey || event.altKey || event.shiftKey || event.metaKey || event.button !== 0) return
    event.preventDefault()
    const visit = new AbortController()
    settingsMode(true)
    mountThemes(appearance, visit.signal)
    page.addEventListener('pageleave', () => {
      visit.abort()
      settingsMode(false)
    }, { once: true })
    openPage(page, link)
  }, true)
}

function bindModes(appearance: HTMLElement, signal?: AbortSignal) {
  for (const button of appearance.querySelectorAll<HTMLElement>('[data-choice]')) {
    button.setAttribute('aria-pressed', String(button.dataset.choice === choice))
    button.addEventListener('click', () => changeMode(button.dataset.choice!), { signal })
  }
  appearance.hidden = false
}

function watchDesignation() {
  const link = document.querySelector<HTMLAnchorElement>('nav a[href="/whiteboard"]')
  if (!link) return
  const board = document.querySelector<HTMLElement>('[data-panel-board]')
  let pending = false
  async function check() {
    if (pending || document.hidden || link!.hidden) return
    pending = true
    try {
      const response = await fetch('/panel', { cache: 'no-store', mode: 'same-origin', redirect: 'error', signal: AbortSignal.timeout(10000) })
      if (response.ok && await response.json() === false) {
        link!.hidden = true
        if (board) {
          cancelConfirmation(board)
          board.classList.remove('expanded')
          board.hidden = true
          document.querySelector<HTMLElement>('[data-board-revoked]')!.hidden = false
        }
        clearInterval(timer)
      }
    } catch { /* An outage is not a revocation. Preserve pending local edits. */ }
    finally { pending = false }
  }
  let timer = window.setInterval(check, 60000)
  window.addEventListener('pageshow', event => {
    if (event.persisted && !link.hidden) {
      timer = window.setInterval(check, 60000)
      void check()
    }
  })
  window.addEventListener('focus', check)
  document.addEventListener('visibilitychange', check)
  window.addEventListener('pagehide', () => clearInterval(timer))
}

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

document.addEventListener('htmx:beforeRequest', () => {
  historyRequest?.abort()
  error.hidden = true
  loading.hidden = false
  content.setAttribute('aria-busy', 'true')
})
document.addEventListener('htmx:afterRequest', event => {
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

let previous = '/'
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
  const appearance = page.querySelector<HTMLElement>('.appearance')
  if (appearance) {
    appearance.querySelector<HTMLAnchorElement>('[data-back]')!.href = previous
    bindModes(appearance, lifetime.signal)
  } else {
    previous = page.dataset.page === '/whiteboard' ? '/whiteboard' : '/'
  }
  mountThemes(appearance, lifetime.signal)
  const board = page.querySelector<HTMLElement>('.board')
  if (board) {
    mountWhiteboard(board, lifetime.signal)
    // A temporary preview editor must never accept marks on an installed panel.
    if (board.hasAttribute('data-panel-board') && board.querySelector('.temporary')) {
      board.hidden = true
      const status = page.querySelector<HTMLElement>('[data-board-revoked]')!
      status.textContent = 'This build does not include the persistent editor.'
      status.hidden = false
    }
  }
  const tasks = page.querySelector<HTMLElement>('[data-tasks]')
  updateTasks = tasks ? mountTasks(tasks, zone, today, lifetime.signal) : undefined
  const calendar = page.querySelector<HTMLElement>('.calendar')
  updateCalendar = calendar ? mountCalendar(calendar, zone, today, lifetime.signal) : undefined
  return page
}
mountPage()
content.addEventListener('htmx:afterSwap', event => {
  if (event.target === content) mountPage().focus({ preventScroll: true })
})
