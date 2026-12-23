import { Calendar, type EventSourceFuncInfo } from 'fullcalendar'
import { dateAfterRollover, eventTime, swipeDirection } from './calendar-display.ts'
import month from 'fullcalendar/daygrid'
import timeGrid from 'fullcalendar/timegrid'
import monarch from 'fullcalendar/themes/monarch'
import { localDay, localTime } from './zones.ts'

const preference = 'ourpanel.calendar.view'
const returnKey = 'ourpanel.calendar.return'
let returnPosition: string | null = null

// Keep only the view and civil date in this tab, even if Whiteboard is reloaded.
function takeReturnPosition() {
  let position = returnPosition
  returnPosition = null
  try {
    position ??= sessionStorage.getItem(returnKey)
    sessionStorage.removeItem(returnKey)
  } catch { /* In-memory position still works for page swaps. */ }
  return position?.split(':') ?? []
}

function enableSwipe(grid: HTMLElement, calendar: Calendar, signal: AbortSignal) {
  let start: Touch | undefined
  grid.addEventListener('touchstart', event => {
    const scrollsHorizontally = grid.clientWidth > grid.parentElement!.clientWidth
    start = !scrollsHorizontally && event.touches.length === 1 ? event.touches[0] : undefined
  }, { signal, passive: true })
  grid.addEventListener('touchcancel', () => { start = undefined }, { signal })
  grid.addEventListener('touchend', event => {
    if (!start) return
    const dx = event.changedTouches[0].clientX - start.clientX
    const dy = event.changedTouches[0].clientY - start.clientY
    start = undefined
    const direction = swipeDirection(dx, dy)
    if (direction !== 'stay') calendar[direction]()
  }, { signal, passive: true })
}

import { loadToken } from './session.ts'

