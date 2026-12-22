// Remote servers (RS5, PRD-045): a solo local instance adds a team remote from Settings →
// Servers, finds its vaults in the switcher under the server's name, opens one (read-only, as
// the member's grant says), shows the "offline" page once the remote stops, and drops its
// vaults when the server is removed. Two instances of its own (instances.mjs), both on
// loopback: the remote's origin is `http://127.0.0.1:<port>`, the SSH-tunnel case. Not a
// parity item: the prototype has no remote servers (like github.spec.ts).
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import type { Browser, Locator, Page } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')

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
    // The media page of that vault (card media-5) says the same, never "File not found".
    const remoteVault = new URL(page.url()).pathname.split('/')[2]
    await page.goto(`${local.url}/v/${remoteVault}/f/attachments/photo.png`)
    await expect(offline).toContainText('Dedibox is offline')
    await expect(page.getByTestId('empty-state')).toHaveCount(0)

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

// RS6: editing a remote vault's note never loses text when the server drops or signs this app
// out, and live updates come back by themselves. One team remote and one solo local for the
// group, in order (two of them restart the remote). Each test edits a note of its own, written
// at the top level so the sidebar shows its title.
test.describe.serial('remote: edits and live updates (RS6)', () => {
  type Instance = { url: string, stop: () => Promise<void>, restart: () => Promise<void> }
  let remote: Instance
  let local: Instance
  let vault = ''
  let remoteDir = ''

  test.beforeAll(async () => {
    const bin = process.env.PARITY_APP_BIN
    test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instances: app target with PARITY_APP_BIN')
    test.setTimeout(120_000)
    const { startInstance } = await import('./instances.mjs')
    // One pair per worker: a retry or a repeat may run while another worker still has its own.
    const out = path.join(__dirname, '../../target', `parity-rs6-${test.info().workerIndex}`)
    remoteDir = path.join(out, 'remote')
    remote = await startInstance({ bin, out: remoteDir, port: await freePort(), team: true })
    local = await startInstance({ bin, out: path.join(out, 'local'), port: await freePort(), only: 'handbook' })
    // Added through the API: the form is remote.spec.ts' first test.
    const res = await fetch(`${local.url}/api/remotes`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ url: remote.url, name: 'Dedibox', email: 'linus@example.org', secret: TEAM_PASSWORD }),
    })
    expect(res.status, await res.clone().text()).toBe(201)
    vault = `${(await res.json() as { id: string }).id}~handbook`
  })

  test.afterAll(async () => {
    await local?.stop()
    await remote?.stop()
  })

  /** Linus on the remote's own web app, in a browser of their own; `api` writes as Linus. */
  async function remoteTab(browser: Browser) {
    const context = await browser.newContext()
    const tab = await context.newPage()
    const res = await tab.request.post(`${remote.url}/login`, { data: { email: 'linus@example.org', password: TEAM_PASSWORD } })
    expect(res.ok()).toBe(true)
    const api = async (method: 'POST' | 'PUT', url: string, data: object) => {
      const r = await tab.request.fetch(`${remote.url}${url}`, { method, data })
      expect(r.ok(), `${method} ${url}: ${r.status()}`).toBe(true)
    }
    return { tab, api, close: () => context.close() }
  }

  /** Opens a note of the remote vault in this app, ready to edit its title. */
  async function openNote(page: Page, id: string) {
    await page.goto(`${local.url}/v/${vault}/n/${id}`)
    const title = page.getByRole('textbox', { name: 'Note title' })
    await expect(title).toBeVisible()
    return title
  }

  async function typeInTitle(title: Locator, text: string) {
    await title.click()
    await title.press('End')
    await title.pressSequentially(text)
  }

  /** The user comes back to the window: the app asks whether the server is back. */
  const focus = (page: Page) => page.evaluate(() => window.dispatchEvent(new Event('focus')))

  test('live updates both ways: a laptop save shows on the server, and back', async ({ page, browser }) => {
    const server = await remoteTab(browser)
    try {
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rs6-live', content: '# Live\n\nBody.\n' })
      await server.tab.goto(`${remote.url}/v/handbook`)
      const serverSidebar = server.tab.getByRole('navigation', { name: 'Vault' })
      await expect(serverSidebar).toContainText('Live')

      const title = await openNote(page, 'rs6-live')
      await typeInTitle(title, ' from the laptop')
      await expect(page.getByTestId('save-state')).toHaveText('Saved')
      // PRD-045 § 10: shown on the server's open page in ≤ 2 s (SSE).
      const saved = Date.now()
      await expect(serverSidebar).toContainText('Live from the laptop', { timeout: 2_000 })
      test.info().annotations.push({ type: 'metric', description: `laptop save → server page: ${Date.now() - saved} ms` })
      // And back: the server's own save shows in this app's sidebar.
      await server.tab.goto(`${remote.url}/v/handbook/n/rs6-live`)
      await typeInTitle(server.tab.getByRole('textbox', { name: 'Note title' }), ' and the server')
      await expect(server.tab.getByTestId('save-state')).toHaveText('Saved')
      await expect(page.getByRole('navigation', { name: 'Vault' })).toContainText('Live from the laptop and the server', { timeout: 2_000 })
    }
    finally {
      await server.close()
    }
  })

  // Card remote-servers-attachment-writes (ADR-026 § 8, ADR-029): the remote says
  // `attachmentWrites`, so its files are uploaded, renamed, moved and deleted as a local vault's.
  test('attachments: upload into the note\'s folder, rename, move and delete on the server', async ({ page, browser }) => {
    test.setTimeout(90_000)
    const server = await remoteTab(browser)
    try {
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rsa/files', content: '# Remote files\n\nFirst.\n' })
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rsa/archive/keep', content: '# Keep\n' })
    }
    finally {
      await server.close()
    }
    const disk = path.join(remoteDir, 'vaults/handbook')
    const main = page.getByRole('main')
    const row = (p: string) => page.getByRole('navigation', { name: 'Vault' }).locator(`[data-path="${p}"]`)
    await openNote(page, 'rsa/files')

    // Attach file: the remote stores it next to the note, the image shows through the relay.
    const chooser = page.waitForEvent('filechooser')
    await page.getByRole('button', { name: 'Attach file' }).click()
    await (await chooser).setFiles({ name: 'photo.png', mimeType: 'image/png', buffer: PNG })
    await expect(main.locator(`img[src="/api/attachments/rsa/attachments/photo.png?vault=${vault}"]`)).toHaveJSProperty('naturalWidth', 1)
    await expect.poll(() => existsSync(path.join(disk, 'rsa/attachments/photo.png'))).toBe(true)
    await expect.poll(() => readFileSync(path.join(disk, 'rsa/files.md'), 'utf8')).toContain('![](attachments/photo.png)')

    // Rename from the media page: the writer's actions, as on a local vault.
    await page.goto(`${local.url}/v/${vault}/f/rsa/attachments/photo.png`)
    await expect(main.getByTestId('media-actions').getByRole('button')).toHaveText(['Copy link', 'Move to…', 'Rename…', 'Delete…'])
    await main.getByRole('button', { name: 'Rename…' }).click()
    const dialog = page.getByRole('dialog', { name: 'Rename file' })
    await dialog.getByRole('textbox').fill('shot')
    await dialog.getByRole('button', { name: /^Rename/ }).click()
    await expect(page).toHaveURL(`${local.url}/v/${vault}/f/rsa/attachments/shot.png`)
    await expect.poll(() => existsSync(path.join(disk, 'rsa/attachments/shot.png'))).toBe(true)
    await expect.poll(() => readFileSync(path.join(disk, 'rsa/files.md'), 'utf8')).toContain('attachments/shot.png')

    // Move: dragged onto a folder of the tree; the note's link follows on the server.
    await openNote(page, 'rsa/files')
    const expand = async (folder: string) => {
      const toggle = row(folder).locator('button.sb-row')
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click()
      await expect(toggle).toHaveAttribute('aria-expanded', 'true')
    }
    for (const folder of ['rsa', 'rsa/attachments']) await expand(folder)
    await row('rsa/attachments/shot.png').dragTo(row('rsa/archive'))
    await expect.poll(() => existsSync(path.join(disk, 'rsa/archive/shot.png'))).toBe(true)
    await expect.poll(() => readFileSync(path.join(disk, 'rsa/files.md'), 'utf8')).toContain('archive/shot.png')

    // Delete… from the row menu removes it on the server.
    await expand('rsa/archive')
    await row('rsa/archive/shot.png').hover()
    await row('rsa/archive/shot.png').getByRole('button', { name: /More actions/ }).click()
    await page.getByRole('menuitem', { name: /^Delete/ }).click()
    await page.getByRole('button', { name: 'Delete file' }).click()
    await expect.poll(() => existsSync(path.join(disk, 'rsa/archive/shot.png'))).toBe(false)
  })

  // Card tree-move-2b-remote-e2e (PRD-047 § 6): the tree row menu on a remote vault whose
  // server rewrites links (`relink`) and takes attachment writes, then a write refused because
  // the server went away meanwhile.
  test('tree row menu: Move to… a note and a folder, a file\'s Move, Rename and Delete, offline refusal', async ({ page, browser }) => {
    test.setTimeout(120_000)
    const server = await remoteTab(browser)
    try {
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rt/a', content: '# Alpha\n\nSee [[rt/b]].\n' })
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rt/b', content: '# Beta\n' })
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rt/dir/c', content: '# Gamma\n' })
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rt/dest/keep', content: '# Keep\n' })
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rt/links', content: '# Remote links\n\n[[rt/dir/c]]\n' })
      const upload = await server.tab.request.post(`${remote.url}/api/attachments?vault=handbook&name=p.png&folder=rt`, {
        headers: { 'content-type': 'application/octet-stream' },
        data: PNG,
      })
      expect(upload.status(), await upload.text()).toBe(201)
    }
    finally {
      await server.close()
    }
    const disk = path.join(remoteDir, 'vaults/handbook')
    const read = (file: string) => readFileSync(path.join(disk, file), 'utf8')
    const tree = page.getByRole('navigation', { name: 'Vault' })
    const row = (p: string) => tree.locator(`[data-path="${p}"]`)
    const expand = async (folder: string) => {
      const toggle = row(folder).locator('button.sb-row')
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click()
      await expect(toggle).toHaveAttribute('aria-expanded', 'true')
    }
    const menu = async (p: string, item: RegExp) => {
      await row(p).hover()
      await row(p).getByRole('button', { name: /More actions/ }).click()
      await page.getByRole('menuitem', { name: item }).click()
    }
    await openNote(page, 'rt/b')
    await expand('rt')

    // A note's Move to…: moved on the server, its link rewritten there, tab and URL follow.
    await row('rt/b').locator('a').click({ button: 'right' })
    await expect(page.getByRole('menu').getByRole('menuitem')).toHaveText([/^Open in new tab/, /^Open to the right/, 'Copy link', 'Show Markdown', 'History', /^(Un)?[Pp]in/, 'Move to…', 'Rename…', 'Delete…'])
    await page.getByRole('menuitem', { name: 'Move to…' }).click()
    await page.getByRole('option', { name: 'rt/dest', exact: true }).click()
    await expect(page.getByRole('status').filter({ hasText: 'Moved to rt/dest.' })).toContainText('1 link updated in 1 note.')
    await expect(page).toHaveURL(new RegExp(`/v/${vault}/n/rt/dest/b$`))
    await expect(page.getByRole('navigation', { name: 'Open notes' }).getByRole('link', { name: 'Beta' })).toHaveAttribute('href', /\/n\/rt\/dest\/b$/)
    await expect.poll(() => existsSync(path.join(disk, 'rt/dest/b.md'))).toBe(true)
    expect(existsSync(path.join(disk, 'rt/b.md'))).toBe(false)
    expect(read('rt/a.md')).toBe('# Alpha\n\nSee [[rt/dest/b]].\n')

    // A folder's Move to…: its note and the links to it follow.
    await row('rt/dir').locator('button.sb-row').click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Move to…' }).click()
    await page.getByRole('option', { name: 'rt/dest', exact: true }).click()
    await expect.poll(() => existsSync(path.join(disk, 'rt/dest/dir/c.md'))).toBe(true)
    await expect.poll(() => read('rt/links.md')).toBe('# Remote links\n\n[[rt/dest/dir/c]]\n')

    // A file row: the write items, then Rename (stem only), Move to… and Delete… on the server.
    await expand('rt/attachments')
    await row('rt/attachments/p.png').hover()
    await row('rt/attachments/p.png').getByRole('button', { name: /More actions/ }).click()
    await expect(page.getByRole('menu').getByRole('menuitem')).toHaveText(['Open', /^Open to the right/, 'Copy link', 'Move to…', 'Rename…', 'Delete…'])
    await page.getByRole('menuitem', { name: 'Rename…' }).click()
    const renameFile = page.getByRole('dialog', { name: 'Rename file' })
    await renameFile.getByRole('textbox').fill('q')
    await renameFile.getByRole('button', { name: /^Rename/ }).click()
    await expect.poll(() => existsSync(path.join(disk, 'rt/attachments/q.png'))).toBe(true)
    expect(existsSync(path.join(disk, 'rt/attachments/p.png'))).toBe(false)
    await menu('rt/attachments/q.png', /^Move to/)
    await page.getByRole('option', { name: 'rt/dest', exact: true }).click()
    await expect.poll(() => existsSync(path.join(disk, 'rt/dest/q.png'))).toBe(true)
    await expand('rt/dest')
    await menu('rt/dest/q.png', /^Delete/)
    await page.getByRole('button', { name: 'Delete file' }).click()
    await expect.poll(() => existsSync(path.join(disk, 'rt/dest/q.png'))).toBe(false)

    // The server stops while Rename… is open: the RS6 sentence, nothing changed.
    await row('rt/a').locator('a').click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Rename…' }).click()
    const renameNote = page.getByRole('dialog', { name: 'Rename note' })
    await renameNote.getByRole('textbox', { name: 'Name' }).fill('a2')
    await remote.stop()
    try {
      await renameNote.getByRole('button', { name: 'Rename' }).click()
      await expect(renameNote).toContainText('Dedibox is offline: nothing changed.')
      expect(existsSync(path.join(disk, 'rt/a.md'))).toBe(true)
      expect(existsSync(path.join(disk, 'rt/a2.md'))).toBe(false)
    }
    finally {
      await remote.restart()
    }
  })

  test('updates resume after a remote restart, with no reload', async ({ page, browser }) => {
    test.setTimeout(120_000)
    const server = await remoteTab(browser)
    try {
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rs6-resume', content: '# Resume\n' })
      await openNote(page, 'rs6-resume')
      await page.evaluate(() => { (window as { stayed?: boolean }).stayed = true })

      await remote.restart()
      // The stream comes back by itself (1 s, doubling): a first note shows, by the reopened
      // stream's refresh or a live event…
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rs6-after-1', content: '# After restart one\n' })
      const sidebar = page.getByRole('navigation', { name: 'Vault' })
      await expect(sidebar).toContainText('After restart one', { timeout: 45_000 })
      // …then a later save shows live (a reopened stream refreshes at most once per 10 s).
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rs6-after-2', content: '# After restart two\n' })
      await expect(sidebar).toContainText('After restart two', { timeout: 5_000 })
      expect(await page.evaluate(() => (window as { stayed?: boolean }).stayed)).toBe(true)
    }
    finally {
      await server.close()
    }
  })

  test('remote stopped mid-edit: the edit stays, says so, and saves once the server is back', async ({ page }) => {
    test.setTimeout(120_000)
    const title = await openNote(page, 'index')
    await remote.stop()
    await typeInTitle(title, ' (offline edit)')
    const banner = page.getByTestId('remote-unsaved')
    await expect(banner).toContainText('Offline — not saved.')
    await expect(page.getByTestId('save-state')).toHaveText('Offline — not saved')
    await expect(title).toContainText('(offline edit)')
    // PRD-045 § 10: an offline server never blocks the vault list (≤ 2 s).
    const asked = Date.now()
    expect((await page.request.get(`${local.url}/api/vaults`)).ok()).toBe(true)
    expect(Date.now() - asked).toBeLessThan(2_000)

    await remote.restart()
    await focus(page)
    await expect(page.getByTestId('save-state')).toHaveText('Saved', { timeout: 15_000 })
    await expect(banner).toHaveCount(0)
    const res = await page.request.get(`${local.url}/api/notes/index?vault=${vault}`)
    expect((await res.json() as { note: { content: string } }).note.content).toContain('(offline edit)')
  })

  test('an offline edit in the right pane: closing the split asks first', async ({ page, browser }) => {
    test.setTimeout(120_000)
    const server = await remoteTab(browser)
    await server.api('POST', '/api/notes?vault=handbook', { id: 'rs6-split', content: '# Split\n' })
    await server.close()
    await openNote(page, 'index')
    await page.getByRole('navigation', { name: 'Vault' }).getByRole('link', { name: 'Split', exact: true }).click({ modifiers: ['Alt'] })
    const right = page.locator('section.pane[data-pane="1"]')
    const title = right.getByRole('textbox', { name: 'Note title' })
    await expect(title).toHaveText('Split')

    await remote.stop()
    await typeInTitle(title, ' (offline)')
    await expect(right.getByTestId('remote-unsaved')).toContainText('Offline — not saved.')
    await right.getByRole('button', { name: 'Close right pane' }).click()
    const ask = page.getByRole('dialog', { name: 'Leave without saving?' })
    await expect(ask).toBeVisible()
    await ask.getByRole('button', { name: 'Stay' }).click()
    await expect(title).toHaveText('Split (offline)')

    // Back online, the edit saves, then the split closes without asking.
    await remote.restart()
    await focus(page)
    await expect(right.getByTestId('remote-unsaved')).toHaveCount(0, { timeout: 15_000 })
    await right.getByRole('button', { name: 'Close right pane' }).click()
    await expect(right).toHaveCount(0)
    await expect(ask).toHaveCount(0)
  })

  test('a note changed on the server meanwhile: the save is the usual conflict, never an overwrite', async ({ page, browser }) => {
    test.setTimeout(120_000)
    const server = await remoteTab(browser)
    await server.api('POST', '/api/notes?vault=handbook', { id: 'rs6-conflict', content: '# Conflict\n' })
    await server.close()
    const title = await openNote(page, 'rs6-conflict')
    await remote.stop()
    await typeInTitle(title, ' on the laptop')
    await expect(page.getByTestId('remote-unsaved')).toContainText('Offline — not saved.')
    // Someone edits the note on the server while this app cannot reach it.
    writeFileSync(path.join(remoteDir, 'vaults/handbook/rs6-conflict.md'), '# Conflict on the server\n')

    await remote.restart()
    await focus(page)
    await expect(page.getByRole('alert').filter({ hasText: 'changed on disk' })).toBeVisible({ timeout: 15_000 })
    await expect(page.getByTestId('remote-unsaved')).toHaveCount(0)
    await expect(title).toContainText('Conflict on the laptop')
    expect(readFileSync(path.join(remoteDir, 'vaults/handbook/rs6-conflict.md'), 'utf8')).toBe('# Conflict on the server\n')
  })

  test('this app signed out on the server: the edit stays, sign in again, then it saves', async ({ page, browser, context }) => {
    test.setTimeout(120_000)
    const server = await remoteTab(browser)
    try {
      await server.api('POST', '/api/notes?vault=handbook', { id: 'rs6-revoked', content: '# Revoked\n' })
      const title = await openNote(page, 'rs6-revoked')
      // Linus signs this laptop out from the server's Settings → Security (their sessions).
      await server.tab.goto(`${remote.url}/settings/security`)
      await server.tab.getByRole('row').filter({ hasText: 'App on FluffMind app on' }).getByRole('button', { name: 'Sign out' }).click()
      await expect(server.tab.getByRole('row').filter({ hasText: 'App on FluffMind app on' })).toHaveCount(0)

      await typeInTitle(title, ' then saved')
      const banner = page.getByTestId('remote-unsaved')
      await expect(banner).toContainText('Signed out of Dedibox — not saved.')
      // Signed out: never retried by itself, even when asked whether the server is back.
      await focus(page)
      await expect(banner).toBeVisible()

      // Sign in again opens Settings → Servers in another tab: the note keeps its edit.
      const [signIn] = await Promise.all([context.waitForEvent('page'), banner.getByRole('link', { name: 'Sign in again' }).click()])
      const dialog = signIn.getByRole('dialog', { name: 'Sign in to Dedibox' })
      await dialog.getByLabel('Password or PIN on that server').fill(TEAM_PASSWORD)
      await dialog.getByRole('button', { name: 'Sign in again' }).click()
      await expect(dialog).toHaveCount(0)
      await signIn.close()

      await focus(page)
      await expect(page.getByTestId('save-state')).toHaveText('Saved', { timeout: 15_000 })
      await expect(banner).toHaveCount(0)
      await expect(server.tab.request.get(`${remote.url}/api/notes/rs6-revoked?vault=handbook`).then(r => r.json())).resolves
        .toMatchObject({ note: { content: expect.stringContaining('Revoked then saved') } })
    }
    finally {
      await server.close()
    }
  })
})
