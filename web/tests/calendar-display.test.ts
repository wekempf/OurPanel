import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { dateAfterRollover, eventTime, swipeDirection } from '../assets/calendar-display.ts'

test('a one-day event shows its civil date west of UTC, not the preceding evening', () => {
  const event = { allDay: true, start: '2026-03-08', end: '2026-03-09' } as const

  const label = eventTime(event, 'America/Chicago', 'en-US')

  strictEqual(label, 'All day · March 8, 2026')
})

test('all-day details exclude the checkout date across a daylight saving change', () => {
  const event = { allDay: true, start: '2026-03-07', end: '2026-03-10' } as const

  const label = eventTime(event, 'America/Chicago', 'en-US')

  strictEqual(label.replaceAll(/\s/g, ' '), 'All day · March 7 – 9, 2026')
})

test('timed details use the pinned zone even when it is still the previous year', () => {
  const start = new Date('2026-01-01T00:00Z')
  const end = new Date('2026-01-01T01:00Z')

  const label = eventTime({ allDay: false, start, end }, 'America/Chicago', 'en-US')

  strictEqual(label.replaceAll(/\s/g, ' '), 'Dec 31, 2025, 6:00 – 7:00 PM')
})

test('midnight moves Today to the new month', () => {
  const selected = '2026-03-31'

  const next = dateAfterRollover(selected, '2026-03-31', '2026-04-01')

  strictEqual(next, '2026-04-01')
})

test('changing time zones leaves a browsed date selected', () => {
  const selected = '2026-05-12'

  const next = dateAfterRollover(selected, '2026-03-31', '2026-04-01')

  strictEqual(next, selected)
})

test('opposite horizontal swipes navigate opposite periods', () => {
  const left = swipeDirection(-66, 0)
  const right = swipeDirection(66, 0)

  deepStrictEqual({ left, right }, { left: 'next', right: 'prev' })
})

test('a gesture at the distance threshold does not change the period', () => {
  const direction = swipeDirection(65, 0)

  strictEqual(direction, 'stay')
})

test('diagonal scrolling does not change the period', () => {
  const direction = swipeDirection(-80, 40)

  strictEqual(direction, 'stay')
})
