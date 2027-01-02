import { expect, type Page } from '@playwright/test'
import { createBdd } from 'playwright-bdd'

const { Given, When, Then } = createBdd()

Given('it is April 1 at 02:30 UTC in 2026', async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-04-01T02:30:00Z'))
})

async function pinHonolulu(page: Page) {
  await expect(page.getByRole('heading', { name: 'April 2026' })).toBeVisible()
  await page.getByRole('button', { name: /^Time zone:/ }).tap()
  const picker = page.getByRole('region', { name: 'Time zone' })
  await picker.getByRole('searchbox').fill('Honolulu')
  await picker.getByRole('button', { name: /Pacific\/Honolulu/ }).filter({ hasNotText: '(device)' }).tap()
}

When('I pin the time zone to Honolulu', async ({ page }) => pinHonolulu(page))

When('I pin the time zone to Honolulu in another tab', async ({ page }) => {
  const other = await page.context().newPage()
  try {
    await other.clock.setFixedTime(await page.evaluate(() => Date.now()))
    await other.goto(page.url())
    await pinHonolulu(other)
  } finally { await other.close() }
})

Then('the open lesson starts at {string}', async ({ page }, time: string) => {
  const [start, period] = time.split(' ')
  const details = page.locator('[data-details]')
  await expect(details.getByRole('heading', { name: 'Piano lesson' })).toBeVisible()
  await expect(details.locator('[data-when]')).toHaveText(new RegExp(`, ${start}\\s*–.*${period}$`))
})

Then('the clock shows 4:30 PM on March 31 and the calendar shows March 2026', async ({ page }) => {
  const header = page.getByRole('banner')
  await expect(header.getByRole('button', { name: /pinned/ })).toBeVisible()
  await expect(header.getByText('4:30 PM', { exact: true })).toBeVisible()
  await expect(header.getByText('Tuesday, March 31')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'March 2026' })).toBeVisible()
})

When('I tap the date {string}', async ({ page }, date: string) => {
  await page.getByRole('link', { name: date, exact: true }).tap()
})

When('I go back in the browser', async ({ page }) => {
  await page.goBack()
})

Then('the calendar heading is {string}', async ({ page }, date: string) => {
  await expect(page.getByRole('heading', { name: date, exact: true })).toBeVisible()
})

When('I tap a {string} event', async ({ page }, title: string) => {
  await page.getByRole('button', { name: title }).first().tap()
})

Then('its details show {string} and {string}', async ({ page }, location: string, description: string) => {
  const details = page.locator('[data-details]')
  await expect(details.getByText(location, { exact: true })).toBeVisible()
  await expect(details.getByText(description, { exact: true })).toBeVisible()
})

When('I go back from the event details', async ({ page }) => {
  await page.locator('[data-details]').getByRole('button', { name: 'Back' }).tap()
})

Then('the dashboard header and navigation are still in view', async ({ page }) => {
  await expect(page.getByRole('banner')).toBeInViewport({ ratio: 1 })
  await expect(page.getByRole('navigation', { name: 'Main' })).toBeInViewport({ ratio: 1 })
})

Then('the first and last dates in the grid are visible without scrolling', async ({ page }) => {
  const calendar = page.getByRole('region', { name: 'Sample calendar' })
  const dates = calendar.getByRole('link', { name: /^Go to / })

  await expect(dates.first()).toBeInViewport({ ratio: 1 })
  await expect(dates.last()).toBeInViewport({ ratio: 1 })
})

When('I refresh the sample calendar', async ({ page }) => {
  const refresh = page.getByRole('button', { name: 'Refresh sample events' })
  await expect(refresh).not.toHaveAttribute('aria-busy', 'true')
  await refresh.tap()
  await expect(page.getByText(/Samples loaded at/)).toBeVisible()
})

When(/^I select (Month|Week|Day) view$/, async ({ page }, view: string) => {
  await page.getByRole('button', { name: view, exact: true }).tap({ timeout: 3000 })
})

Then(/^I should be (?:back )?in (Month|Week|Day) view$/, async ({ page }, view: string) => {
  await expect(page.locator('[data-details]')).toBeHidden()
  await expect(page.getByRole('button', { name: view, exact: true, pressed: true })).toBeVisible()
})
