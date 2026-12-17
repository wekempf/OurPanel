import { expect } from '@playwright/test'
import { createBdd } from 'playwright-bdd'

const { When, Then } = createBdd()

When('I choose Blue ink', async ({ page }) => {
  await page.getByRole('button', { name: 'Blue', exact: true }).tap()
})

When('I draw a line across the middle of the board', async ({ page }) => {
  const paper = page.getByLabel('Drawing surface')
  await expect(paper).toBeInViewport({ ratio: 1 })
  const bounds = await paper.boundingBox()
  if (!bounds) throw new Error('Drawing surface is not visible')
  const middle = bounds.y + bounds.height / 2
  await page.mouse.move(bounds.x + bounds.width / 4, middle)
  await page.mouse.down()
  await page.mouse.move(bounds.x + bounds.width * 3 / 4, middle, { steps: 8 })
  await page.mouse.up()
})

When('I flip the pen and erase the middle of the board', async ({ page }) => {
  await page.getByRole('button', { name: 'Eraser' }).tap()
  await page.getByLabel('Drawing surface').tap()
})

When('I undo my last stroke', async ({ page }) => {
  await page.getByRole('button', { name: 'Undo' }).tap()
})

Then(/^the middle of the board (has blue ink|is blank)$/, async ({ page }, state: string) => {
  const paper = page.getByLabel('Drawing surface')
  await expect(paper).toBeInViewport({ ratio: 1 })
  const pixel = await paper.evaluate((canvas: HTMLCanvasElement) => {
    const context = canvas.getContext('2d')!
    const [red, green, blue, alpha] = context.getImageData(canvas.width / 2, canvas.height / 2, 1, 1).data
    return { red, green, blue, alpha }
  })
  if (state === 'is blank') {
    expect(pixel.alpha).toBe(0)
  } else {
    expect(pixel.alpha).toBe(255)
    expect(pixel.blue).toBeGreaterThan(Math.max(pixel.red, pixel.green))
  }
})
