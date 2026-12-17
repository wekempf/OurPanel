type Interval = { allDay: true, start: string, end: string } | { allDay: false, start: Date, end: Date }

export function eventTime(event: Interval, timeZone: string, locale?: string) {
  if (event.allDay) {
    const start = new Date(event.start)
    const end = new Date(event.end)
    // Date-only values have an exclusive end and must not shift with the viewer.
    end.setUTCDate(end.getUTCDate() - 1)
    const dates = new Intl.DateTimeFormat(locale, { timeZone: 'UTC', dateStyle: 'long' })
    return `All day · ${dates.formatRange(start, end)}`
  }
  const dates = new Intl.DateTimeFormat(locale, { timeZone, dateStyle: 'medium', timeStyle: 'short' })
  return dates.formatRange(event.start, event.end)
}

export function swipeDirection(dx: number, dy: number) {
  if (Math.abs(dx) <= Math.max(65, 2 * Math.abs(dy))) return 'stay'
  return dx < 0 ? 'next' : 'prev'
}

export function dateAfterRollover(selected: string, today: string, nextDay: string) {
  return selected === today ? nextDay : selected
}
