// Tree reorganisation, card M2 (PRD-047 § 6, ADR-028 § 7): the row menu by right-click and by
// keyboard, Move to…, Rename… (name only), folder Delete… with its counts and the
// `unknown-files` refusal, and a second window that follows a move (a clean editor reloads, a
// dirty one keeps its text and gets the 409). Card M3: drag and drop on desktop, none at 375 px.
// On a solo instance of its own, Handbook alone.
// Not a parity item: the prototype has no row menu (like attachments.spec.ts).
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import type { APIRequestContext, Page } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')

const NOTES: Record<string, string> = {
  'moves/a': '# Alpha\n\nSee [[moves/b]].\n',
  'moves/b': '# Beta\n',
  'moves/taken': '# Taken\n',
  'moves/sub/c': '# Gamma\n',
  'moves/other/n': '# Other\n',
  'links': '# Links\n\n[[moves/b]] and [[moves/sub/c]]\n',
  'target/t': '# Tee\n',
  'w/clean': '# Clean\n',
  'w/dirty': '# Dirty\n\nFirst line\n',
  'w/linker': '# Linker\n\nTo [[w/clean]].\n',
}

/** Its own instance; the notes go through the API (indexed at once, not left to the watcher). */
// A file the app does not show (`data.bin`): deleting its folder is refused.
const FILES: Record<string, Buffer | string> = { 'moves/sub/photo.png': PNG, 'moves/other/data.bin': 'x' }

async function start (request: APIRequestContext, out: string, notes = NOTES, files = FILES) {
  const bin = process.env.PARITY_APP_BIN!
  const { startInstance } = await import('./instances.mjs')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    for (const [id, content] of Object.entries(notes)) {
      const res = await request.put(`${instance.url}/api/notes/${id}?vault=handbook`, { data: { content } })
      expect(res.ok(), id).toBe(true)
    }
    const vault = path.join(out, 'vaults/handbook')
    for (const [file, data] of Object.entries(files)) {
      // A folder only files live in (`only/attachments`) does not exist yet.
      mkdirSync(path.dirname(path.join(vault, file)), { recursive: true })
      writeFileSync(path.join(vault, file), data)
    }
    const photo = Object.keys(files).find(f => f.endsWith('.png'))
    // The watcher indexes the photo; a loaded macOS run may miss it (the delete counts what it has).
    await expect.poll(async () => (await (await request.get(`${instance.url}/api/attachments?vault=handbook`)).json()).attachments
      .some((a: { path: string }) => a.path === photo), { timeout: 10_000 }).toBe(true).catch(() => {})
  }
  catch (error) {
    await instance.stop()
    throw error
  }
  return { instance }
}

/** Opens a folder row (open folders are kept in localStorage, shared by a context's pages). */
async function expand (page: Page, name: string) {
  const folder = tree(page).getByRole('button', { name, exact: true })
  if (await folder.getAttribute('aria-expanded') !== 'true') await folder.click()
  await expect(folder).toHaveAttribute('aria-expanded', 'true')
}

async function note (page: Page, url: string, id: string) {
  const res = await page.request.get(`${url}/api/notes/${id}?vault=handbook`)
  return res.ok() ? (await res.json()).note.content as string : null
}

const tree = (page: Page) => page.getByRole('navigation', { name: 'Vault' })

