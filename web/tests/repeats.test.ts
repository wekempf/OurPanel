import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { decodeRepeat, encodeRepeat } from '../assets/repeats.ts'

test('three practices every other week share one rule with an inclusive end', () => {
  const pattern = decodeRepeat('', '2027-01-04')

  const rule = encodeRepeat({ ...pattern, frequency: 'WEEKLY', interval: '2', days: ['MO','WE','FR'], ends: 'UNTIL', until: '2027-03-01' })

  strictEqual(rule, 'RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE,FR;UNTIL=20270301')
})

test('loading a weekly rule restores all selected days', () => {
  const pattern = decodeRepeat('RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=8', '2027-01-04')

  deepStrictEqual([pattern.days, pattern.ends, pattern.times], [['MO','WE','FR'], 'COUNT', '8'])
})

test('editing artwork does not simplify an advanced rule or lose exceptions', () => {
  const custom = 'RRULE:FREQ=MONTHLY;BYDAY=-1TU\nEXDATE:20270126\nRDATE:20270127'

  const pattern = decodeRepeat(custom, '2026-05-26')

  strictEqual(encodeRepeat(pattern), custom)
})
