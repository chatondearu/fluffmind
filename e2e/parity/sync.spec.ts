// Settings → Vault → Synchronisation against a real WebDAV server (card sync-4, PRD-050 § UI
// sketch): an owner adds a WebDAV target, tests it, runs Sync now, and a conflict made on both
// sides shows in the list and opens both notes. The prototype has no sync tab: app only, not a
// parity item. Needs the CI WebDAV container (`FLUFFMIND_TEST_WEBDAV_URL`, job `parity-ui`).
// Card sync-6 adds the two-device run, a delete and a `read` member.
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import type { APIRequestContext } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const DAV = process.env.FLUFFMIND_TEST_WEBDAV_URL
const USER = process.env.FLUFFMIND_TEST_WEBDAV_USER ?? ''
const PASSWORD = process.env.FLUFFMIND_TEST_WEBDAV_PASSWORD ?? ''

// The S3 store of the same job (SeaweedFS), as for `tests/sync_s3.rs`.
const S3 = {
  endpoint: process.env.FLUFFMIND_TEST_S3_ENDPOINT,
  bucket: process.env.FLUFFMIND_TEST_S3_BUCKET ?? '',
  key: process.env.FLUFFMIND_TEST_S3_KEY ?? '',
  secret: process.env.FLUFFMIND_TEST_S3_SECRET ?? '',
}

/** Turns module `id` on for the instance, then for `vault`. */
async function enableModule (request: APIRequestContext, url: string, vault: string, id = 'webdav') {
  for (const uri of [`/api/admin/modules/${id}`, `/api/vaults/${vault}/modules/${id}`])
    expect((await request.put(`${url}${uri}`, { data: { enabled: true } })).status()).toBe(200)
}

/** Waits for the first (scheduled) run of target `id`: a new target runs at once. */
async function firstRun (request: APIRequestContext, url: string, vault: string, id = 'nas') {
  const targets = `${url}/api/vaults/${vault}/sync/targets`
  await expect.poll(async () => (await (await request.get(targets)).json()).targets.find((t: { id: string }) => t.id === id)?.status?.status, { timeout: 30_000 }).not.toBe('never')
}

/** Adds the two-way WebDAV target `nas` on `folder` through the API, and waits for its first run. */
async function addTarget (request: APIRequestContext, url: string, vault: string, folder: string) {
  const res = await request.post(`${url}/api/vaults/${vault}/sync/targets`, {
    data: { id: 'nas', kind: 'webdav', mode: 'sync', settings: { url: DAV, folder, user: USER }, secrets: { password: PASSWORD } },
  })
  expect(res.status(), await res.text()).toBe(201)
  await firstRun(request, url, vault)
}

/** Sync now on target `id`, retried while the 10 s limit answers 429; answers the run's outcome (`{ status, summary }`). */
async function syncNow (request: APIRequestContext, url: string, vault: string, id = 'nas') {
  let outcome: { status: string, summary: Record<string, number> } | undefined
  await expect(async () => {
    const res = await request.post(`${url}/api/vaults/${vault}/sync/targets/${id}/run`, { data: {} })
    expect(res.status(), await res.text()).toBe(200)
    outcome = await res.json()
  }).toPass({ timeout: 30_000 })
  return outcome!
}

/** The vault's Markdown files on disk, name → text. */
function notesOnDisk (vault: string) {
  return Object.fromEntries(readdirSync(vault).filter(f => f.endsWith('.md')).map(f => [f, readFileSync(path.join(vault, f), 'utf8')]))
}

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

