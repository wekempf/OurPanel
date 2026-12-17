import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { randomUUID } from 'node:crypto'
import { effectiveZone, localDay, zoneChoice } from '../assets/zones.ts'

test('device mode follows a change of time zone', () => {
  const choice = zoneChoice(null)

  const before = effectiveZone(choice, 'America/Chicago')
  const after = effectiveZone(choice, 'Asia/Tokyo')

  deepStrictEqual({ before, after }, { before: 'America/Chicago', after: 'Asia/Tokyo' })
})

test('pinning the current zone keeps it when the device moves', () => {
  const choice = zoneChoice('America/Chicago')

  const before = effectiveZone(choice, 'America/Chicago')
  const after = effectiveZone(choice, 'Asia/Tokyo')

  deepStrictEqual({ before, after }, { before: 'America/Chicago', after: 'America/Chicago' })
})

test('an unrecognized saved zone falls back to device mode', () => {
  const saved = `Invalid/${randomUUID()}`

  const choice = zoneChoice(saved)

  strictEqual(choice.kind, 'device')
})

test('midnight uses the display zone, not UTC or the machine running the tests', () => {
  const before = new Date('2026-03-09T03:59:59Z')
  const midnight = new Date('2026-03-09T04:00:00Z')

  const previous = localDay(before, 'America/New_York')
  const next = localDay(midnight, 'America/New_York')

  deepStrictEqual({ previous, next }, { previous: '2026-03-08', next: '2026-03-09' })
})
