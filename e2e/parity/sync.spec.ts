// Settings → Vault → Synchronisation against a real WebDAV server (card sync-4, PRD-050 § UI
// sketch): an owner adds a WebDAV target, tests it, runs Sync now, and a conflict made on both
// sides shows in the list and opens both notes. The prototype has no sync tab: app only, not a
// parity item. Needs the CI WebDAV container (`FLUFFMIND_TEST_WEBDAV_URL`, job `parity-ui`); the
// full two-device run is sync-6.
import path from 'node:path'
import { expect, freePort, test } from './parity'

const DAV = process.env.FLUFFMIND_TEST_WEBDAV_URL
const USER = process.env.FLUFFMIND_TEST_WEBDAV_USER ?? ''
const PASSWORD = process.env.FLUFFMIND_TEST_WEBDAV_PASSWORD ?? ''

test('sync targets: add a WebDAV target, test it, Sync now, a conflict listed and opened', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin || !DAV, 'starts its own instance: app target with PARITY_APP_BIN and FLUFFMIND_TEST_WEBDAV_URL')
  test.setTimeout(90_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target', 'parity-sync')
  const { url, stop } = await startInstance({ bin, out, port: await freePort(), fresh: true })
  const folder = `parity-sync-${Date.now()}`
  const remote = `${DAV!.replace(/\/?$/, '/')}${folder}/ideas.md`
  const auth = `Basic ${Buffer.from(`${USER}:${PASSWORD}`).toString('base64')}`
  try {
    for (const uri of ['/api/admin/modules/webdav', '/api/vaults/notes/modules/webdav'])
      expect((await page.request.put(`${url}${uri}`, { data: { enabled: true } })).status()).toBe(200)
    expect((await page.request.put(`${url}/api/notes/ideas?vault=notes`, { data: { content: '# Ideas\n\nFirst.\n' } })).ok()).toBe(true)

    await page.goto(`${url}/settings/vault?tab=sync`)
    await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible()
    await page.getByRole('button', { name: 'Add a target' }).click()
    const form = page.getByTestId('sync-add')
    await form.getByLabel('Name', { exact: true }).fill('nas')
    await form.getByLabel('WebDAV address (required)').fill(DAV!)
    await form.getByLabel('Folder', { exact: true }).fill(folder)
    await form.getByLabel('User name (required)').fill(USER)
    // Nothing is saved until the connection test passes (PRD-050 § UI sketch).
    await form.getByLabel('Password (required)').fill(`${PASSWORD}-wrong`)
    await form.getByRole('button', { name: 'Test and add' }).click()
    await expect(form.getByRole('status')).toContainText('Connection failed')
    await expect(form.getByRole('button', { name: 'Add anyway' })).toBeVisible()
    expect((await (await page.request.get(`${url}/api/vaults/notes/sync/targets`)).json()).targets).toEqual([])
    await form.getByLabel('Password (required)').fill(PASSWORD)
    await form.getByRole('button', { name: 'Test connection' }).click()
    await expect(form.getByRole('status')).toHaveText('The connection works.')
    await form.getByRole('button', { name: 'Test and add' }).click()
    await expect(page.getByText('WebDAV — nas added.')).toBeVisible()

    // A secret is never shown back: the form says "(set)".
    const section = page.locator('details[data-target="nas"]')
    await expect(section.locator('[data-secret-state]')).toHaveText('(set)')
    await expect(section.locator('input[type="password"]')).toHaveCount(0)

    const row = page.locator('.sync-row[data-target="nas"]')
    // A new target runs at once (its schedule starts due): wait for that run, then sync with a
    // call that answers when its run ends, so no run is left going when both sides edit below.
    const targets = `${url}/api/vaults/notes/sync/targets`
    await expect.poll(async () => (await (await page.request.get(targets)).json()).targets[0]?.status?.status, { timeout: 30_000 }).not.toBe('never')
    expect((await page.request.post(`${targets}/nas/run`, { data: {} })).ok()).toBe(true)
    await expect(row.getByTestId('sync-row-status')).toContainText('Up to date')
    await expect.poll(async () => (await fetch(remote, { headers: { authorization: auth } })).status).toBe(200)

    // Both sides change the note: the next run keeps ours and saves theirs as a copy.
    expect((await fetch(remote, { method: 'PUT', headers: { authorization: auth }, body: '# Ideas\n\nRemote edit.\n' })).ok).toBe(true)
    expect((await page.request.put(`${url}/api/notes/ideas?vault=notes`, { data: { content: '# Ideas\n\nLocal edit.\n' } })).ok()).toBe(true)
    // Sync now runs at most once per 10 s per target.
    await expect(async () => {
      await page.getByRole('button', { name: 'Sync nas now' }).click()
      await expect(row.getByTestId('sync-row-status')).toContainText('1 conflict', { timeout: 3_000 })
    }).toPass({ timeout: 30_000 })

    const conflicts = section.getByTestId('sync-conflicts')
    await expect(conflicts.getByRole('link', { name: 'ideas.md', exact: true })).toBeVisible()

    // For the maintainer's look (not baselines): the tab at 1440 and 375, in the CI report.
    const viewport = page.viewportSize()
    for (const width of [1440, 375]) {
      await page.setViewportSize({ width, height: 900 })
      const file = test.info().outputPath(`sync-tab-${width}.png`)
      await page.screenshot({ path: file, fullPage: true })
      await test.info().attach(`sync-tab-${width}`, { path: file, contentType: 'image/png' })
    }
    if (viewport) await page.setViewportSize(viewport)
    const copy = conflicts.getByRole('link', { name: /^ideas\.conflict-nas-\d{8}-\d{6}\.md$/ })
    await copy.click()
    await expect(page).toHaveURL(/\/v\/notes\/n\/ideas\.conflict-nas-\d{8}-\d{6}$/)
    await expect(page.getByText('Remote edit.')).toBeVisible()
    await page.goBack()
    await page.locator('details[data-target="nas"]').getByTestId('sync-conflicts').getByRole('link', { name: 'ideas.md', exact: true }).click()
    await expect(page).toHaveURL(/\/v\/notes\/n\/ideas$/)
    await expect(page.getByText('Local edit.')).toBeVisible()

    // The sidebar's status sums it up and links to the tab.
    await expect(page.getByTestId('snapshot-status')).toContainText('1 conflict')
  }
  finally {
    await stop()
  }
})