// Card sync-6 (PRD-050 § Success metrics): two devices sync one vault through the same WebDAV
// folder. Both edit the same note without syncing; once both have synced, each disk holds the
// same original and one conflict copy, nothing lost. A delete on one reaches the other.
test('sync targets: two devices edit the same note offline, then sync: one original and one conflict copy; a delete follows', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin || !DAV, 'starts its own instances: app target with PARITY_APP_BIN and FLUFFMIND_TEST_WEBDAV_URL')
  test.setTimeout(180_000)
  const { startInstance } = await import('./instances.mjs')
  const outA = path.join(__dirname, '../../target', 'parity-sync-a')
  const outB = path.join(__dirname, '../../target', 'parity-sync-b')
  const a = await startInstance({ bin, out: outA, port: await freePort(), fresh: true })
  const b = await startInstance({ bin, out: outB, port: await freePort(), fresh: true }).catch(async (error) => {
    await a.stop()
    throw error
  })
  const folder = `parity-sync-two-${Date.now()}`
  const vaultA = path.join(outA, 'vaults/notes')
  const vaultB = path.join(outB, 'vaults/notes')
  const request = page.request
  const write = async (url: string, id: string, content: string) =>
    expect((await request.put(`${url}/api/notes/${id}?vault=notes`, { data: { content } })).ok()).toBe(true)
  try {
    for (const { url } of [a, b]) await enableModule(request, url, 'notes')
    await write(a.url, 'ideas', '# Ideas\n\nFirst.\n')
    await write(a.url, 'keep', '# Keep\n')
    await write(a.url, 'gone', '# Gone\n')
    await addTarget(request, a.url, 'notes', folder)
    expect((await syncNow(request, a.url, 'notes')).status).toBe('ok')
    // B starts empty: its first run pulls everything, no dry run.
    await addTarget(request, b.url, 'notes', folder)
    expect((await syncNow(request, b.url, 'notes')).status).toBe('ok')
    expect(notesOnDisk(vaultB)).toEqual(notesOnDisk(vaultA))

    // Offline on both: each edits the same note, then syncs, A first.
    await write(a.url, 'ideas', '# Ideas\n\nEdited on A.\n')
    await write(b.url, 'ideas', '# Ideas\n\nEdited on B.\n')
    expect((await syncNow(request, a.url, 'notes')).summary.pushed).toBe(1)
    const second = await syncNow(request, b.url, 'notes')
    expect(second.status).toBe('ok')
    expect(second.summary.conflicts).toBe(1)
    expect((await syncNow(request, a.url, 'notes')).status).toBe('ok')

    // Read from disk: the same files on both, B's text at the path (the side that met the
    // conflict keeps its own), A's in the copy.
    for (const vault of [vaultA, vaultB]) {
      const files = notesOnDisk(vault)
      const copies = Object.keys(files).filter(f => /^ideas\.conflict-nas-\d{8}-\d{6}\.md$/.test(f))
      expect(copies, vault).toHaveLength(1)
      expect(files['ideas.md']).toBe('# Ideas\n\nEdited on B.\n')
      expect(files[copies[0]!]).toBe('# Ideas\n\nEdited on A.\n')
    }
    expect(notesOnDisk(vaultB)).toEqual(notesOnDisk(vaultA))

    // A delete on A reaches B through the remote.
    expect((await request.delete(`${a.url}/api/notes/gone?vault=notes`, { data: {} })).ok()).toBe(true)
    expect((await syncNow(request, a.url, 'notes')).summary.deletedRemote).toBe(1)
    expect((await syncNow(request, b.url, 'notes')).status).toBe('ok')
    expect(existsSync(path.join(vaultB, 'gone.md'))).toBe(false)
    expect(existsSync(path.join(vaultB, 'keep.md'))).toBe(true)
    expect(notesOnDisk(vaultB)).toEqual(notesOnDisk(vaultA))
  }
  finally {
    await a.stop()
    await b.stop()
  }
})

// Q6a: a `read` member sees no sync status, no conflicts and no Sync now, in the page or the API.
test('sync targets: a read member sees no status or conflicts', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin || !DAV, 'starts its own instance: app target with PARITY_APP_BIN and FLUFFMIND_TEST_WEBDAV_URL')
  test.setTimeout(90_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target', 'parity-sync-team')
  const { url, stop } = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  const reader = await browser.newContext()
  try {
    expect((await page.request.post(`${url}/login`, { data: { email: 'ada@example.org', password: TEAM_PASSWORD } })).status()).toBe(200)
    await enableModule(page.request, url, 'handbook')
    await addTarget(page.request, url, 'handbook', `parity-sync-team-${Date.now()}`)
    // The owner sees the target.
    await page.goto(`${url}/settings/vault?tab=sync`)
    await expect(page.locator('.sync-row[data-target="nas"]')).toBeVisible()

    const { path: link } = await (await page.request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role: 'read' } })).json()
    expect((await reader.request.post(`${url}${link}`, { data: { name: 'Reader', email: 'reader@example.org', password: TEAM_PASSWORD } })).ok()).toBe(true)
    expect((await reader.request.post(`${url}/login`, { data: { email: 'reader@example.org', password: TEAM_PASSWORD } })).status()).toBe(200)
    for (const uri of ['targets', 'targets/nas/conflicts'])
      expect((await reader.request.get(`${url}/api/vaults/handbook/sync/${uri}`)).status(), uri).toBe(403)
    expect((await reader.request.post(`${url}/api/vaults/handbook/sync/targets/nas/run`, { data: {} })).status()).toBe(403)

    const view = await reader.newPage()
    await view.goto(`${url}/settings/vault?tab=sync`)
    await expect(view.getByRole('heading', { name: 'Git snapshots' })).toBeVisible()
    await expect(view.getByTestId('sync-overview')).toHaveCount(0)
    await expect(view.locator('[data-target="nas"]')).toHaveCount(0)
    await expect(view.getByRole('button', { name: 'Sync nas now' })).toHaveCount(0)
  }
  finally {
    await reader.close()
    await stop()
  }
})

