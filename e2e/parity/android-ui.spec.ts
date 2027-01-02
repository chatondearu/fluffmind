// The Android app's interface (card android-7, PRD-055 O11): with `/api/session` saying
// `android`, the SPA offers nothing that cannot work on a phone; without it, the same pages
// keep every control. The flag is added to the answer here: only the Android app's server
// sets it (`android/rust`, whose test and emulator smoke check it). Not a parity item. Its own
// instance.
import { writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect, freePort, test } from './parity'

for (const android of [false, true]) {
  test(`phone width, ${android ? 'in the Android app: no control that cannot work there' : 'in a browser: every control stays'} (card android-7)`, async ({ page }) => {
    const bin = process.env.PARITY_APP_BIN
    test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
    test.setTimeout(120_000)
    const { startInstance } = await import('./instances.mjs')
    const out = path.join(__dirname, `../../target/parity-android-ui-${android ? 'on' : 'off'}`)
    const instance = await startInstance({ bin, out, port: await freePort() })
    try {
      const { url } = instance
      writeFileSync(path.join(out, 'vaults/handbook/demo.html'), '<!doctype html><h1>Demo</h1>')
      await expect.poll(async () => (await (await page.request.get(`${url}/api/pages?vault=handbook`)).json()).pages.length).toBe(1)

      // As the phone's server answers: locked, with no `git`.
      await page.route('**/api/session', async (route) => {
        const response = await route.fetch()
        await route.fulfill({ response, json: { ...await response.json(), mode: 'password', ...(android ? { android: true, git: false } : {}) } })
      })
      await page.setViewportSize({ width: 390, height: 844 })
      /** How many of a control only a browser has. */
      const kept = android ? 0 : 1

      // The drawer: Lock and the Git status.
      await page.goto(`${url}/v/handbook/n/index`)
      await page.getByRole('button', { name: 'Open sidebar' }).click()
      const sidebar = page.getByRole('navigation', { name: 'Vault' })
      await expect(sidebar.getByRole('link', { name: 'Settings' })).toBeVisible()
      await expect(sidebar.getByRole('button', { name: 'Lock', exact: true })).toHaveCount(kept)
      await expect(sidebar.getByTestId('snapshot-status')).toHaveCount(kept)

      // The command palette.
      await sidebar.getByRole('button', { name: /Search/ }).click()
      const palette = page.getByRole('dialog', { name: 'Command palette' })
      await palette.getByRole('combobox').fill('>')
      await expect(palette.getByRole('option', { name: /Open settings/ })).toBeVisible()
      await expect(palette.getByRole('option', { name: /Lock now/ })).toHaveCount(kept)
      await expect(palette.getByRole('option', { name: /Snapshot now/ })).toHaveCount(kept)

      // Settings: its sections, then the vault's.
      await page.goto(`${url}/settings/appearance`)
      const sections = page.getByRole('navigation', { name: 'Settings sections' }).getByRole('link')
      await expect(sections).toHaveText(android
        ? ['Appearance', 'Vault', 'Modules', 'Servers', 'About']
        : ['Appearance', 'Vault', 'Agents', 'Security', 'Modules', 'Servers', 'Account'])
      for (const hidden of ['agents', 'security', 'account']) {
        await page.goto(`${url}/settings/${hidden}`)
        await expect(page).toHaveURL(`${url}/settings/${android ? 'appearance' : hidden}`)
      }
      // About (card android-8) is the phone's alone: its build holds the licence list.
      await page.goto(`${url}/settings/about`)
      await expect(page).toHaveURL(`${url}/settings/${android ? 'about' : 'appearance'}`)

      const content = page.getByTestId('settings-content')
      await page.goto(`${url}/settings/vault?vault=handbook`)
      await expect(content.getByRole('button', { name: 'Export', exact: true })).toBeVisible()
      await expect(content.getByRole('link', { name: 'Agents' })).toHaveCount(kept)
      await page.getByRole('tab', { name: 'Synchronisation' }).click()
      await expect(content.getByText('Turn on WebDAV or S3')).toBeVisible()
      await expect(content.getByRole('radiogroup', { name: 'Git snapshots' })).toHaveCount(kept)
      await expect(content.getByRole('button', { name: 'Snapshot now' })).toHaveCount(kept)
      await expect(content.getByRole('heading', { name: 'Overview' })).toHaveCount(kept)

      // Adding a vault: no repository to clone, no snapshots.
      await page.goto(`${url}/onboarding`)
      await expect(page.getByRole('radio', { name: /New empty folder/ })).toHaveCount(1)
      await expect(page.getByRole('radio', { name: /Git remote/ })).toHaveCount(kept)
      await expect(page.getByRole('radiogroup', { name: 'Snapshots' })).toHaveCount(kept)
      await expect(page.getByText(android ? 'A folder on this phone.' : 'A folder on this computer.')).toBeVisible()

      // An HTML page: no public link.
      await page.goto(`${url}/v/handbook/p/demo.html`)
      await expect(page.getByTestId('html-page-frame')).toBeVisible()
      await expect(page.getByTestId('html-page-share')).toHaveCount(kept)
    }
    finally {
      await instance.stop()
    }
  })
}
