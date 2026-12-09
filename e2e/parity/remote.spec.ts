// Remote servers (RS5, PRD-045): a solo local instance adds a team remote from Settings →
// Servers, finds its vaults in the switcher under the server's name, opens one (read-only, as
// the member's grant says), shows the "offline" page once the remote stops, and drops its
// vaults when the server is removed. Two instances of its own (instances.mjs), both on
// loopback: the remote's origin is `http://127.0.0.1:<port>`, the SSH-tunnel case. Not a
// parity item: the prototype has no remote servers (like github.spec.ts).
import path from 'node:path'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

test('remote: add a server, open its vault, see it offline, remove it', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instances: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const target = path.join(__dirname, '../../target')
  // Team: Linus owns Handbook and reads Archive (instances.mjs seed).
  const remote = await startInstance({ bin, out: path.join(target, 'parity-remote-team'), port: await freePort(), team: true })
  let local: { url: string, stop: () => Promise<void> } | undefined
  try {
    local = await startInstance({ bin, out: path.join(target, 'parity-remote-local'), port: await freePort(), only: 'handbook' })
    const content = page.getByTestId('settings-content')
    await page.goto(`${local.url}/settings/servers`)
    // An open instance: the hint to set a PIN (PRD-045 Q5).
    await expect(content.getByTestId('servers-pin-hint')).toBeVisible()

    // Add: a team server asks for the email once it says so; a wrong password is its 401,
    // shown in the form (attempts left), never this app's lock.
    await content.getByRole('button', { name: 'Add server' }).click()
    const dialog = page.getByRole('dialog', { name: 'Add a server' })
    await dialog.getByLabel('Server address').fill(remote.url)
    // A password manager never fills this app's own lock here, nor saves the remote's over it:
    // the secret is a new password, keyed by the remote's origin as the username.
    await expect(dialog.getByLabel('Password or PIN on that server')).toHaveAttribute('autocomplete', 'new-password')
    await expect(dialog.getByTestId('remote-username')).toHaveAttribute('autocomplete', 'username')
    await expect(dialog.getByTestId('remote-username')).toHaveValue(remote.url)
    await dialog.getByLabel('Password or PIN on that server').fill(TEAM_PASSWORD)
    await dialog.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(dialog.getByText('This server signs in with an email and a password.')).toBeVisible()
    await expect(dialog.getByLabel('Email')).toHaveAttribute('autocomplete', 'email')
    await dialog.getByLabel('Email').fill('linus@example.org')
    await dialog.getByLabel('Password or PIN on that server').fill('not the password')
    await dialog.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(dialog.getByText(/^Wrong password or PIN\. \d+ attempts left\.$/)).toBeVisible()
    await expect(page).toHaveURL(/\/settings\/servers$/)
    await dialog.getByLabel('Password or PIN on that server').fill(TEAM_PASSWORD)
    await dialog.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(dialog).toHaveCount(0)
    const row = content.getByTestId('servers').getByRole('row').filter({ hasText: remote.url })
    await expect(row).toContainText('linus@example.org')
    await expect(row).toContainText('online')

    await row.getByRole('button', { name: /^More actions for / }).click()
    await page.getByRole('menuitem', { name: 'Rename…' }).click()
    await page.getByRole('dialog', { name: 'Rename server' }).getByLabel('Name').fill('Dedibox')
    await page.getByRole('dialog', { name: 'Rename server' }).getByRole('button', { name: 'Save' }).click()
    await expect(row).toContainText('Dedibox')

    // The switcher: this computer's vault, then the server's, under its name and status.
    await page.getByRole('button', { name: /^Vault: .*Switch vault$/ }).click()
    const menu = page.getByRole('menu')
    await expect(menu).toContainText('This computer')
    await expect(menu.getByTestId('vault-group')).toHaveText(/Dedibox\s*online/)
    await expect(menu.getByRole('menuitem', { name: 'Handbook' })).toHaveCount(2)
    await menu.getByRole('menuitem', { name: 'Archive' }).click()

    // A `read` grant on the remote opens read-only, like a local one.
    await expect(page).toHaveURL(/\/v\/[^/]+~archive\/n\//)
    await expect(page.getByRole('main').getByRole('heading', { level: 1 }).first()).toBeVisible()
    await expect(page.getByRole('main').getByText('Read-only', { exact: true })).toBeVisible()
    await expect(page.getByTestId('remote-unavailable')).toHaveCount(0)

    // The remote stops: the vault says so, with a retry, never a blank page or the lock page.
    await remote.stop()
    await page.reload()
    const offline = page.getByTestId('remote-unavailable')
    await expect(offline).toContainText('Dedibox is offline')
    await expect(offline.getByRole('button', { name: 'Try again' })).toBeVisible()

    // Removed: its vaults leave the switcher and the last vault falls back to a local one.
    await page.goto(`${local.url}/settings/servers`)
    await row.getByRole('button', { name: /^More actions for / }).click()
    await page.getByRole('menuitem', { name: 'Remove…' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Remove server' }).click()
    await expect(content.getByText('No server yet.')).toBeVisible()
    await expect(page.getByRole('button', { name: 'Vault: Handbook. Switch vault' })).toBeVisible()
    await page.getByRole('button', { name: 'Vault: Handbook. Switch vault' }).click()
    await expect(page.getByRole('menuitem', { name: 'Archive' })).toHaveCount(0)
    await page.keyboard.press('Escape')
    await page.goto(`${local.url}/`)
    await expect(page).toHaveURL(/\/v\/handbook(\/|$)/)
  }
  finally {
    await local?.stop()
    await remote.stop()
  }
})
