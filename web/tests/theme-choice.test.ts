import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { readChoice, selectTheme } from '../assets/theme-choice.ts'

test('a new browser defaults to the built-in theme', () => {
  deepStrictEqual(readChoice(null), { id: 'default' })
})

test('invalid saved theme identifiers cannot become asset paths', () => {
  const choice = readChoice('../outside:../../oops:2027-01-01')

  strictEqual(selectTheme('2027-01-01', choice).id, 'default')
})

test('an existing permanent preference survives the storage format change', () => {
  const choice = readChoice('beach:2026-04-01')

  deepStrictEqual(choice, { id: 'beach' })
})

test('a temporary theme wins through its last display day', () => {
  const choice = readChoice('beach:rain:2026-04-01')

  const active = selectTheme('2026-04-01', choice, 'spring')

  deepStrictEqual(active, { id: 'rain', reason: 'Temporary through 2026-04-01' })
})

test('at midnight the household schedule takes over', () => {
  const choice = readChoice('beach:rain:2026-03-31')

  const active = selectTheme('2026-04-01', choice, 'spring')

  deepStrictEqual(active, { id: 'spring', reason: 'Scheduled for today' })
})

test('an expired Christmas override never becomes the fallback', () => {
  const choice = readChoice('default:christmas:2026-12-25')

  const active = selectTheme('2026-12-26', choice)

  deepStrictEqual(active, { id: 'default', reason: 'Default theme' })
})
