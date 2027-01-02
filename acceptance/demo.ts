// Drive the normal installed UI, not a privileged application endpoint.
import { linkPersonal, exercisePersonal, checkPrivateBoundary } from './personal.ts'
import { spawn } from 'node:child_process'
import { createHash, X509Certificate } from 'node:crypto'
import { once } from 'node:events'
import { existsSync, readFileSync, symlinkSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { createInterface } from 'node:readline'
import { chromium, type Browser } from 'playwright'
import { remoteCheck } from './remote.ts'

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
  let remotePort = 0
  lines.on('line', value => {
    const remote = /^OurPanel remote listening on https:\/\/127\.0\.0\.1:(\d+)$/.exec(value)
    if (remote) remotePort = Number(remote[1])
  })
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
  const context = await browser.newContext({ viewport: check ? { width: 1280, height: 800 } : null, hasTouch: check, serviceWorkers: 'block' })
  await context.route('**/*', route => new URL(route.request().url()).origin === origin ? route.continue() : route.abort())
  const page = await context.newPage()
  page.setDefaultTimeout(15000)
  const session = await context.newCDPSession(page)
  await session.send('WebAuthn.enable')
  const { authenticatorId } = await session.send('WebAuthn.addVirtualAuthenticator', { options: {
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
  await page.check('#panel-consent')
  await page.click('#designate button')
  await page.waitForSelector('#panel-list button')
  await page.click('#connection summary')
  await page.fill('#apple-account', 'demo@example.test')
  await page.fill('#apple-password', 'synthetic-only')
  await page.click('#calendar-login button')
  await page.click('#calendar-choice button.primary')
  await page.getByText(/Selected: Family/).waitFor()
  if (check) await linkPersonal(page)
  else await page.click('#exit')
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
  if (check) {
    await page.click('[data-task-new]')
    await page.fill('[name=title]', 'Unfinished task')
    await page.getByRole('button', { name: 'Discard new task' }).click()
    await page.getByRole('button', { name: 'Edit Walk Pepper' }).click()
    await page.fill('[name=title]', 'Unsaved edit')
    await page.getByRole('button', { name: 'Delete task' }).click()
    const discard = page.getByRole('dialog', { name: 'Delete task?' })
    await discard.getByRole('button', { name: 'Cancel' }).waitFor()
    await page.keyboard.press('Enter')
    await discard.waitFor({ state: 'hidden' })
    if (await page.inputValue('[name=title]') !== 'Unsaved edit') throw new Error('Cancel lost the draft')
    await page.getByRole('button', { name: 'Revert task changes' }).click()
    await page.getByRole('button', { name: 'Edit Walk Pepper' }).click()
    await page.fill('[name=title]', 'Walk Pepper together')
    await page.click('.task-save')
    await page.getByRole('button', { name: 'Edit Walk Pepper together' }).waitFor()
    await page.selectOption('[data-task-person]', 'Sam')
    await page.getByRole('link', { name: 'Settings' }).click()
    await page.click('[data-manage-photos]')
    await page.getByRole('button', { name: 'Back', exact: true }).click()
    await page.locator('#preferences [data-page-back]').waitFor()
    await page.goBack()
    await page.getByRole('link', { name: 'Settings' }).waitFor()
    if (await page.inputValue('[data-task-person]') !== 'Sam') throw new Error('Back lost the task filter')
  }
  await page.click('nav a[href="/whiteboard"]')
  await page.waitForSelector('canvas[aria-label="Drawing surface"]')
  if (check) {
    // A held tap must not activate Back when the user lifts their finger.
    await page.setViewportSize({ width: 560, height: 320 })
    await page.clock.install()
    await page.reload()
    const moon = page.getByRole('button', { name: 'Sleep', exact: true })
    await moon.waitFor()
    const bounds = await moon.boundingBox()
    if (!bounds) throw new Error('Missing sleep control')
    const touch = { x: bounds.x + bounds.width / 2, y: bounds.y + bounds.height / 2 }
    await session.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [touch] })
    await page.clock.fastForward(700)
    const collection = page.getByRole('region', { name: 'Sleep & photos' })
    await collection.waitFor()
    await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
    await collection.getByRole('button', { name: 'Back' }).tap()
    await moon.tap()
    const wake = page.getByRole('button', { name: 'Wake up' })
    const slide = wake.locator('img')
    await slide.waitFor()
    const first = await slide.getAttribute('src')
    await page.clock.fastForward(1600)
    if (await page.getByText('Tap to wake').isVisible()) throw new Error('Wake prompt stayed on screen')
    for (const [from, to] of [[400, 100], [100, 400]] as const) {
      await session.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: from, y: 160 }] })
      await session.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: to, y: 160 }] })
      await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
      const selector = from > to ? `img:not([src="${first}"])` : `img[src="${first}"]`
      await wake.locator(selector).waitFor()
    }
    await wake.tap()
    await page.clock.fastForward(300_000)
    await wake.waitFor()
    await page.keyboard.press('Escape')
    await moon.waitFor()
    await page.setViewportSize({ width: 1280, height: 800 })
  }
  await page.goto(origin)
  await page.locator('[data-refresh]').waitFor()
  if (check) {
    // Warm the single-day projection before writing from Month.
    const dayLoaded = page.waitForResponse(async response => {
      const url = new URL(response.url())
      if (url.pathname !== '/calendar/window' || !response.ok()) return false
      const start = Date.parse(url.searchParams.get('start') ?? '')
      const end = Date.parse(url.searchParams.get('end') ?? '')
      return end - start === 86400000 && (await response.json()).status === 'fresh'
    })
    await page.click('[data-view=timeGridDay]')
    await dayLoaded
    await page.click('[data-view=dayGridMonth]')
    await page.click('[data-add-event]')
    await page.fill('[name=summary]', 'Dental checkup')
    await page.locator('[name=eventIcon][value="default:dentist"]').check()
    await page.getByRole('tab', { name: 'Day', exact: true }).click()
    await page.selectOption('[name=theme]', 'christmas')
    await page.locator('input[name=icon][value="birthday:cake"]').check()
    await page.getByRole('button', { name: 'Save day' }).click()
    await page.getByText('Day saved. Your event is still a draft.').waitFor()
    if (await page.inputValue('[name=summary]') !== 'Dental checkup') throw new Error('Day save lost the event draft')
    await page.getByRole('button', { name: 'Save event' }).click()
    await page.locator('[data-appointment]').waitFor({ state: 'hidden' })
    await page.reload()
    await page.locator('link[href="/themes/christmas/theme.css"]').waitFor({ state: 'attached' })
    await page.locator('.month-day > [aria-label="Birthday cake"]').waitFor()
    await page.click('[data-view=timeGridDay]')
    await page.locator('[data-kind=timeGridDay] .trip').filter({ hasText: 'Dental checkup' }).first().click()
    await page.locator('[data-event-art] [aria-label="Dentist"]').waitFor()
    await page.keyboard.press('Escape')
    await page.click('[data-view=timeGridWeek]')
    await page.getByText('Community garden', { exact: true }).first().waitFor({ state: 'attached' })
    for (const calendar of ['family', 'icloud']) {
      const title = `Practice · ${calendar}`
      await page.click('[data-add-event]')
      await page.selectOption('[name=destination]', calendar)
      await page.fill('[name=summary]', title)
      await page.selectOption('[name=cadence]', 'WEEKLY')
      await page.locator('[name=eventIcon][value="default:cheer"]').check()
      await page.click('[data-commit-event]')
      const event = page.getByText(title, { exact: true }).first()
      await event.click()
      const cheer = page.locator('[data-event-art] [aria-label="Cheer practice"]')
      await cheer.waitFor()
      await cheer.evaluate(async node => {
        const image = new Image()
        image.src = '/assets/calendar-icons.webp'
        await image.decode()
        if (!getComputedStyle(node).backgroundImage.includes(image.src) || node.textContent) {
          throw new Error('Cheer practice must render from the local artwork without device emoji fonts')
        }
      })
      await page.click('[data-series]')
      await page.click('[data-delete-event]')
      const confirmation = page.getByRole('dialog', { name: 'Delete entire series?' })
      await confirmation.getByText(title, { exact: true }).waitFor()
      await confirmation.getByRole('button', { name: 'Delete entire series' }).click()
      await event.waitFor({ state: 'hidden' })
    }
    await exercisePersonal(page)
    // Signing out leaves a designated panel able to edit the Family calendar.
    await page.goto(`${origin}/account`)
    await Promise.all([page.waitForNavigation(), page.click('#logout')])
    await page.locator('#passkey').waitFor()
    await checkPrivateBoundary(page)
    await page.goto(origin)
    await page.getByText('Dental checkup', { exact: true }).first().click()
    await page.click('[data-alter]')
    await page.fill('[name=summary]', 'Updated appointment')
    await page.click('[data-commit-event]')
    const updated = page.getByText('Updated appointment', { exact: true }).first()
    await updated.waitFor()
    if (!remotePort) throw new Error('Missing loopback remote listener')
    await remoteCheck(page, session, authenticatorId, origin, remotePort, pin)
    await context.clearCookies()
    await page.goto(origin)
    await updated.click()
    if (await page.isVisible('[data-alter]')) throw new Error('Ordinary guest can edit the Family calendar')
  }
  console.log('Ready. Use this tab for the demo. Choose Passkey if prompted. Close the window to discard everything.')
  if (!check) await Promise.race([closed, exit])
} finally {
  stop()
  await browser?.close()
  await exit
}