test('tree row menu: right-click, keyboard, Move to…, Rename…, folder Delete… (card M2)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-move')
  const { instance } = await start(page.request, out)
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/moves/a`)
    const beta = tree(page).getByRole('link', { name: 'Beta' })
    await expect(beta).toBeVisible()

    // Right-click: the row's items; Esc gives the focus back to the row.
    await beta.click({ button: 'right' })
    const menu = page.getByRole('menu')
    await expect(menu.getByRole('menuitem')).toHaveText([/^Open in new tab/, /^Open to the right/, 'Copy link', 'Show Markdown', 'History', 'Pin to the sidebar', 'Move to…', 'Rename…', 'Delete…'])
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
    await expect(beta).toBeFocused()

    // Keyboard only: the row's `⋯`, Move to…, the folder palette, Enter.
    await page.keyboard.press('Tab')
    await expect(page.getByRole('button', { name: 'More actions for Beta' })).toBeFocused()
    await page.keyboard.press('Enter')
    await page.keyboard.type('Mo')
    await expect(page.getByRole('menuitem', { name: 'Move to…' })).toBeFocused()
    await page.keyboard.press('Enter')
    const palette = page.getByRole('combobox')
    await expect(palette).toBeFocused()
    // Its own folder is not offered; the vault root and the others are.
    await expect(page.getByRole('option').first()).toHaveText('Vault root')
    await expect(page.getByRole('option', { name: 'moves', exact: true })).toHaveCount(0)
    await expect(page.getByRole('option', { name: 'moves/sub', exact: true })).toHaveCount(1)
    await page.keyboard.type('targ')
    await expect(page.getByRole('option')).toHaveText(['target'])
    await page.keyboard.press('Enter')
    await expect(page.getByRole('status').filter({ hasText: 'Moved to target.' })).toContainText('2 links updated in 2 notes.')
    await expect.poll(() => note(page, url, 'links')).toBe('# Links\n\n[[target/b]] and [[moves/sub/c]]\n')
    expect(await note(page, url, 'moves/a')).toBe('# Alpha\n\nSee [[target/b]].\n')
    await expand(page, 'target')
    await expect(tree(page).locator('[data-path="target/b"]')).toBeVisible()

    // The open note follows: tabs and URL (a move of the shown note).
    await tree(page).getByRole('link', { name: 'Alpha' }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Move to…' }).click()
    await page.getByRole('option', { name: 'Vault root' }).click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/a`)
    await expect(page.getByRole('status').filter({ hasText: 'Moved to Vault root.' })).toBeVisible()

    // Rename… a folder: the name only, in its folder; its links follow.
    await tree(page).getByRole('button', { name: 'sub', exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Rename…' }).click()
    const dialog = page.getByRole('dialog', { name: 'Rename folder' })
    await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('sub')
    await dialog.getByRole('textbox', { name: 'Name' }).fill('a/b')
    await dialog.getByRole('button', { name: 'Rename' }).click()
    await expect(dialog).toContainText('A name has no “/”. Use Move to… to change the folder.')
    await dialog.getByRole('textbox', { name: 'Name' }).fill('deep')
    await dialog.getByRole('button', { name: 'Rename' }).click()
    await expect(dialog).toHaveCount(0)
    await expect.poll(() => note(page, url, 'links')).toBe('# Links\n\n[[target/b]] and [[moves/deep/c]]\n')

    // A name taken in the folder: the `exists` sentence, nothing moved.
    await page.goto(`${url}/v/handbook/n/moves/taken`)
    await tree(page).getByRole('link', { name: 'Taken' }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Rename…' }).click()
    const renameNote = page.getByRole('dialog', { name: 'Rename note' })
    await renameNote.getByRole('textbox', { name: 'Name' }).fill('deep/c')
    await renameNote.getByRole('button', { name: 'Rename' }).click()
    await expect(renameNote).toContainText('Use Move to…')
    await page.request.put(`${url}/api/notes/moves/dup?vault=handbook`, { data: { content: '# Dup\n' } })
    await renameNote.getByRole('textbox', { name: 'Name' }).fill('dup')
    await renameNote.getByRole('button', { name: 'Rename' }).click()
    await expect(renameNote).toContainText('dup is already in moves. Pick another name.')
    await renameNote.getByRole('button', { name: 'Cancel' }).click()

    // New folder here, New note here (opens it, its folder open).
    await tree(page).getByRole('button', { name: 'deep', exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'New note here' }).click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/moves/deep/untitled`)
    await tree(page).getByRole('button', { name: 'deep', exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'New folder here' }).click()
    const newFolder = page.getByRole('dialog', { name: 'New folder' })
    await newFolder.getByRole('textbox', { name: 'Name' }).fill('inner')
    await newFolder.getByRole('button', { name: 'Create' }).click()
    await expect(tree(page).getByRole('button', { name: 'inner', exact: true })).toBeVisible()

    // Delete… a folder says what goes with it; the open note's tab closes.
    await page.goto(`${url}/v/handbook/n/links`)
    await tree(page).getByRole('button', { name: 'deep', exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Delete…' }).click()
    const confirm = page.getByRole('dialog')
    // The photo counts once the watcher indexed it (under a loaded macOS run it may not have).
    const listed = (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments
      .filter((a: { path: string }) => a.path.startsWith('moves/deep/')).length
    await expect(confirm).toContainText(`2 notes and ${listed ? '1 file' : 'no file'} in moves/deep will be deleted.`)
    await confirm.getByRole('button', { name: 'Delete' }).click()
    await expect(tree(page).getByRole('button', { name: 'deep', exact: true })).toHaveCount(0)
    expect(await note(page, url, 'moves/deep/c')).toBeNull()

    // A folder holding a file the app does not show is refused, as a sentence.
    await tree(page).getByRole('button', { name: 'other', exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Delete…' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Delete' }).click()
    await expect(page.getByRole('alert').filter({ hasText: 'This folder holds files FluffMind does not show. Remove them outside the app first.' })).toBeVisible()
    expect(await note(page, url, 'moves/other/n')).not.toBeNull()
  }
  finally {
    await instance.stop()
  }
})

test('a read member: no writing item, no folder menu, no root "+" (card tree-move-2b-remote-e2e)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-read')
  const { startInstance } = await import('./instances.mjs')
  // Team: Linus reads Archive (instances.mjs seed); a file there gives the tree a file row.
  const instance = await startInstance({ bin, out, port: await freePort(), team: true })
  try {
    const { url } = instance
    mkdirSync(path.join(out, 'vaults/archive/2025/attachments'), { recursive: true })
    writeFileSync(path.join(out, 'vaults/archive/2025/attachments/pic.png'), PNG)
    const res = await page.request.post(`${url}/login`, { data: { email: 'linus@example.org', password: TEAM_PASSWORD } })
    expect(res.ok()).toBe(true)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/attachments?vault=archive`)).json()).attachments
      .some((a: { path: string }) => a.path === '2025/attachments/pic.png'), { timeout: 10_000 }).toBe(true)
    await page.goto(`${url}/v/archive/n/index`)
    const row = (p: string) => tree(page).locator(`[data-path="${p}"]`)
    await expand(page, '2025')
    await expand(page, 'attachments')

    // A note row: the reading items only.
    await row('2025/retro').locator('a').click({ button: 'right' })
    await expect(page.getByRole('menu').getByRole('menuitem')).toHaveText([/^Open in new tab/, /^Open to the right/, 'Copy link', 'Show Markdown', 'History', /^(Un)?[Pp]in/])
    await page.keyboard.press('Escape')
    await expect(page.getByRole('menu')).toHaveCount(0)

    // A file row: Open and Copy link.
    await row('2025/attachments/pic.png').hover()
    await row('2025/attachments/pic.png').getByRole('button', { name: /More actions/ }).click()
    await expect(page.getByRole('menu').getByRole('menuitem')).toHaveText(['Open', /^Open to the right/, 'Copy link'])
    await page.keyboard.press('Escape')

    // A folder row: no `⋯`, and a right-click opens nothing.
    await expect(row('2025').getByRole('button', { name: /More actions/ })).toHaveCount(0)
    await row('2025').locator('button.sb-row').click({ button: 'right' })
    await expect(page.getByRole('menu')).toHaveCount(0)
    // No "+" to add at the root, and no row drags.
    await expect(tree(page).getByRole('button', { name: 'Add a note to the root' })).toHaveCount(0)
    await expect(tree(page).locator('[draggable="true"]')).toHaveCount(0)
  }
  finally {
    await instance.stop()
  }
})

