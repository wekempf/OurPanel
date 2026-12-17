import { expect } from '@playwright/test'
import { createBdd } from 'playwright-bdd'

const { When, Then } = createBdd()

When('I tap a {string} event', async ({ page }, title: string) => {
  await page.getByRole('button', { name: title }).first().tap()
})

Then('its details show {string} and {string}', async ({ page }, location: string, description: string) => {
  const details = page.getByRole('dialog')
  await expect(details.getByText(location, { exact: true })).toBeVisible()
  await expect(details.getByText(description, { exact: true })).toBeVisible()
})

When('I close the event details', async ({ page }) => {
  await page.getByRole('dialog').getByRole('button', { name: 'Close' }).tap()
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
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(page.getByRole('button', { name: view, exact: true, pressed: true })).toBeVisible()
})