// Card sync-5: an encrypted target. The vault's key is created in the form, shown once, and
// "Test and add" waits for "I saved this key"; the remote then holds `.age` ciphertext only.
test('sync targets: an encrypted WebDAV target stores .age ciphertext with the vault key', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin || !DAV, 'starts its own instance: app target with PARITY_APP_BIN and FLUFFMIND_TEST_WEBDAV_URL')
  test.setTimeout(90_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target', 'parity-sync-age')
  const { url, stop } = await startInstance({ bin, out, port: await freePort(), fresh: true })
  const folder = `parity-sync-age-${Date.now()}`
  const base = `${DAV!.replace(/\/?$/, '/')}${folder}/`
  const auth = `Basic ${Buffer.from(`${USER}:${PASSWORD}`).toString('base64')}`
  try {
    for (const uri of ['/api/admin/modules/webdav', '/api/vaults/notes/modules/webdav'])
      expect((await page.request.put(`${url}${uri}`, { data: { enabled: true } })).status()).toBe(200)
    expect((await page.request.put(`${url}/api/notes/ideas?vault=notes`, { data: { content: '# Ideas\n\nSecret plan.\n' } })).ok()).toBe(true)

    await page.goto(`${url}/settings/vault?tab=sync`)
    await page.getByRole('button', { name: 'Add a target' }).click()
    const form = page.getByTestId('sync-add')
    await form.getByLabel('Name', { exact: true }).fill('nas')
    await form.getByLabel('WebDAV address (required)').fill(DAV!)
    await form.getByLabel('Folder', { exact: true }).fill(folder)
    await form.getByLabel('User name (required)').fill(USER)
    await form.getByLabel('Password (required)').fill(PASSWORD)
    await form.getByLabel('Encrypt files on the target').check()
    const key = form.getByTestId('sync-key')
    await key.getByRole('button', { name: 'Create a key' }).click()
    await expect(key).toContainText('AGE-SECRET-KEY-1')
    const add = form.getByRole('button', { name: 'Test and add' })
    await expect(add).toBeDisabled()
    // Unticking and ticking Encrypt again keeps the key shown and the gate closed (review #336).
    const encrypt = form.getByLabel('Encrypt files on the target')
    await encrypt.uncheck()
    await encrypt.check()
    await expect(key).toContainText('AGE-SECRET-KEY-1')
    await expect(add).toBeDisabled()

    // For the maintainer's look (not baselines): the form with the key, at 1440 and 375.
    const viewport = page.viewportSize()
    for (const width of [1440, 375]) {
      await page.setViewportSize({ width, height: 900 })
      const file = test.info().outputPath(`sync-key-${width}.png`)
      await page.screenshot({ path: file, fullPage: true })
      await test.info().attach(`sync-key-${width}`, { path: file, contentType: 'image/png' })
    }
    if (viewport) await page.setViewportSize(viewport)

    await key.getByLabel('I saved this key').check()
    await add.click()
    await expect(page.getByText('WebDAV — nas added.')).toBeVisible()
    const section = page.locator('details[data-target="nas"]')
    await expect(section.getByTestId('sync-encrypted')).toBeVisible()
    // The key is never answered again.
    expect(JSON.stringify(await (await page.request.get(`${url}/api/vaults/notes/sync/key`)).json())).not.toContain('AGE-SECRET-KEY')

    const row = page.locator('.sync-row[data-target="nas"]')
    await page.getByRole('button', { name: 'Sync nas now' }).click()
    await expect(row.getByTestId('sync-row-status')).toContainText('Up to date')
    const sealed = await fetch(`${base}ideas.md.age`, { headers: { authorization: auth } })
    expect(sealed.status).toBe(200)
    const body = await sealed.text()
    expect(body.startsWith('age-encryption.org/v1')).toBe(true)
    expect(body).not.toContain('Secret plan')
    expect((await fetch(`${base}ideas.md`, { headers: { authorization: auth } })).status).toBe(404)

    // A later form (here after a reload) never shows the key again: adding an encrypted target
    // asks "I have this key saved elsewhere", and the key in use cannot be removed.
    await page.reload()
    await page.getByRole('button', { name: 'Add a target' }).click()
    await form.getByLabel('Encrypt files on the target').check()
    await expect(key).toContainText('age1')
    await expect(key).not.toContainText('AGE-SECRET-KEY-1')
    await expect(key.getByTestId('sync-key-remove')).toHaveCount(0)
    await form.getByLabel('Name', { exact: true }).fill('nas2')
    await form.getByLabel('WebDAV address (required)').fill(DAV!)
    await expect(form.getByRole('button', { name: 'Test and add' })).toBeDisabled()
    await key.getByLabel('I have this key saved elsewhere').check()
    await expect(form.getByRole('button', { name: 'Test and add' })).toBeEnabled()
  }
  finally {
    await stop()
  }
})
