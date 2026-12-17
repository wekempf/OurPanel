import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { effectiveMode, preference, untilNextMinute } from '../assets/display.ts'

for (const saved of [null, 'dark']) {
  test(`preference ${JSON.stringify(saved)} falls back to automatic mode`, () => {
    const mode = preference(saved)

    strictEqual(mode, 'automatic')
  })
}

test('automatic mode starts the day at 07:00', () => {
  const before = effectiveMode('automatic', 6)
  const at = effectiveMode('automatic', 7)

  deepStrictEqual({ before, at }, { before: 'night', at: 'day' })
})

test('automatic mode starts the night at 19:00', () => {
  const before = effectiveMode('automatic', 18)
  const at = effectiveMode('automatic', 19)

  deepStrictEqual({ before, at }, { before: 'day', at: 'night' })
})

for (const [choice, hour] of [['day', 23], ['night', 12]] as const) {
  test(`manual ${choice} overrides the schedule at ${hour}:00`, () => {
    const mode = effectiveMode(preference(choice), hour)

    strictEqual(mode, choice)
  })
}

test('the clock resynchronizes to the next minute, not the last wake-up', () => {
  const onMinute = untilNextMinute(new Date(0))
  const justBefore = untilNextMinute(new Date(59_999))

  deepStrictEqual({ onMinute, justBefore }, { onMinute: 60_000, justBefore: 1 })
})
