import { expect } from '@playwright/test'
import { createBdd } from 'playwright-bdd'

const { Given, When, Then } = createBdd()

Given('it is the last minute of March in UTC', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-03-31T23:59:00Z') })
})

When('I choose Spring as my default but use the built-in theme through today', async ({ page }) => {
  await page.getByRole('link', { name: 'Settings' }).tap()
  await page.getByRole('button', { name: /Spring/ }).tap()
  await page.getByLabel('Temporary theme').selectOption('default')
  await page.getByRole('button', { name: 'Apply temporarily' }).tap()
  await expect(page.getByText('Active: OurPanel · Temporary through 2026-03-31')).toBeVisible()
})

When('I go back from Settings', async ({ page }) => {
  await page.getByRole('link', { name: /Back/ }).tap()
  await expect(page.getByRole('heading', { name: 'Whiteboard', exact: true })).toBeVisible()
})

When('the next day begins', async ({ page }) => {
  await page.clock.fastForward(60_000)
})

Then('the Spring theme appears', async ({ page }) => {
  await expect(page.locator('.scenery')).toHaveCSS('background-image', /linear-gradient/)
})
