// Tree reorganisation, card M2 (PRD-047 § 6, ADR-028 § 7): the row menu by right-click and by
// keyboard, Move to…, Rename… (name only), folder Delete… with its counts and the
// `unknown-files` refusal, and a second window that follows a move (a clean editor reloads, a
// dirty one keeps its text and gets the 409). On a solo instance of its own, Handbook alone.
// Not a parity item: the prototype has no row menu (like attachments.spec.ts).
import { writeFileSync } from 'node:fs'
import path from 'node:path'
import type { APIRequestContext, Page } from '@playwright/test'
import { expect, freePort, test } from './parity'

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
async function start (request: APIRequestContext, out: string) {
  const bin = process.env.PARITY_APP_BIN!
  const { startInstance } = await import('./instances.mjs')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    for (const [id, content] of Object.entries(NOTES)) {
      const res = await request.put(`${instance.url}/api/notes/${id}?vault=handbook`, { data: { content } })
      expect(res.ok(), id).toBe(true)
    }
    const vault = path.join(out, 'vaults/handbook')
    writeFileSync(path.join(vault, 'moves/sub/photo.png'), PNG)
    // A file the app does not show: deleting its folder is refused.
    writeFileSync(path.join(vault, 'moves/other/data.bin'), 'x')
    // The watcher indexes the photo; a loaded macOS run may miss it (the delete counts what it has).
    await expect.poll(async () => (await (await request.get(`${instance.url}/api/attachments?vault=handbook`)).json()).attachments
      .some((a: { path: string }) => a.path === 'moves/sub/photo.png'), { timeout: 10_000 }).toBe(true).catch(() => {})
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
    await expect(menu.getByRole('menuitem')).toHaveText([/^Open in new tab/, /^Open to the right/, 'Copy link', 'Show Markdown', 'Pin to the sidebar', 'Move to…', 'Rename…', 'Delete…'])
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
