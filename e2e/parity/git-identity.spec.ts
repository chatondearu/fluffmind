// Settings → Account (PRD-053 Q1): set, reload, clear the commit identity. Not a parity item:
// the prototype has no Account section. Its own instance, since it writes a profile.
import path from 'node:path'
import { expect, expectNearBottom, freePort, test } from './parity'

test('git identity: set, reload, clear (card git-attribution-2)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-git-identity')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    await page.goto(`${instance.url}/settings/account`)
    const name = page.getByLabel('Name', { exact: true })
    const email = page.getByLabel('Email', { exact: true })
    const save = page.getByRole('button', { name: 'Save', exact: true })
    const inUse = page.getByTestId('identity-in-use')
    await expect(inUse).toContainText('users.noreply.fluffmind.invalid')
    const pseudonym = await inUse.locator('p').first().textContent()

    await name.fill('Ada')
    await email.fill('nope')
    await save.click()
    await expect(email).toHaveAttribute('aria-invalid', 'true')

    await email.fill('1+ada@users.noreply.github.com')
    await save.click()
    await expect(page.getByRole('status')).toContainText('Commit identity saved.')
    await page.reload()
    await expect(name).toHaveValue('Ada')
    await expect(email).toHaveValue('1+ada@users.noreply.github.com')
    await expect(inUse).toHaveCount(0)

    await name.fill('')
    await email.fill('')
    await save.click()
    await expect(inUse.locator('p').first()).toHaveText(pseudonym!)

    await page.setViewportSize({ width: 375, height: 812 })
    const field = (await email.boundingBox())!
    expect((await save.boundingBox())!.y).toBeGreaterThan(field.y + field.height)
    await expectNearBottom(page.getByRole('navigation', { name: 'Settings sections' }).getByRole('link', { name: 'Appearance' }))
    for (const [width, height] of [[375, 812], [768, 1024], [1440, 900]] as const) {
      await page.setViewportSize({ width, height })
      // Kept in the report, for the design pass.
      await test.info().attach(`account-${width}`, { body: await page.screenshot(), contentType: 'image/png' })
    }
  }
  finally {
    await instance.stop()
  }
})