test('window B follows a move: a clean editor reloads, a dirty one keeps its text (card M2)', async ({ browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-move-b')
  const context = await browser.newContext()
  const { instance } = await start(context.request, out)
  try {
    const { url } = instance
    const [a, b, c] = [await context.newPage(), await context.newPage(), await context.newPage()]
    await b.goto(`${url}/v/handbook/n/w/clean`)
    await c.goto(`${url}/v/handbook/n/w/linker`)
    await expect(c.getByTestId('wikilink')).toHaveText('w/clean')
    await a.goto(`${url}/v/handbook/n/links`)

    // Window A moves `w/clean`: B's URL follows, C's clean editor shows the rewritten link.
    await expand(a, 'w')
    await tree(a).getByRole('link', { name: 'Clean' }).click({ button: 'right' })
    await a.getByRole('menuitem', { name: 'Move to…' }).click()
    await a.getByRole('option', { name: 'target' }).click()
    await expect(b).toHaveURL(`${url}/v/handbook/n/target/clean`)
    await expect(c.getByTestId('wikilink')).toHaveText('target/clean')

    // B types in `w/dirty`, then it moves elsewhere before the save: the text stays, the save
    // is refused (409 `gone`), and nothing is recreated at the old path.
    await b.goto(`${url}/v/handbook/n/w/dirty`)
    const line = b.getByTestId('block-text').filter({ hasText: 'First line' })
    await line.click()
    await b.keyboard.press('End')
    await b.keyboard.type(' mine')
    const moved = await a.request.patch(`${url}/api/notes/w/dirty?vault=handbook`, { data: { folder: 'target' } })
    expect(moved.status()).toBe(200)
    const leave = b.getByRole('dialog', { name: 'Leave without saving?' })
    await expect(leave).toBeVisible()
    await leave.getByRole('button', { name: 'Stay' }).click()
    await expect(b.getByTestId('block-text').filter({ hasText: 'First line mine' })).toBeVisible()
    await expect(b.getByRole('alert').filter({ hasText: 'This note was moved or deleted elsewhere' })).toBeVisible()
    expect(await note(a, url, 'w/dirty')).toBeNull()
    expect(await note(a, url, 'target/dirty')).toBe('# Dirty\n\nFirst line\n')

    // Deleted from window A: C's clean pane on it goes, as a delete made there would.
    await c.goto(`${url}/v/handbook/n/target/clean`)
    await expect(c.getByRole('heading', { level: 1, name: 'Clean' })).toBeVisible()
    const deleted = await a.request.delete(`${url}/api/notes/target/clean?vault=handbook`, { data: {} })
    expect(deleted.status()).toBe(200)
    await expect(c).not.toHaveURL(/target\/clean/)
    await expect(c.getByRole('navigation', { name: 'Open notes' }).getByRole('link', { name: 'Clean' })).toHaveCount(0)
  }
  finally {
    await context.close()
    await instance.stop()
  }
})

const DRAG_NOTES: Record<string, string> = {
  'dd/b': '# Bee\n',
  'dd/pic': '# Pic\n\n![](photo.png)\n',
  'dd/inner/y': '# Why\n',
  'linker': '# Linker\n\nSee [[dd/b]] here, *kept* as is.\n',
  'drop/x': '# Ex\n',
}

test('drag and drop: a note onto a folder, a folder onto the root, never into itself; none at 375 px (card M3)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-drag')
  const { instance } = await start(page.request, out, DRAG_NOTES, { 'dd/photo.png': PNG })
  const vault = path.join(out, 'vaults/handbook')
  const git = (...args: string[]) => spawnSync('git', ['-C', vault, ...args], { encoding: 'utf8' }).stdout.trim()
  // A second snapshot within the server's 10 s gap is a 429: wait its `retryAfter` and ask again.
  const snapshot = async () => {
    for (let attempt = 0; attempt < 3; attempt++) {
      const res = await page.request.post(`${instance.url}/api/sync/snapshot?vault=handbook`, { data: {} })
      if (res.status() !== 429) return expect(res.ok()).toBe(true)
      await page.waitForTimeout(((await res.json()).retryAfter ?? 10) * 1000)
    }
    expect(false, 'snapshot kept answering 429').toBe(true)
  }
  const row = (p: string) => tree(page).locator(`[data-path="${p}"]`)
  try {
    const { url } = instance
    await snapshot()
    const commits = Number(git('rev-list', '--count', 'HEAD'))
    await page.goto(`${url}/v/handbook/n/linker`)
    await expand(page, 'dd')
    await expect(row('dd/b')).toHaveAttribute('draggable', 'true')
    // What a drag carries, read after the row's own `dragstart` handler.
    await page.evaluate(() => {
      const w = window as unknown as { dragTypes: string[][] }
      w.dragTypes = []
      window.addEventListener('dragstart', e => w.dragTypes.push([...e.dataTransfer!.types]))
    })

    // A note onto a folder: moved on disk, the linking note changed in its link only.
    await row('dd/b').dragTo(row('drop'))
    // The tree's own type alone: no URL or text an editor would write into its note.
    expect(await page.evaluate(() => (window as unknown as { dragTypes: string[][] }).dragTypes)).toEqual([['application/x-fluffmind-tree']])
    await expect(page.getByRole('status').filter({ hasText: 'Moved to drop.' })).toContainText('1 link updated in 1 note.')
    await expect.poll(() => existsSync(path.join(vault, 'drop/b.md'))).toBe(true)
    expect(existsSync(path.join(vault, 'dd/b.md'))).toBe(false)
    expect(readFileSync(path.join(vault, 'linker.md'), 'utf8')).toBe('# Linker\n\nSee [[drop/b]] here, *kept* as is.\n')
    // One commit holds the move and the rewritten link (PRD-047 § 10).
    await snapshot()
    expect(Number(git('rev-list', '--count', 'HEAD'))).toBe(commits + 1)
    expect(git('show', '--no-renames', '--name-only', '--format=', 'HEAD').split('\n').sort()).toEqual(['dd/b.md', 'drop/b.md', 'linker.md'])

    // A note with an embedded image: its relative path follows, the image still shows.
    await row('dd/pic').dragTo(row('drop'))
    await expect.poll(() => existsSync(path.join(vault, 'drop/pic.md'))).toBe(true)
    expect(readFileSync(path.join(vault, 'drop/pic.md'), 'utf8')).toBe('# Pic\n\n![](../dd/photo.png)\n')
    await page.goto(`${url}/v/handbook/n/drop/pic`)
    await expect(page.getByRole('main').locator('img[src="/api/attachments/dd/photo.png?vault=handbook"]')).toHaveJSProperty('naturalWidth', 1)

    // A folder over its own child folder: no highlight, no drop; another folder lights up.
    await expand(page, 'dd')
    await expand(page, 'inner')
    // Blink sends `dragover` from the second move over the same element on (then on a timer).
    const dragOver = async (p: string) => {
      await row(p).hover({ position: { x: 60, y: 8 } })
      await row(p).hover({ position: { x: 62, y: 8 } })
    }
    await row('dd').hover()
    await page.mouse.down()
    await dragOver('dd/inner')
    await expect(tree(page).getByTestId('tree-drop-root')).toBeVisible()
    // The `dragover` landed and was refused, so the class check cannot pass early.
    await expect(row('dd/inner')).toHaveAttribute('data-drop', 'none')
    await expect(row('dd/inner')).not.toHaveClass(/drop-target/)
    await dragOver('drop')
    await expect(row('drop')).toHaveClass(/drop-target/)
    await expect(row('dd/inner')).not.toHaveAttribute('data-drop')
    await dragOver('dd/inner')
    await expect(row('dd/inner')).toHaveAttribute('data-drop', 'none')
    await expect(row('dd/inner')).not.toHaveClass(/drop-target/)
    await expect(row('drop')).not.toHaveClass(/drop-target/)
    await page.mouse.up()
    await expect(tree(page).getByTestId('tree-drop-root')).toHaveCount(0)
    // No call made: no refusal (`into-itself`) toast.
    await expect(page.getByRole('alert').filter({ hasText: /\S/ })).toHaveCount(0)
    expect(existsSync(path.join(vault, 'dd/inner/y.md'))).toBe(true)

    // A folder onto the "Notes" header: the vault root.
    await row('dd/inner').dragTo(tree(page).getByTestId('sb-notes').locator('.sb-label'))
    await expect(page.getByRole('status').filter({ hasText: 'Moved to Vault root.' })).toBeVisible()
    await expect.poll(() => existsSync(path.join(vault, 'inner/y.md'))).toBe(true)
    expect(existsSync(path.join(vault, 'dd/inner'))).toBe(false)

    // 375 px: no drag; a long press opens the row menu (M2).
    await page.setViewportSize({ width: 375, height: 812 })
    await page.getByRole('button', { name: 'Open sidebar' }).click()
    await expect(row('linker')).toBeVisible()
    await expect(tree(page).locator('[draggable="true"]')).toHaveCount(0)
    const box = (await row('linker').boundingBox())!
    await row('linker').locator('a').dispatchEvent('pointerdown', { pointerType: 'touch', isPrimary: true, clientX: box.x + 40, clientY: box.y + 10 })
    await expect(page.getByRole('menu').getByRole('menuitem', { name: 'Move to…' })).toBeVisible()
  }
  finally {
    await instance.stop()
  }
})

