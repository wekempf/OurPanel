import { strict as assert } from 'node:assert'
import { test } from 'node:test'
import { PhotoOrder } from '../assets/photo-order.ts'

test('an empty collection stays dark in both directions', () => {
  const photos = new PhotoOrder([])

  const shown = [photos.move(0), photos.move(1), photos.move(-1)]

  assert.deepEqual(shown, [undefined, undefined, undefined])
})

test('one remaining photo is stable through swipes', () => {
  const photos = new PhotoOrder(['only'])

  const shown = [photos.move(-1), photos.move(1)]

  assert.deepEqual(shown, ['only', 'only'])
})

test('reversing a swipe retraces the same photos, including across the wrap', () => {
  const photos = new PhotoOrder(['a', 'b', 'c', 'd'], () => 0)

  const directions = [0, 1, -1, -1, -1, -1, -1, 1, 1, 1, 1] as const
  const shown = directions.map(step => photos.move(step))

  assert.deepEqual(shown, ['b', 'c', 'b', 'a', 'd', 'c', 'b', 'c', 'd', 'a', 'b'])
})

test('a full rotation visits every photo exactly once and repeats in order', () => {
  const available = Array.from({ length: 24 }, (_, id) => id)
  const photos = new PhotoOrder(available)

  const first = available.map(() => photos.move(1))
  const second = available.map(() => photos.move(1))

  assert.deepEqual(new Set(first), new Set(available))
  assert.deepEqual(second, first)
})
