// Drive the normal installed UI, not a privileged application endpoint.
import { spawn } from 'node:child_process'
import { createHash, X509Certificate } from 'node:crypto'
import { once } from 'node:events'
import { existsSync, readFileSync, symlinkSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { createInterface } from 'node:readline'
import { chromium, type Browser } from 'playwright'

const examples = join(process.env.CARGO_TARGET_DIR || 'target', 'debug/examples')
const themes = join(examples, 'themes')
if (!existsSync(themes)) symlinkSync(join(process.cwd(), 'themes'), themes, 'dir')
const fixture = spawn(join(examples, 'calendar_fixture'), {
  stdio: ['ignore', 'pipe', 'inherit'],
})
const exit = once(fixture, 'exit')
const stop = () => fixture.kill('SIGTERM')
process.once('SIGINT', stop)
process.once('SIGTERM', stop)
let browser: Browser | undefined
try {
  const lines = createInterface({ input: fixture.stdout })
  const [line] = await Promise.race([once(lines, 'line'), exit])
  const match = /^https:\/\/localhost:(\d+) (.+)$/.exec(String(line))
  if (!match) throw new Error('The disposable household did not start')
  const origin = `https://localhost:${match[1]}`
  // Scope Chromium's exception to this run's leaf key, never all HTTPS sites.
  const cert = new X509Certificate(readFileSync(join(dirname(match[2]!), 'cert.pem')))
  const key = cert.publicKey.export({ type: 'spki', format: 'der' })
  const pin = createHash('sha256').update(key).digest('base64')
  const check = process.argv.includes('--check')
  browser = await chromium.launch({
    headless: check, handleSIGINT: false, handleSIGTERM: false,
    args: ['--no-proxy-server', `--ignore-certificate-errors-spki-list=${pin}`],
  })
  const closed = new Promise<void>(resolve => browser!.once('disconnected', () => resolve()))
  const context = await browser.newContext({ viewport: null, serviceWorkers: 'block' })
  await context.route('**/*', route => new URL(route.request().url()).origin === origin ? route.continue() : route.abort())
  const page = await context.newPage()
  page.setDefaultTimeout(15000)
  const session = await context.newCDPSession(page)
  await session.send('WebAuthn.enable')
  await session.send('WebAuthn.addVirtualAuthenticator', { options: {
    protocol: 'ctap2', transport: 'internal', hasResidentKey: true,
    hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true,
  } })
  console.log('Preparing a disposable demo. Please wait before using the window. Never enter real data.')
  await page.goto(origin)
  await page.click('#next')
  await page.click('#next')
  await page.fill('#username', 'demo')
  await page.fill('#display', 'Alex Demo')
  await page.click('#next')
  await page.click('[data-administration]')
  await page.click('#passkey')
  await page.click('#panels summary')
  page.once('dialog', dialog => dialog.accept())
  await page.click('#designate button')
  await page.waitForSelector('#panel-list button')
  await page.click('#connection summary')
  await page.fill('#apple-account', 'demo@example.test')
  await page.fill('#apple-password', 'synthetic-only')
  await page.click('#calendar-login button')
  await page.click('#calendar-choice button.primary')
  await page.getByText(/Selected: Family/).waitFor()
  await page.click('#exit')
  await page.waitForSelector('#admin')
  await page.goto(`${origin}/tasks`)
  const day = await page.evaluate(() => {
    const now = new Date()
    return [-1, 0, 1].map(offset => new Date(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate() + offset)).toISOString().slice(0, 10))
  })
  for (const [title, person, due, repeat] of [
    ['Water the plants', 'Sam', day[0]!, 'weekly'],
    ['Walk Pepper', 'Alex', day[1]!, 'daily'],
    ['Change the air filter', '', day[2]!, 'monthly'],
    ['Pick up library books', 'Sam', '', 'once'],
  ] as const) {
    await page.click('[data-task-new]')
    await page.fill('[name=title]', title)
    await page.fill('[name=assignee]', person)
    await page.fill('[name=due]', due)
    await page.selectOption('[name=repeat]', repeat)
    await page.click('.task-save')
    await page.getByText(title, { exact: true }).waitFor()
  }
  await page.click('nav a[href="/whiteboard"]')
  await page.waitForSelector('canvas[aria-label="Drawing surface"]')
  await page.goto(origin)
  await page.locator('[data-refresh]').waitFor()
  if (check) {
    await page.click('[data-view=timeGridWeek]')
    await page.getByText('Community garden', { exact: true }).first().waitFor({ state: 'attached' })
  }
  console.log('Ready. Use this tab for the demo. Choose Passkey if prompted. Close the window to discard everything.')
  if (!check) await Promise.race([closed, exit])
} finally {
  stop()
  await browser?.close()
  await exit
}