const FILE_NOTES: Record<string, string> = {
  'fl/note': '# Note\n\n![](attachments/a.png)\n',
  'archive/keep': '# Keep\n',
}

test('attachment files in the tree: open, tooltip, drag, rename (stem only), delete, "Show special folders" (card MR2)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-files')
  const { instance } = await start(page.request, out, FILE_NOTES, {
    'fl/attachments/a.png': PNG,
    'only/attachments/b.png': PNG,
    'only/attachments/gone.png': PNG,
  })
  const vault = path.join(out, 'vaults/handbook')
  const row = (p: string) => tree(page).locator(`[data-path="${p}"]`)
  const open = async (p: string) => {
    const toggle = row(p).locator('button.sb-row')
    if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click()
    await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  }
  const menu = async (p: string, item: RegExp) => {
    await row(p).hover()
    await row(p).getByRole('button', { name: /More actions/ }).click()
    await page.getByRole('menuitem', { name: item }).click()
  }
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/archive/keep`)
    for (const folder of ['fl', 'fl/attachments', 'only', 'only/attachments']) await open(folder)

    // A file row: its full name, a tooltip with name and size (a click opens it in the app:
    // the media-5 test below).
    await expect(row('fl/attachments/a.png')).toContainText('a.png')
    await row('fl/attachments/a.png').locator('a').hover()
    // Reka's `role="tooltip"` node is an `aria-hidden` copy inside the visible bubble.
    const tip = page.getByRole('tooltip', { includeHidden: true }).filter({ hasText: /a\.png · \d+/ })
    await expect(tip).toHaveCount(1)
    await expect(tip.locator('..')).toBeVisible()

    // Drag onto a folder: moved on disk, the linking note rewritten, the toast counts it.
    await row('fl/attachments/a.png').dragTo(row('archive'))
    await expect(page.getByRole('status').filter({ hasText: 'Moved to archive.' })).toContainText('1 link updated in 1 note.')
    await expect.poll(() => existsSync(path.join(vault, 'archive/a.png'))).toBe(true)
    expect(existsSync(path.join(vault, 'fl/attachments/a.png'))).toBe(false)
    expect(readFileSync(path.join(vault, 'fl/note.md'), 'utf8')).toContain('archive/a.png')

    // Rename edits the stem only: `.png` is shown after the field and stays.
    await menu('only/attachments/b.png', /^Rename/)
    const dialog = page.getByRole('dialog', { name: 'Rename file' })
    await expect(dialog.getByRole('textbox')).toHaveValue('b')
    await expect(dialog.getByTestId('rename-ext')).toHaveText('.png')
    await dialog.getByRole('textbox').fill('c')
    await dialog.getByRole('button', { name: /^Rename/ }).click()
    await expect.poll(() => existsSync(path.join(vault, 'only/attachments/c.png'))).toBe(true)
    expect(existsSync(path.join(vault, 'only/attachments/b.png'))).toBe(false)

    // Delete… asks, then removes the file.
    await menu('only/attachments/gone.png', /^Delete/)
    await page.getByRole('button', { name: 'Delete file' }).click()
    await expect.poll(() => existsSync(path.join(vault, 'only/attachments/gone.png'))).toBe(false)

    // "Show special folders" off: no attachments folder, but `only` (holding just one) stays.
    await page.goto(`${url}/settings/vault`)
    const show = page.getByRole('checkbox', { name: 'Show special folders' })
    await expect(show).toBeChecked()
    await show.click()
    await page.goto(`${url}/v/handbook/n/archive/keep`)
    await expect(row('only')).toBeVisible()
    await expect(row('only/attachments')).toHaveCount(0)
    await expect(row('fl')).toBeVisible()
    await expect(tree(page).locator('[data-path$="attachments"]')).toHaveCount(0)
    // It survives a reload, and checking it again brings the folders back.
    await page.reload()
    await expect(row('only/attachments')).toHaveCount(0)
    await page.goto(`${url}/settings/vault`)
    await page.getByRole('checkbox', { name: 'Show special folders' }).click()
    await page.goto(`${url}/v/handbook/n/archive/keep`)
    await expect(row('only/attachments')).toBeVisible()
  }
  finally {
    await instance.stop()
  }
})

const PDF = '%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n'

test('media files open in the content view: image zoom, PDF, ⌘/Ctrl-click, rename, delete, missing (card media-5)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-media-view')
  const { instance } = await start(page.request, out, { 'mv/note': '# Note\n\n![](attachments/a.png)\n' }, {
    'mv/attachments/a.png': PNG,
    'mv/attachments/spec.pdf': PDF,
  })
  const vault = path.join(out, 'vaults/handbook')
  const row = (p: string) => tree(page).locator(`[data-path="${p}"]`)
  const main = page.getByRole('main')
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/mv/note`)
    await expand(page, 'mv')
    await expand(page, 'attachments')

    // A plain click: the image in the content view, its row current, the URL shareable.
    await row('mv/attachments/a.png').locator('a').click()
    await expect(page).toHaveURL(`${url}/v/handbook/f/mv/attachments/a.png`)
    await expect(main.getByRole('heading', { level: 1 })).toHaveText('a.png')
    await expect(main.getByTestId('media-meta')).toHaveText(/^\d+\s?B · mv\/attachments$/)
    const image = main.getByTestId('media-image')
    await expect(image).toHaveJSProperty('naturalWidth', 1)
    await expect(image).toHaveAttribute('src', '/api/attachments/mv/attachments/a.png?vault=handbook')
    await expect(row('mv/attachments/a.png').locator('a')).toHaveAttribute('aria-current', 'page')
    // A click toggles the actual size: one name, the state in `aria-pressed`.
    const zoom = main.getByRole('button', { name: 'Actual size' })
    await expect(zoom).toHaveAttribute('aria-pressed', 'false')
    await zoom.click()
    await expect(zoom).toHaveAttribute('aria-pressed', 'true')
    // The owner's actions, as the row's.
    await expect(main.getByTestId('media-actions').getByRole('button')).toHaveText(['Copy link', 'Move to…', 'Rename…', 'Delete…'])
    await expect(main.getByRole('link', { name: 'Open in new tab' })).toHaveAttribute('href', '/api/attachments/mv/attachments/a.png?vault=handbook')

    // Back returns to the note.
    await page.goBack()
    await expect(page).toHaveURL(`${url}/v/handbook/n/mv/note`)

    // ⌘/Ctrl-click keeps opening the raw file in a new tab (a background tab: the context's
    // `page` event, not the page's `popup`).
    const [popup] = await Promise.all([
      page.context().waitForEvent('page'),
      row('mv/attachments/a.png').locator('a').click({ modifiers: ['ControlOrMeta'] }),
    ])
    await expect(popup).toHaveURL(/\/api\/attachments\/mv\/attachments\/a\.png/)
    await popup.close()
    await expect(page).toHaveURL(`${url}/v/handbook/n/mv/note`)

    // A PDF: the viewer of note embeds (headless Chromium has none: the attachment card).
    await row('mv/attachments/spec.pdf').locator('a').click()
    await expect(page).toHaveURL(`${url}/v/handbook/f/mv/attachments/spec.pdf`)
    await expect(main.getByTestId('attachment-card')).toContainText('spec.pdf')

    // Rename from the page: the URL follows the new name.
    await page.goto(`${url}/v/handbook/f/mv/attachments/a.png`)
    await main.getByRole('button', { name: 'Rename…' }).click()
    const dialog = page.getByRole('dialog', { name: 'Rename file' })
    await dialog.getByRole('textbox').fill('b')
    await dialog.getByRole('button', { name: /^Rename/ }).click()
    await expect(page).toHaveURL(`${url}/v/handbook/f/mv/attachments/b.png`)
    await expect(main.getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)
    expect(readFileSync(path.join(vault, 'mv/note.md'), 'utf8')).toContain('attachments/b.png')

    // Delete from the page: the vault home (which opens the last note), the folder still open.
    await main.getByRole('button', { name: 'Delete…' }).click()
    await page.getByRole('button', { name: 'Delete file' }).click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/mv/note`)
    await expect.poll(() => existsSync(path.join(vault, 'mv/attachments/b.png'))).toBe(false)
    await expect(row('mv/attachments/spec.pdf')).toBeVisible()

    // A file that is not there: a clear empty state, never a blank page.
    await page.goto(`${url}/v/handbook/f/mv/attachments/b.png`)
    await expect(main.getByTestId('empty-state')).toContainText('File not found')
    await expect(main.getByRole('link', { name: 'Go to the vault home' })).toBeVisible()

    // A dot segment (`x/../y` once decoded) renders no image or frame at all: nothing to resolve
    // to another path of this origin.
    const fetched: string[] = []
    page.on('request', r => fetched.push(r.url()))
    await page.goto(`${url}/v/handbook/f/mv%2F..%2Fmv/attachments/spec.pdf`)
    await expect(main.getByTestId('empty-state')).toContainText('File not found')
    await expect(main.locator('img, iframe')).toHaveCount(0)
    expect(fetched.filter(u => u.includes('/api/attachments/') && u.includes('spec.pdf'))).toEqual([])
  }
  finally {
    await instance.stop()
  }
})

test('media files open in the right pane: Alt-click a row or an embed, "Open to the right", follow a rename, move and delete (card media-6)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-media-split')
  const { instance } = await start(page.request, out, {
    'sp/note': '# Note\n\n![](attachments/a.png)\n\n[spec.pdf](attachments/spec.pdf)\n',
  }, {
    'sp/attachments/a.png': PNG,
    'sp/attachments/c.png': PNG,
    'sp/attachments/spec.pdf': PDF,
  })
  const vault = path.join(out, 'vaults/handbook')
  const row = (p: string) => tree(page).locator(`[data-path="${p}"]`)
  const left = page.locator('.pane[data-pane="0"]')
  const right = page.locator('.pane[data-pane="1"]')
  const menu = async (p: string, item: RegExp) => {
    await row(p).hover()
    await row(p).getByRole('button', { name: /More actions/ }).click()
    await page.getByRole('menuitem', { name: item }).click()
  }
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/sp/note`)
    await expand(page, 'sp')
    await expand(page, 'attachments')

    // Alt-click a file row: the image on the right, the note still on the left and in the URL.
    await row('sp/attachments/a.png').locator('a').click({ modifiers: ['Alt'] })
    await expect(right.getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)
    await expect(right.getByRole('heading', { level: 1 })).toHaveText('a.png')
    await expect(page).toHaveURL(`${url}/v/handbook/n/sp/note`)
    await expect(left.getByRole('heading', { level: 1 })).toHaveText('Note')
    await right.getByRole('button', { name: 'Close right pane' }).click()
    await expect(right).toHaveCount(0)

    // The row menu's "Open to the right": a PDF (headless Chromium has no viewer: the card).
    await menu('sp/attachments/spec.pdf', /^Open to the right/)
    await expect(right.getByTestId('attachment-card')).toContainText('spec.pdf')

    // Alt-click on the note's embedded image, then on its file chip.
    await left.getByTestId('image-block').locator('img').click({ modifiers: ['Alt'] })
    await expect(right.getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)
    await left.getByTestId('attachment-chip').click({ modifiers: ['Alt'] })
    await expect(right.getByTestId('attachment-card')).toContainText('spec.pdf')
    await expect(page).toHaveURL(`${url}/v/handbook/n/sp/note`)

    // The pane follows its file: renamed, moved, then deleted (the pane closes).
    await row('sp/attachments/a.png').locator('a').click({ modifiers: ['Alt'] })
    await menu('sp/attachments/a.png', /^Rename/)
    const dialog = page.getByRole('dialog', { name: 'Rename file' })
    await dialog.getByRole('textbox').fill('b')
    await dialog.getByRole('button', { name: /^Rename/ }).click()
    await expect(right.getByRole('heading', { level: 1 })).toHaveText('b.png')
    await expect(right.getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)

    await row('sp/attachments/b.png').dragTo(row('sp'))
    await expect.poll(() => existsSync(path.join(vault, 'sp/b.png'))).toBe(true)
    await expect(right.getByTestId('media-meta')).toHaveText(/ · sp$/)
    await expect(right.getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)

    await menu('sp/b.png', /^Delete/)
    await page.getByRole('button', { name: 'Delete file' }).click()
    await expect(right).toHaveCount(0)
    await expect(page).toHaveURL(`${url}/v/handbook/n/sp/note`)

    // From the media page (no note on the left), Alt-click opens the file in place (C1.1).
    await row('sp/attachments/spec.pdf').locator('a').click()
    await expect(page).toHaveURL(`${url}/v/handbook/f/sp/attachments/spec.pdf`)
    await row('sp/attachments/c.png').locator('a').click({ modifiers: ['Alt'] })
    await expect(page).toHaveURL(`${url}/v/handbook/f/sp/attachments/c.png`)
    await expect(page.getByRole('main').getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)
    await expect(right).toHaveCount(0)
  }
  finally {
    await instance.stop()
  }
})

