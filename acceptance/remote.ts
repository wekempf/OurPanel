import { strict as assert } from 'node:assert'
import { chromium, type Page, type CDPSession } from 'playwright'

// The loopback fixture serves both listeners with one origin. Map only the
// second browser's socket to remote, preserving the real Host, Origin and RP.
export async function remoteCheck(panel: Page, session: CDPSession, authenticatorId: string, origin: string, port: number, pin: string) {
  const browser = await chromium.launch({ args: [
    '--no-proxy-server', `--ignore-certificate-errors-spki-list=${pin}`,
    `--host-resolver-rules=MAP ${new URL(origin).host} 127.0.0.1:${port}`,
  ] })
  try {
    const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, serviceWorkers: 'block' })
    await context.route('**/*', route => new URL(route.request().url()).origin === origin ? route.continue() : route.abort())
    const phone = await context.newPage()
    phone.setDefaultTimeout(12000)
    const client = await context.newCDPSession(phone)
    await client.send('WebAuthn.enable')
    const reader = await client.send('WebAuthn.addVirtualAuthenticator', { options: {
      protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true,
      isUserVerified: true, automaticPresenceSimulation: true,
    } })
    // Only the ephemeral demo's virtual credential, never a real browser profile.
    const { credentials } = await session.send('WebAuthn.getCredentials', { authenticatorId })
    await client.send('WebAuthn.addCredential', { authenticatorId: reader.authenticatorId, credential: credentials[0]! })
    const status = (path: string) => phone.evaluate(async path => (await fetch(path, { redirect: 'manual' })).status, path)
    // Recovery must work even if the account module never runs.
    await phone.route('**/assets/account.js', route => route.abort(), { times: 1 })
    await phone.goto(origin)
    assert.equal(phone.url(), `${origin}/account`)
    await phone.getByRole('link', { name: 'Reload account' }).tap()
    await phone.locator('#passkey').waitFor()
    assert(await phone.locator('#account-retry').isHidden())
    for (const path of ['/album', '/tasks/data', '/calendar/events', '/calendar/window', '/weather', '/themes']) {
      assert.equal(await status(path), 401, path)
    }
    await phone.click('#passkey')
    await phone.locator('#logout').waitFor()
    assert(!await phone.isVisible('#admin'))
    await phone.locator('#remote-admin').waitFor()
    for (const path of ['/setup', '/panel', '/whiteboard', '/account/administration']) {
      assert.equal(await status(path), 404, path)
    }
    const blocked = await phone.goto(`${origin}/enroll`)
    assert.equal(blocked?.status(), 404)
    await phone.getByRole('heading', { name: 'Home connection required' }).waitFor()
    assert.equal(await phone.locator('script, form').count(), 0)
    await phone.goto(`${origin}/settings`)
    await phone.click('[data-manage-photos]')
    await phone.locator('[data-upload]').waitFor()
    const photo = await phone.evaluate(() => {
      const canvas = document.createElement('canvas')
      canvas.width = 2100; canvas.height = 1200
      const ctx = canvas.getContext('2d')!
      ctx.fillStyle = '#275744'; ctx.fillRect(0, 0, 2100, 1200)
      return canvas.toDataURL().split(',')[1]!
    })
    await phone.setInputFiles('[data-files]', ['one.png', 'two.png'].map(name => ({ name, mimeType: 'image/png', buffer: Buffer.from(photo, 'base64') })))
    // Two sequential uploads each have a 30-second deadline, plus resizing.
    await phone.getByText('Added 2 of 2.').waitFor({ timeout: 65_000 })
    await phone.waitForFunction(() => {
      const photos = document.querySelectorAll<HTMLImageElement>('[data-photo] img')
      return photos.length >= 24 && [...photos].every(image => image.complete && image.naturalWidth > 0)
    })
    const cards = phone.locator('[data-shared] > div')
    await cards.nth(1).locator('img[src]').waitFor()
    const ids = () => panel.evaluate(async () => (await (await fetch('/album')).json()).photos.length)
    assert.equal(await ids(), 2)
    await cards.first().getByText('Delete', { exact: true }).click()
    await phone.getByText('Deleted (1)').waitFor()
    assert.equal(await ids(), 1)
    await phone.click('[data-removed]')
    await cards.first().getByText('Delete permanently').click()
    const purge = phone.getByRole('dialog', { name: 'Delete photo permanently?' })
    await purge.getByRole('img', { name: 'Household photo' }).waitFor()
    await phone.touchscreen.tap(30, 60)
    await purge.waitFor({ state: 'hidden' })
    await cards.first().getByText('Restore').click()
    await phone.getByText('Collection updated.').waitFor()
    assert.equal(await ids(), 2)
    await phone.keyboard.press('Escape')
    await phone.goto(origin)
    await phone.locator('[data-add-event]').waitFor()
    assert.equal(await status('/tasks/data'), 200)
    assert(!await phone.isVisible('[data-administration]'))
    assert(!await phone.isVisible('a[href="/whiteboard"]'))
  } finally { await browser.close() }
}
