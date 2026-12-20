import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { readChoice, selectTheme } from '../assets/theme-choice.ts'

test('a new browser prefers the built-in theme without a manual override', () => {
  const choice = readChoice(null)

  deepStrictEqual(choice, { id: 'default', date: '' })
})

test('invalid saved theme identifiers cannot become asset paths', () => {
  const choice = readChoice('../outside:2026-04-01')

  strictEqual(choice.id, 'default')
})

test('a manual choice wins even on a scheduled day', () => {
  const choice = readChoice('beach:2026-04-01')
  const schedule = { '04': 'rain', '04-01': 'spring' }

  const active = selectTheme('2026-04-01', choice, schedule)

  deepStrictEqual(active, { id: 'beach', reason: 'Chosen today' })
})

test('at midnight a scheduled day overrides the month and yesterday’s manual choice', () => {
  const choice = readChoice('beach:2026-03-31')
  const schedule = { '04': 'rain', '04-01': 'spring' }

  const active = selectTheme('2026-04-01', choice, schedule)

  deepStrictEqual(active, { id: 'spring', reason: 'Scheduled for today' })
})

test('the monthly theme returns after a special day', () => {
  const schedule = { '04': 'rain', '04-01': 'spring' }

  const active = selectTheme('2026-04-02', readChoice(null), schedule)

  deepStrictEqual(active, { id: 'rain', reason: 'Scheduled this month' })
})

test('a manual choice remains the preference after the scheduled month ends', () => {
  const choice = readChoice('beach:2026-04-01')

  const active = selectTheme('2027-01-01', choice, { '04': 'rain' })

  deepStrictEqual(active, { id: 'beach', reason: 'Preferred theme' })
})
