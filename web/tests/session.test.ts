import { strict as assert } from 'node:assert'
import { randomBytes } from 'node:crypto'
import { test } from 'node:test'
import { mutationHeaders, notificationDue } from '../assets/session.ts'

const base = 'https://panel.test/account'

test('scripted and HTMX mutations send the current session proofs', () => {
  const csrf = randomBytes(32).toString('base64url')
  const document = randomBytes(32).toString('base64url')

  const headers = mutationHeaders('/admin', 'post', base, { csrf, document })

  assert.deepEqual(headers, { 'X-CSRF-Token': csrf, 'X-Administration-Document': document })
})

test('ordinary reads do not send CSRF proof', () => {
  const csrf = randomBytes(32).toString('base64url')

  assert.deepEqual(mutationHeaders('/account', 'GET', base, { csrf }), {})
})

test('a different host, port or scheme cannot receive session proofs', () => {
  const csrf = randomBytes(32).toString('base64url')

  for (const target of ['//other.test', 'https://panel.test:444', 'http://panel.test']) {
    assert.throws(() => mutationHeaders(target, 'POST', base, { csrf }), /same-origin/)
  }
})

test('the first administrative interaction is immediate and later ones are throttled', () => {
  const first = notificationDue(undefined, 0)
  const following = [14999, 15000].map(now => notificationDue(0, now))

  assert.deepEqual([first, ...following], [true, false, true])
})