test('under 768px, Alt-click a file row and "Open to the right" on a note row open in place (card split-narrow-open-in-place)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(90_000)
  const out = path.join(__dirname, '../../target/parity-split-narrow')
  const { instance } = await start(page.request, out, {
    'sn/note': '# Note\n',
    'sn/other': '# Other\n',
  }, { 'sn/attachments/a.png': PNG })
  const row = (p: string) => tree(page).locator(`[data-path="${p}"]`)
  const right = page.locator('.pane[data-pane="1"]')
  const drawer = async () => {
    await page.getByRole('button', { name: 'Open sidebar' }).click()
    await expand(page, 'sn')
  }
  try {
    const { url } = instance
    await page.setViewportSize({ width: 375, height: 812 })
    await page.goto(`${url}/v/handbook/n/sn/note`)

    // Alt-click a file row: the media page, no hidden split.
    await drawer()
    await expand(page, 'attachments')
    await row('sn/attachments/a.png').locator('a').click({ modifiers: ['Alt'] })
    await expect(page).toHaveURL(`${url}/v/handbook/f/sn/attachments/a.png`)
    await expect(page.getByRole('main').getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)
    await expect(right).toHaveCount(0)

    // "Open to the right" in a note row's menu, from a note page: that note, in place.
    await page.goto(`${url}/v/handbook/n/sn/note`)
    await drawer()
    await row('sn/other').click({ button: 'right' })
    await page.getByRole('menuitem', { name: /^Open to the right/ }).click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/sn/other`)
    await expect(page.getByRole('main').getByRole('heading', { level: 1 })).toHaveText('Other')
    await expect(right).toHaveCount(0)
  }
  finally {
    await instance.stop()
  }
})

test('vault files in a note: a click opens the media page, Alt-click the right pane, Ctrl-click the raw file (card inline-file-link-alt-click)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-inline-file-link')
  const { instance } = await start(page.request, out, {
    'il/note': '# Note\n\nSee [[spec.pdf]] and [the photo](attachments/a.png), or [[Other]].\n\n![](attachments/a.png)\n\n[spec.pdf](attachments/spec.pdf)\n',
    'il/Other': '# Other\n',
  }, {
    'il/attachments/a.png': PNG,
    'il/attachments/spec.pdf': PDF,
  })
  const left = page.locator('.pane[data-pane="0"]')
  const right = page.locator('.pane[data-pane="1"]')
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/il/note`)
    const pdf = left.getByTestId('attachment-link').filter({ hasText: 'spec.pdf' })
    const photo = left.getByTestId('attachment-link').filter({ hasText: 'the photo' })
    await expect(pdf).toHaveAttribute('data-vault-file', 'il/attachments/spec.pdf')
    await expect(photo).toHaveAttribute('data-vault-file', 'il/attachments/a.png')
    // A note link is not a file.
    await expect(left.getByTestId('wikilink').filter({ hasText: 'Other' })).not.toHaveAttribute('data-vault-file')

    // Alt-click: the file in the right pane, the note stays.
    await pdf.click({ modifiers: ['Alt'] })
    await expect(right.getByTestId('attachment-card')).toContainText('spec.pdf')
    await expect(page).toHaveURL(`${url}/v/handbook/n/il/note`)
    await photo.click({ modifiers: ['Alt'] })
    await expect(right.getByTestId('media-image')).toHaveJSProperty('naturalWidth', 1)
    await right.getByRole('button', { name: 'Close right pane' }).click()

    // Ctrl-click: the raw file in a new tab, the app stays. Headless Chromium downloads a PDF (the
    // tab may stay `about:blank`): the new tab's request is the check.
    const opened = page.context().waitForEvent('request', r => r.url() === `${url}/api/attachments/il/attachments/spec.pdf?vault=handbook`)
    const [tab] = await Promise.all([page.context().waitForEvent('page'), pdf.click({ modifiers: ['ControlOrMeta'] })])
    await opened
    await tab.close()
    await expect(page).toHaveURL(`${url}/v/handbook/n/il/note`)

    // The embedded image is no link: Ctrl-click and middle-click open the raw file all the same.
    const image = left.getByTestId('image-block').locator('img')
    const rawPng = `${url}/api/attachments/il/attachments/a.png?vault=handbook`
    for (const click of [() => image.click({ modifiers: ['ControlOrMeta'] }), () => image.click({ button: 'middle' })]) {
      const [imageTab] = await Promise.all([page.context().waitForEvent('page'), click()])
      await expect(imageTab).toHaveURL(rawPng)
      await imageTab.close()
      await expect(page).toHaveURL(`${url}/v/handbook/n/il/note`)
    }

    // Enter on the focused chip link: the media page.
    await left.getByTestId('attachment-chip').focus()
    await page.keyboard.press('Enter')
    await expect(page).toHaveURL(`${url}/v/handbook/f/il/attachments/spec.pdf`)
    await page.goBack()

    // Plain click, an inline link, the file chip, the embedded image: the media page.
    const media = page.getByRole('main').getByTestId('media-image')
    await photo.click()
    await expect(page).toHaveURL(`${url}/v/handbook/f/il/attachments/a.png`)
    await expect(media).toHaveJSProperty('naturalWidth', 1)
    await page.goBack()
    await left.getByTestId('attachment-chip').click()
    await expect(page).toHaveURL(`${url}/v/handbook/f/il/attachments/spec.pdf`)
    await expect(page.getByRole('main').getByTestId('attachment-card')).toContainText('spec.pdf')
    await page.goBack()
    await image.click()
    await expect(page).toHaveURL(`${url}/v/handbook/f/il/attachments/a.png`)
    await expect(media).toHaveJSProperty('naturalWidth', 1)
  }
  finally {
    await instance.stop()
  }
})

