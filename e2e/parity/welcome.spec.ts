// A fresh install (blank data dir: the binary creates vault `notes`) shows the welcome banner on
// the vault home: name, folder, Rename and Add vault, dismissed for good in this browser
// (PRD-044 decision 9, card ui-redesign-onboarding-default-vault). The prototype has no such
// state: app only, not a parity item.
import path from 'node:path'
import { expect, freePort, test } from './parity'

test('welcome banner: a fresh install names its default vault and folder until dismissed', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target', 'parity-welcome')
  const { url, stop } = await startInstance({ bin, out, port: await freePort(), fresh: true })
  try {
    // `/` keeps opening the vault.
    await page.goto(`${url}/`)
    await expect(page).toHaveURL(/\/v\/notes$/)
    const banner = page.getByRole('region', { name: 'Welcome to your vault “notes”' })
    await expect(banner).toBeVisible()
    await expect(banner.getByText(path.resolve(out, 'vaults/notes'), { exact: true })).toBeVisible()
    // The empty-state onboarding stays under it.
    await expect(page.getByTestId('empty-state')).toBeVisible()

    await banner.getByRole('link', { name: 'Rename' }).click()
    await expect(page).toHaveURL(/\/settings\/vault$/)
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('notes')
    await page.goBack()
    await banner.getByRole('link', { name: 'Add vault' }).click()
    await expect(page).toHaveURL(/\/onboarding$/)
    await page.goBack()

    // Keyboard dismiss: Esc inside the region.
    await banner.getByRole('button', { name: 'Dismiss' }).focus()
    await page.keyboard.press('Escape')
    await expect(banner).toHaveCount(0)
    await page.reload()
    await expect(page.getByTestId('empty-state')).toBeVisible()
    await expect(page.getByTestId('welcome-banner')).toHaveCount(0)
  }
  finally {
    await stop()
  }
})
