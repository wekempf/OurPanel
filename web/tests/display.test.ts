import { strictEqual } from 'node:assert'
import { test } from 'node:test'
import { effectiveMode, preference, untilNextMinute } from '../assets/display.ts'

test('missing and invalid preferences select automatic mode', () => {
  strictEqual(preference(null), 'automatic')
  strictEqual(preference('dark'), 'automatic')
})

test('automatic mode uses local day from 07:00 until 19:00', () => {
  strictEqual(effectiveMode('automatic', 6), 'night')
  strictEqual(effectiveMode('automatic', 7), 'day')
  strictEqual(effectiveMode('automatic', 18), 'day')
  strictEqual(effectiveMode('automatic', 19), 'night')
})

test('manual choices override the schedule', () => {
  strictEqual(effectiveMode(preference('day'), 23), 'day')
  strictEqual(effectiveMode(preference('night'), 12), 'night')
})

test('the clock resynchronizes to the next minute, not the last wake-up', () => {
  strictEqual(untilNextMinute(new Date(0)), 60_000)
  strictEqual(untilNextMinute(new Date(59_999)), 1)
})