test('New note from template…: variables filled, written to disk, listed by file name (PRD-049)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-templates')
  // Written as files: the unquoted `{{date}}` is no YAML, so the API list never shows it.
  const { instance } = await start(page.request, out, { 'meetings/old': '# Old\n' }, {
    'templates/Meeting.md': '---\ndate: {{date}}\ntags: [meeting]\nfoam_template:\n  name: M\n---\n# {{title}}\n',
  })
  const vault = path.join(out, 'vaults/handbook')
  const read = (file: string) => readFileSync(path.join(vault, file), 'utf8')
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/meetings/old`)
    const today = await page.evaluate(() => {
      const d = new Date()
      return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
    })
    const expected = `---\ndate: ${today}\ntags: [meeting]\n---\n# Untitled\n`

    await tree(page).getByRole('button', { name: 'meetings', exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'New note from template…' }).click()
    // By file name, not by its indexed title.
    await expect(page.getByRole('option')).toHaveText([/^Meeting\s*templates\/Meeting\.md$/])
    await page.keyboard.press('Enter')
    await expect(page).toHaveURL(`${url}/v/handbook/n/meetings/untitled`)
    await expect.poll(() => read('meetings/untitled.md')).toBe(expected)

    // The root "+": the same at the vault root.
    await tree(page).getByRole('button', { name: 'Add a note to the root' }).click()
    await page.getByRole('menuitem', { name: 'From template…' }).click()
    await page.getByRole('option', { name: /^Meeting/ }).click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/untitled`)
    await expect.poll(() => read('untitled.md')).toBe(expected)
  }
  finally {
    await instance.stop()
  }
})

test('/template inserts the body under the line and merges the frontmatter; Undo (PRD-049 T3)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-template-insert')
  const plan = '---\n# project page\ntags: [project]\nstatus: draft\ntitle: Plan\n---\nIntro line.\n'
  const { instance } = await start(page.request, out, { 'projects/plan': plan }, {
    'templates/Risks.md': '---\ntags: [risk]\nowner: ""\nstatus: review\ntitle: Risks\nfoam_template:\n  name: R\n---\n## Risks\n\nFor {{title}}.\n',
  })
  const file = path.join(out, 'vaults/handbook/projects/plan.md')
  const read = () => readFileSync(file, 'utf8')
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/projects/plan`)
    const main = page.getByRole('main')
    await main.getByTestId('block-text').filter({ hasText: 'Intro line.' }).click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/template')
    await expect(page.getByRole('listbox', { name: 'Insert block' }).getByRole('option')).toHaveText([/^Template/])
    await page.keyboard.press('Enter')
    await expect(page.getByRole('combobox', { name: 'Insert which template?' })).toBeFocused()
    await expect(page.getByRole('option')).toHaveText([/^Risks\s*templates\/Risks\.md$/])
    await page.keyboard.press('Enter')

    // The comment and the untouched keys as written; `tags` united, `status` replaced, `owner`
    // added; `title` stays the note's (D2), `foam_template` never copied; the body under the
    // line, `{{title}}` = the note's title.
    await expect.poll(read).toContain('For Plan.')
    const text = read()
    expect(text.startsWith('---\n# project page\n')).toBe(true)
    expect(text).toMatch(/\ntags:(?: \[project, risk\]|\n {2}- project\n {2}- risk)\n/)
    expect(text).toContain('\nstatus: review\n')
    expect(text).toContain('\ntitle: Plan\n')
    expect(text).toContain('\nowner: ""\n')
    expect(text).not.toContain('foam_template')
    expect(text).not.toContain('Risks\n---')
    expect(text).toMatch(/---\nIntro line\.\n\n## Risks\n\nFor Plan\.\n$/)

    // Undo: the inserted blocks and the merged keys go; the file is the note again (the line
    // the Enter rewrote loses its final newline: the editor's, not the Undo's).
    // From the keyboard: the toast says F8; F8 reaches Undo, Enter runs it.
    const toast = page.getByRole('status')
    await expect(toast).toContainText('Template inserted')
    await expect(toast).toContainText('Press F8 for “Undo”.')
    await page.keyboard.press('F8')
    await expect(toast.getByRole('button', { name: 'Undo' })).toBeFocused()
    await page.keyboard.press('Enter')
    await expect.poll(read).not.toContain('Risks')
    expect(read()).toMatch(/^---\n# project page\ntags:(?: \[project\]|\n {2}- project)\nstatus: draft\ntitle: Plan\n---\nIntro line\.\n?$/)

    // Below 768px the Undo button is a 44px touch target.
    await page.setViewportSize({ width: 375, height: 800 })
    await main.getByTestId('block-text').filter({ hasText: 'Intro line.' }).click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/template')
    await expect(page.getByRole('listbox', { name: 'Insert block' }).getByRole('option')).toHaveText([/^Template/])
    await page.keyboard.press('Enter')
    await expect(page.getByRole('option')).toHaveText([/^Risks/])
    await page.keyboard.press('Enter')
    const undo = toast.getByRole('button', { name: 'Undo' })
    await expect(undo).toBeVisible()
    expect((await undo.boundingBox())!.height).toBeGreaterThanOrEqual(44)
  }
  finally {
    await instance.stop()
  }
})