export function mountCalendar(root: HTMLElement, zone: string, today: string, signal: AbortSignal) {
  const grid = root.querySelector<HTMLElement>('[data-grid]')!
  const title = root.querySelector<HTMLElement>('[data-period]')!
  const details = root.querySelector<HTMLDialogElement>('[data-details]')!
  const expand = root.querySelector<HTMLButtonElement>('[data-expand]')!
  const refresh = root.querySelector<HTMLButtonElement>('[data-refresh]')!
  const status = root.querySelector<HTMLElement>('#sample-status')!
  const views = [...root.querySelectorAll<HTMLButtonElement>('[data-view]')]
  let view = 'dayGridMonth'
  try {
    const saved = localStorage.getItem(preference)
    if (saved && views.some(button => button.dataset.view === saved)) view = saved
  } catch { /* Storage is optional. */ }

  const [returnView, returnDate] = takeReturnPosition()
  let initialDate = today
  if (returnView && views.some(button => button.dataset.view === returnView)) {
    view = returnView
    const date = new Date(returnDate)
    if (Number.isFinite(date.getTime()) && date.toISOString().slice(0, 10) === returnDate) {
      initialDate = returnDate
    }
  }

  let hideStatus: number | undefined
  let pending: AbortController | undefined
  let lastSuccess: Date | undefined
  const live = root.hasAttribute('data-live')
  const label = root.querySelector<HTMLElement>('.sample-label')!
  let timer: number | undefined
  let revision: number | undefined
  let manual = false
  function poll(delay: number) {
    window.clearTimeout(timer)
    timer = window.setTimeout(() => {
      if (!pending && !document.hidden) calendar.refetchEvents()
      else poll(15000)
    }, delay)
  }
  function feedback() {
    window.clearTimeout(hideStatus)
    const failed = refresh.hasAttribute('data-failed')
    const when = lastSuccess ? `Samples loaded at ${localTime(lastSuccess, zone)}` : ''
    status.textContent = live ? label.textContent : failed ? `Couldn’t load samples. ${when}` : when
    status.hidden = !status.textContent
    hideStatus = window.setTimeout(() => { status.hidden = true }, 4000)
  }
  async function load(range: EventSourceFuncInfo) {
    window.clearTimeout(timer)
    pending?.abort()
    const request = new AbortController()
    pending = request
    const params = new URLSearchParams({ start: range.startStr.slice(0, 10), end: range.endStr.slice(0, 10), zone })
    refresh.setAttribute('aria-busy', 'true')
    try {
      if (live) {
        const headers: Record<string, string> = { 'X-OurPanel-Calendar': '1' }
        if (manual) headers['X-CSRF-Token'] = await loadToken()
        const response = await fetch(`/calendar/${manual ? 'refresh' : 'events'}?${params}`, {
          headers, method: manual ? 'POST' : 'GET', cache: 'no-store', mode: 'same-origin', redirect: 'error',
          signal: AbortSignal.any([request.signal, AbortSignal.timeout(10000)]),
        })
        if (!response.ok) throw new Error('Calendar unavailable')
        const result = await response.json()
        if (request.signal.aborted) return []
        if (revision !== result.revision) details.close()
        revision = result.revision
        const labels: Record<string, string> = {
          unconnected: 'No calendar connected', loading: 'Loading events…', fresh: '', stale: 'Out of date',
          incomplete: 'Incomplete update', failed: 'Update failed', authentication: 'Check calendar account',
        }
        lastSuccess = result.successful == null ? undefined : new Date(result.successful * 1000)
        const stamp = lastSuccess?.toLocaleString(undefined, { timeZone: zone, month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })
        const message = result.pending ? 'Refreshing…' : labels[result.status]
        label.textContent = [message, stamp && `Synced ${stamp}`].filter(Boolean).join(' · ')
        refresh.hidden = result.status === 'unconnected'
        refresh.toggleAttribute('data-failed', ['failed', 'authentication', 'incomplete', 'stale'].includes(result.status))
        refresh.setAttribute('aria-label', `Refresh calendar. ${label.textContent}`)
        refresh.toggleAttribute('data-pending', result.pending)
        if (manual) feedback()
        poll(result.pending ? 1500 : 30000)
        return result.events
      }
      const response = await fetch(`/calendar/samples?${params}`, {
        signal: AbortSignal.any([request.signal, AbortSignal.timeout(10000)]),
      })
      if (!response.ok) throw new Error('Sample request failed')
      const events = await response.json()
      if (request.signal.aborted) return []
      lastSuccess = new Date()
      refresh.removeAttribute('data-failed')
      refresh.setAttribute('aria-label', 'Refresh sample events')
      if (manual) feedback()
      return events
    } catch {
      if (request.signal.aborted) return []
      refresh.dataset.failed = ''
      if (live) {
        label.textContent = 'Calendar unavailable. Retry refresh.'
        refresh.removeAttribute('data-pending')
        refresh.setAttribute('aria-label', label.textContent)
        poll(15000)
        throw new Error('Calendar unavailable')
      }
      refresh.setAttribute('aria-label', 'Sample events unavailable. Retry refresh')
      feedback()
      throw new Error('Sample events unavailable')
    } finally {
      if (pending === request) {
        pending = undefined
        manual = false
        if (!refresh.hasAttribute('data-pending')) refresh.removeAttribute('aria-busy')
      }
    }
  }

  const calendar = new Calendar(grid, {
    plugins: [monarch, month, timeGrid], initialView: view, initialDate, timeZone: zone,
    headerToolbar: false, height: '100%', events: load, lazyFetching: false,
    navLinks: true, navLinkDayClick: 'timeGridDay', navLinkClass: 'date-link',
    eventInteractive: true, moreLinkClass: 'more-events',
    eventInnerClass: 'entry-content', eventTimeClass: 'event-time',
    eventTitleClass: ({ event }) => event.extendedProps.recurrence ? 'event-title recurring' : 'event-title',
    eventClass: ({ event }) => event.allDay ? 'calendar-entry trip' : 'calendar-entry',
    moreLinkClick: 'timeGridDay', fixedWeekCount: false, dayMaxEvents: true, eventMinHeight: 44,
    slotEventOverlap: false, nowIndicator: true, eventDisplay: 'block',
    dayCellClass: info => info.isToday ? 'month-day current-day' : 'month-day',
    datesSet({ view }) {
      grid.dataset.kind = view.type
      title.textContent = view.title
      for (const button of views) button.setAttribute('aria-pressed', String(button.dataset.view === view.type))
    },
    eventClick({ event, el }) {
      details.querySelector('h2')!.textContent = event.title
      const interval = event.allDay
        ? { allDay: true, start: event.startStr, end: event.endStr } as const
        : { allDay: false, start: event.start!, end: event.end! } as const
      details.querySelector('[data-when]')!.textContent = eventTime(interval, zone)
      const recurrence = details.querySelector<HTMLElement>('[data-recurrence]')!
      recurrence.textContent = event.extendedProps.recurrence ?? ''
      recurrence.hidden = !recurrence.textContent
      details.querySelector('[data-location]')!.textContent = event.extendedProps.location
      details.querySelector('[data-description]')!.textContent = event.extendedProps.description
      details.addEventListener('close', () => {
        if (signal.aborted) return
        const target = el.isConnected ? el : views.find(button => button.ariaPressed === 'true')
        target?.focus({ preventScroll: true })
      }, { once: true, signal })
      details.showModal()
    },
  })
  calendar.render()
  enableSwipe(grid, calendar, signal)
  for (const button of views) button.addEventListener('click', () => {
    const selected = button.dataset.view!
    calendar.changeView(selected)
    try { localStorage.setItem(preference, selected) } catch { /* Session only. */ }
  }, { signal })
  root.querySelector('[data-prev]')!.addEventListener('click', () => calendar.prev(), { signal })
  root.querySelector('[data-next]')!.addEventListener('click', () => calendar.next(), { signal })
  root.querySelector('[data-today]')!.addEventListener('click', () => calendar.gotoDate(today), { signal })
  refresh.addEventListener('click', () => {
    if (!pending) {
      manual = true
      calendar.refetchEvents()
    }
  }, { signal })
  refresh.addEventListener('focus', () => {
    if (refresh.matches(':focus-visible')) feedback()
  }, { signal })
  let previousScroll = 0
  const viewport = root.querySelector<HTMLElement>('.calendar-window')!
  function resize(expanded: boolean) {
    if (expanded) previousScroll = viewport.scrollTop
    root.classList.toggle('expanded', expanded)
    if (!expanded) viewport.scrollTop = previousScroll
    expand.setAttribute('aria-pressed', String(expanded))
    expand.setAttribute('aria-label', expanded ? 'Restore calendar' : 'Expand calendar')
    expand.focus({ preventScroll: true })
  }
  expand.addEventListener('click', () => resize(!root.classList.contains('expanded')), { signal })
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && !details.open && root.classList.contains('expanded')) resize(false)
  }, { signal })
  signal.addEventListener('abort', () => {
    pending?.abort()
    window.clearTimeout(timer)
    window.clearTimeout(hideStatus)
    const selected = localDay(calendar.getDate(), zone)
    returnPosition = `${calendar.view.type}:${selected === today ? '' : selected}`
    try { sessionStorage.setItem(returnKey, returnPosition) } catch { /* Storage is optional. */ }
    calendar.destroy()
  }, { once: true })
  return (nextZone: string, nextDay: string) => {
    if (zone === nextZone && today === nextDay) return
    const selected = localDay(calendar.getDate(), zone)
    const destination = dateAfterRollover(selected, today, nextDay)
    const changed = zone !== nextZone
    zone = nextZone
    today = nextDay
    calendar.batchRendering(() => {
      if (changed) calendar.setOption('timeZone', zone)
      calendar.gotoDate(destination)
      calendar.refetchEvents()
    })
  }
}