// An S3 backup target added in the form; a second instance syncing the same prefix reads the
// note back byte for byte. Then the module turned off for the server: its settings disappear.
test('sync targets: an S3 backup target, read back by another instance; the module off hides it', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin || !S3.endpoint, 'starts its own instances: app target with PARITY_APP_BIN and FLUFFMIND_TEST_S3_ENDPOINT')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const outA = path.join(__dirname, '../../target', 'parity-sync-s3-a')
  const outB = path.join(__dirname, '../../target', 'parity-sync-s3-b')
  const a = await startInstance({ bin, out: outA, port: await freePort(), fresh: true })
  const b = await startInstance({ bin, out: outB, port: await freePort(), fresh: true }).catch(async (error) => {
    await a.stop()
    throw error
  })
  const prefix = `parity-sync-s3-${Date.now()}`
  const request = page.request
  const note = '# Ideas\n\nBacked up to S3.\n'
  try {
    for (const { url } of [a, b]) await enableModule(request, url, 'notes', 's3')
    expect((await request.put(`${a.url}/api/notes/ideas?vault=notes`, { data: { content: note } })).ok()).toBe(true)

    await page.goto(`${a.url}/settings/vault?tab=sync`)
    await page.getByRole('button', { name: 'Add a target' }).click()
    const form = page.getByTestId('sync-add')
    await form.getByLabel('Kind').selectOption('s3')
    await form.getByLabel('Name', { exact: true }).fill('store')
    await form.getByLabel('Endpoint (required)').fill(S3.endpoint!)
    await form.getByLabel('Bucket (required)').fill(S3.bucket)
    await form.getByLabel('Folder in the bucket').fill(prefix)
    await form.getByLabel('Access key ID (required)').fill(S3.key)
    await form.getByLabel('Secret access key (required)').fill(S3.secret)
    await form.getByLabel('Path-style addressing').check()
    await form.getByRole('radio', { name: 'Back up only' }).check()
    await form.getByRole('button', { name: 'Test and add' }).click()
    await expect(page.getByText('S3 — store added.')).toBeVisible()
    await firstRun(request, a.url, 'notes', 'store')
    expect((await syncNow(request, a.url, 'notes', 'store')).status).toBe('ok')
    await expect(page.locator('.sync-row[data-target="store"]').getByTestId('sync-row-status')).toContainText('backup · Up to date')

    // B pulls the prefix into its empty vault.
    const res = await request.post(`${b.url}/api/vaults/notes/sync/targets`, {
      data: {
        id: 'store',
        kind: 's3',
        mode: 'sync',
        settings: { endpoint: S3.endpoint, bucket: S3.bucket, prefix, access_key_id: S3.key, path_style: true },
        secrets: { secret_access_key: S3.secret },
      },
    })
    expect(res.status(), await res.text()).toBe(201)
    await firstRun(request, b.url, 'notes', 'store')
    expect((await syncNow(request, b.url, 'notes', 'store')).status).toBe('ok')
    expect(readFileSync(path.join(outB, 'vaults/notes/ideas.md'), 'utf8')).toBe(note)

    // Off for the server: the target's settings and routes are gone (the entry stays in the file).
    expect((await request.put(`${a.url}/api/admin/modules/s3`, { data: { enabled: false } })).status()).toBe(200)
    expect((await request.get(`${a.url}/api/vaults/notes/sync/targets`)).status()).toBe(404)
    await page.reload()
    await expect(page.getByRole('heading', { name: 'Git snapshots' })).toBeVisible()
    await expect(page.locator('[data-target="store"]')).toHaveCount(0)
  }
  finally {
    await a.stop()
    await b.stop()
  }
})