test('New note from template next to a file the app cannot list: the next name, never a 404 (PRD-049)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-template-taken')
  // The maintainer's templates; `untitled.md` holds a frontmatter the index refuses, so the
  // note list lacks it while its name is taken on disk.
  const names = ['ok-journal', 'ko-idea', 'ko-weekly']
  const { instance } = await start(page.request, out, { 'notes/index': '# Index\n' }, {
    ...Object.fromEntries(names.map(n => [`templates/${n}.md`, readFileSync(path.join(__dirname, 'fixtures/templates', `${n}.md`), 'utf8')])),
    'untitled.md': '---\ndate: {{date}}\n---\n# Unreadable\n',
  })
  const vault = path.join(out, 'vaults/handbook')
  try {
    const { url } = instance
    for (const [i, name] of names.entries()) {
      await page.goto(`${url}/v/handbook/n/notes/index`)
      await tree(page).getByRole('button', { name: 'Add a note to the root' }).click()
      await page.getByRole('menuitem', { name: 'From template…' }).click()
      await page.getByRole('option', { name: new RegExp(`^${name}`) }).click()
      const id = `untitled-${i + 2}`
      await expect(page, name).toHaveURL(`${url}/v/handbook/n/${id}`)
      await expect(page.getByText('This note does not exist')).toHaveCount(0)
      expect(readFileSync(path.join(vault, `${id}.md`), 'utf8')).toContain('## ')
    }
    // The unreadable file is left as it was.
    expect(readFileSync(path.join(vault, 'untitled.md'), 'utf8')).toBe('---\ndate: {{date}}\n---\n# Unreadable\n')
  }
  finally {
    await instance.stop()
  }
})

