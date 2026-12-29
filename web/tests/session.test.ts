import { strict as assert } from 'node:assert'
import { randomBytes } from 'node:crypto'
import { test } from 'node:test'
import { loadToken, mutationHeaders, notificationDue } from '../assets/session.ts'

const base = 'https://panel.test/account'

test('concurrent dashboard mounts share one proof but later reads see rotation', async t => {
  const first = randomBytes(32).toString('base64url')
  const rotated = randomBytes(32).toString('base64url')
  const reads = t.mock.method(globalThis, 'fetch', async () => new Response(rotated))
  reads.mock.mockImplementationOnce(async () => new Response(first))

  const initial = await Promise.all([loadToken(), loadToken()])
  const later = await loadToken()

  assert.deepEqual({ initial, later, reads: reads.mock.callCount() }, { initial: [first, first], later: rotated, reads: 2 })
})

test('a rejected session read does not block the next attempt', async t => {
  const proof = randomBytes(32).toString('base64url')
  const reads = t.mock.method(globalThis, 'fetch', async () => new Response(proof))
  reads.mock.mockImplementationOnce(async () => new Response(null, { status: 403 }))

  await assert.rejects(loadToken())
  const next = await loadToken()

  assert.equal(next, proof)
})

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
