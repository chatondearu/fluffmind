// With one vault, the vault menu still offers "Add vault…" to whoever may add one (production
// bug 2026-12-08: a team admin with vault `notes` alone had no way to add a second). The
// prototype and the shared instances always have three vaults, so each test starts its own
// one-vault instance (Handbook alone). Not a parity item.
import path from 'node:path'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

for (const team of [false, true]) {
  test(`one vault (${team ? 'team admin' : 'solo owner'}): the vault menu offers Add vault and Vault settings`, async ({ page }) => {
    const bin = process.env.PARITY_APP_BIN
    test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
    const { startInstance } = await import('./instances.mjs')
    const out = path.join(__dirname, '../../target', `parity-one-vault-${team ? 'team' : 'solo'}`)
    const { url, stop } = await startInstance({ bin, out, port: await freePort(), team, only: 'handbook' })
    try {
      if (team) {
        const res = await page.request.post(`${url}/login`, { data: { email: 'ada@example.org', password: TEAM_PASSWORD } })
        expect(res.ok(), `sign in: ${res.status()}`).toBe(true)
      }
      await page.goto(`${url}/v/handbook/n/index`)
      await page.getByRole('button', { name: /Vault: Handbook/ }).click()
      const menu = page.getByRole('menu', { name: 'Switch vault' })
      await expect(menu.getByRole('menuitem', { name: 'Add vault…' })).toBeVisible()
      await expect(menu.getByRole('menuitem', { name: 'Vault settings' })).toBeVisible()
      // One vault: no list to switch in.
      await expect(menu.getByText('Vaults', { exact: true })).toHaveCount(0)
      await menu.getByRole('menuitem', { name: 'Add vault…' }).click()
      await expect(page).toHaveURL(/\/onboarding$/)
    }
    finally {
      await stop()
    }
  })
}