test('/template into a note with a title skips the template\'s title heading (PRD-049 D14)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-template-heading')
  const { instance } = await start(page.request, out, { 'notes/index': '# Index\n', 'ideas/plan': '# Plan\n\nIntro line.\n', 'ideas/blank': 'Intro line.\n' }, {
    'templates/ko-idea.md': readFileSync(path.join(__dirname, 'fixtures/templates/ko-idea.md'), 'utf8'),
    'templates/Titled.md': '---\ntitle: Weekly\n---\n# Weekly\n\n## Agenda\n',
  })
  const read = () => readFileSync(path.join(out, 'vaults/handbook/ideas/plan.md'), 'utf8')
  try {
    await page.goto(`${instance.url}/v/handbook/n/ideas/plan`)
    await page.getByRole('main').getByTestId('block-text').filter({ hasText: 'Intro line.' }).click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/template')
    await expect(page.getByRole('listbox', { name: 'Insert block' }).getByRole('option')).toHaveText([/^Template/])
    await page.keyboard.press('Enter')
    await page.getByRole('option', { name: /^ko-idea/ }).click()
    await expect.poll(read).toContain('## Idée principale')
    expect(read()).toMatch(/\n# Plan\n\nIntro line\.\n\n## Idée principale\n/)
    expect(read().match(/^# /gm)).toHaveLength(1)

    // A note without a title keeps the heading, even when the template's title is copied (D13).
    await page.goto(`${instance.url}/v/handbook/n/ideas/blank`)
    await page.getByRole('main').getByTestId('block-text').filter({ hasText: 'Intro line.' }).click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/template')
    await expect(page.getByRole('listbox', { name: 'Insert block' }).getByRole('option')).toHaveText([/^Template/])
    await page.keyboard.press('Enter')
    await page.getByRole('option', { name: /^Titled/ }).click()
    const blank = () => readFileSync(path.join(out, 'vaults/handbook/ideas/blank.md'), 'utf8')
    await expect.poll(blank).toContain('## Agenda')
    expect(blank()).toMatch(/^---\ntitle: Weekly\n---\nIntro line\.\n\n# Weekly\n\n## Agenda\n/)
  }
  finally {
    await instance.stop()
  }
})

test('the tree "+" menu: New folder, then New note, at the vault root; keyboard (#258)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-tree-root-menu')
  const { instance } = await start(page.request, out)
  try {
    const { url } = instance
    await page.goto(`${url}/v/handbook/n/links`)
    const plus = tree(page).getByRole('button', { name: 'Add a note to the root' })

    // Keyboard only: focus the "+", Enter opens the menu, Esc gives the focus back.
    await plus.focus()
    await page.keyboard.press('Enter')
    const menu = page.getByRole('menu', { name: 'New in vault root' })
    await expect(menu.getByRole('menuitem')).toHaveText(['New note', 'New folder', 'From template…'])
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
    await expect(plus).toBeFocused()

    // New folder at the root.
    await plus.click()
    await page.getByRole('menuitem', { name: 'New folder' }).click()
    const dialog = page.getByRole('dialog', { name: 'New folder' })
    await dialog.getByRole('textbox').fill('fresh')
    await dialog.getByRole('button', { name: 'Create' }).click()
    await expect(tree(page).getByRole('button', { name: 'fresh', exact: true })).toBeVisible()

    // New note at the root: `untitled`, opened.
    await plus.click()
    await page.getByRole('menuitem', { name: 'New note' }).click()
    await expect(page).toHaveURL(/\/n\/untitled$/)
    expect(await note(page, url, 'untitled')).toContain('# ')
  }
  finally {
    await instance.stop()
  }
})

test('the sidebar Git row: "Modified, not synced" after a save without a reload, then Sync now (PRD-053 R2 a)', async ({ page, ui }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const out = path.join(__dirname, '../../target/parity-sync-now')
  const { instance } = await start(page.request, out)
  try {
    await page.goto(`${instance.url}/v/handbook/n/links`)
    const status = tree(page).getByTestId('snapshot-status')
    // A button for the owner with Git on (a link when it is not), named after its action.
    await expect(status).toHaveJSProperty('tagName', 'BUTTON')
    await expect(status).toHaveAccessibleName(/Sync now/)
    await ui.title().click()
    await page.keyboard.press('End')
    await page.keyboard.type(' x')
    await expect(status).toContainText('Modified, not synced')
    await status.click()
    await expect(status).toContainText('Snapshot saved')
    // A second click within the server's gap shows the wait, never an error.
    await status.click()
    await expect(status).toContainText(/Try again in \d+ s|Snapshot saved/)
  }
  finally {
    await instance.stop()
  }
})
