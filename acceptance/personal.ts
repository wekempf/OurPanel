import assert from 'node:assert/strict'
import type { Page } from 'playwright'

export async function linkPersonal(page: Page) {
  await page.locator('#link-owner input').check()
  await page.click('#link-family')
  await page.locator('#calendar-state').filter({ hasText: 'Linked.' }).waitFor()
  await Promise.all([page.waitForNavigation(), page.click('#exit')])
  await page.waitForSelector('#admin')
  if (await page.isVisible('#passkey')) await page.click('#passkey')
  await page.click('#my-calendars summary')
  await page.click('#find-calendars')
  await page.getByLabel('Studio', { exact: true }).check()
  assert.equal(await page.locator('#icloud-choices').getByText('Family & friends').count(), 0)
  await page.click('#select-calendars button')
  await page.getByText(/Calendars saved/).waitFor()
}

export async function exercisePersonal(page: Page) {
  await page.click('[data-add-event]')
  await page.selectOption('[name=destination]', { label: 'Studio · iCloud' })
  await page.fill('[name=summary]', 'Private rehearsal')
  await page.click('[data-commit-event]')
  const event = page.getByText('Private rehearsal', { exact: true }).first()
  await event.waitFor()
  await page.click('[data-filter-calendars]')
  const studio = page.getByRole('checkbox', { name: /Studio/ })
  await studio.uncheck()
  await event.waitFor({ state: 'detached' })
  await studio.check()
  await page.keyboard.press('Escape')
  await event.waitFor()
}

export async function checkPrivateBoundary(page: Page) {
  const result = await page.evaluate(async () => {
    const start = new Date().toISOString().slice(0,10)
    const end = new Date(Date.now()+86400000).toISOString().slice(0,10)
    const response = await fetch(`/calendar/window?start=${start}&end=${end}&zone=UTC`, { headers: { 'X-OurPanel-Calendar': '1' } })
    if (!response.ok) throw new Error('Signed-out calendar unavailable')
    return response.json()
  })
  assert.equal(result.member, false)
  assert.equal(JSON.stringify(result).includes('Private rehearsal'), false)
  assert.equal(result.sources.some((s: { name: string }) => s.name.includes('Studio')), false)
}
