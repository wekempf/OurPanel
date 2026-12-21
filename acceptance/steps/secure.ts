import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { chromium, expect, type Browser, type Page } from '@playwright/test'
import { createBdd } from 'playwright-bdd'
import { serveSecure } from '../secure.ts'

const { Given, When, Then, After } = createBdd()

async function isolatedBrowser(home: string, trust: boolean) {
  const env = {
    HOME: home, TMPDIR: home, XDG_CONFIG_HOME: join(home, '.config'),
    XDG_DATA_HOME: join(home, '.local/share'), XDG_CACHE_HOME: join(home, '.cache'),
    XDG_RUNTIME_DIR: join(home, 'run'),
  }
  mkdirSync(env.XDG_RUNTIME_DIR, { mode: 0o700 })
  if (trust) {
    const database = join(env.XDG_DATA_HOME, 'pki/nssdb')
    mkdirSync(database, { recursive: true })
    const nss = (...args: string[]) => execFileSync('certutil', ['-d', `sql:${database}`, ...args], {
      env: { ...env, PATH: process.env.PATH },
    })
    nss('-N', '--empty-password')
    nss('-A', '-n', 'OurPanel test', '-t', 'C,,', '-i', join(home, 'ca.pem'))
  }
  return chromium.launch({ env, args: ['--no-proxy-server', '--host-resolver-rules=MAP *.panel.test 127.0.0.1'] })
}

// Each worker runs one scenario at a time. Keep even partially initialized resources for teardown.
let home: string | undefined
let secure: Awaited<ReturnType<typeof serveSecure>> | undefined
let browser: Browser | undefined
let page: Page
let registered: string

Given(/^an isolated browser (trusts|does not trust) the fixture authority$/, async ({}, trust: string) => {
  const port = process.env.FIXTURE_PORT
  if (!port || !/^\d+$/.test(port)) throw new Error('Missing loopback fixture port')
  home = mkdtempSync(join(tmpdir(), 'ourpanel-browser-'))
  execFileSync('cargo', ['run', '--quiet', '--locked', '--offline', '--example', 'fixture', '--', '--certificates', home])
  secure = await serveSecure(home, Number(port), 'panel.test')
  rmSync(join(home, 'server.key'))
  browser = await isolatedBrowser(home, trust === 'trusts')
  page = await browser.newPage()
})

After('@secure', async () => {
  try {
    await browser?.close()
  } finally {
    secure?.close()
    if (home) rmSync(home, { recursive: true, force: true })
    browser = secure = home = undefined
  }
})

Then('the LAN and remote dashboards load directly and the proxy replaces forwarding headers', async () => {
  await page.setExtraHTTPHeaders({
    Forwarded: 'proto=http', 'X-Forwarded-Host': 'wrong.test', 'X-Forwarded-Proto': 'http',
  })
  const paths: Record<string, string> = {}
  for (const [lane, url] of Object.entries(secure!.urls)) {
    await page.goto(url)
    await expect(page.getByRole('heading', { name: 'Today', exact: true })).toBeVisible()
    paths[lane] = await page.evaluate(async () => (await fetch('/fixture/transport')).text())
  }
  expect(paths).toEqual({ lan: 'direct', remote: 'direct', proxy: 'proxied HTTPS' })
})

When('I register a virtual passkey on the secure dashboard', async () => {
  await page.goto(secure!.urls.remote)
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('WebAuthn.enable')
  await cdp.send('WebAuthn.addVirtualAuthenticator', { options: {
    protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true,
    isUserVerified: true, automaticPresenceSimulation: true,
  } })
  registered = await page.evaluate(async () => {
    const credential = await navigator.credentials.create({ publicKey: {
      challenge: crypto.getRandomValues(new Uint8Array(32)), rp: { name: 'OurPanel fixture' },
      user: { id: crypto.getRandomValues(new Uint8Array(32)), name: 'synthetic', displayName: 'Test' },
      pubKeyCredParams: [{ type: 'public-key', alg: -7 }], timeout: 7000,
      authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
    } })
    if (!credential) throw new Error('Virtual registration failed')
    return credential.id
  })
})

Then('the browser can use that passkey without a username', async () => {
  const asserted = await page.evaluate(async () => {
    const credential = await navigator.credentials.get({ publicKey: {
      challenge: crypto.getRandomValues(new Uint8Array(32)), userVerification: 'required', timeout: 7000,
    } })
    return credential?.id
  })
  expect(asserted === registered, 'Expected the registered virtual credential').toBe(true)
})

Then('the browser rejects the dashboard certificate as untrusted', async () => {
  await expect(page.goto(secure!.urls.lan)).rejects.toThrow('net::ERR_CERT_AUTHORITY_INVALID')
})

Then('the browser rejects the certificate for the wrong hostname', async () => {
  const url = new URL(secure!.urls.lan)
  url.hostname = 'wrong.panel.test'
  await expect(page.goto(url.href)).rejects.toThrow('net::ERR_CERT_COMMON_NAME_INVALID')
})
