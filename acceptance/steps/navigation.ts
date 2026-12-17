import { expect, type Page } from '@playwright/test'
import { createBdd } from 'playwright-bdd'

const { Given, When, Then } = createBdd()
const routes = { Today: '/', Whiteboard: '/whiteboard' }
const initialTimeOrigin = new WeakMap<Page, number>()
const displays = {
  portrait: { width: 1080, height: 1920 },
  landscape: { width: 1920, height: 1080 },
  'compact portrait': { width: 768, height: 1024 },
  'narrow phone': { width: 320, height: 640 },
  'short landscape': { width: 640, height: 320 },
}

function navigation(page: Page) {
  return page.getByRole('navigation', { name: 'Main' })
}

Given(/^I am viewing (Today|Whiteboard) on a (portrait|landscape) display$/, async (
  { page }, start: keyof typeof routes, display: keyof typeof displays,
) => {
  const port = process.env.FIXTURE_PORT
  if (!port || !/^\d+$/.test(port)) throw new Error('Missing loopback fixture port')
  await page.setViewportSize(displays[display])
  await page.goto(`http://127.0.0.1:${port}${routes[start]}`)
  await expect(page.getByRole('heading', { name: start, exact: true })).toBeVisible()
  initialTimeOrigin.set(page, await page.evaluate(() => performance.timeOrigin))
})

When(/^I open (Today|Whiteboard)$/, async ({ page }, destination: string) => {
  await navigation(page).getByRole('link', { name: destination }).tap()
})

Then(/^I should see (Today|Whiteboard)$/, async ({ page }, destination: string) => {
  await expect(page.getByRole('heading', { name: destination, exact: true })).toBeVisible()
})

Then(/^(Today|Whiteboard) should be selected in the navigation$/, async ({ page }, destination: string) => {
  await expect(navigation(page).getByRole('link', { name: destination })).toHaveAttribute('aria-current', 'page')
  await expect(navigation(page).locator('[aria-current="page"]')).toHaveCount(1)
})

When(/^I resize to a (compact portrait|narrow phone|short landscape) display$/, async ({ page }, display: keyof typeof displays) => {
  await page.setViewportSize(displays[display])
})

Then(/^I should still be on (Today|Whiteboard) without a reload$/, async ({ page }, name: string) => {
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
  await expect(navigation(page).getByRole('link', { name })).toHaveAttribute('aria-current', 'page')
  expect(await page.evaluate(() => performance.timeOrigin)).toBe(initialTimeOrigin.get(page))
})

Then('both navigation choices should fit across the screen', async ({ page }) => {
  for (const name of Object.keys(routes)) {
    const link = navigation(page).getByRole('link', { name })
    await link.scrollIntoViewIfNeeded()
    await expect(link).toBeInViewport({ ratio: 1 })
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
})
