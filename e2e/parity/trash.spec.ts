// Recently deleted (card history-5, PRD-054 F6, F7): a note and a folder with an image are deleted,
// listed, previewed and restored (a taken path gets a `(restored)` name), a writer empties it and
// a `read` member sees no Restore / Delete. Not a parity item: the prototype has no trash. Its own
// team instance (an admin owns the vault, a reader joins through an invitation).
import { mkdirSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import type { APIRequestContext, Page } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const ADMIN = 'ada@example.org'
const READER = 'reader@example.org'
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')

async function signIn (request: APIRequestContext, url: string, email: string) {
  const res = await request.post(`${url}/login`, { data: { email, password: TEAM_PASSWORD } })
  expect(res.status(), `sign in ${email}`).toBe(200)
}

const tree = (page: Page) => page.getByRole('navigation', { name: 'Vault' })

test('recently deleted: list, preview, restore, taken path, empty, read member (card history-5)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(180_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-trash')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    mkdirSync(path.join(vault, 'trashy/attachments'), { recursive: true })
    writeFileSync(path.join(vault, 'trashy/inner.md'), '# Inner\n\nInner text of the folder.\n')
    writeFileSync(path.join(vault, 'trashy/attachments/pic.png'), PNG)
    writeFileSync(path.join(vault, 'guides/doomed.md'), '# Doomed\n\nDoomed text.\n')

    await signIn(page.request, url, ADMIN)
    const invite = await page.request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role: 'read' } })
    const accepted = await fetch(`${url}${(await invite.json()).path}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Reader', email: READER, password: TEAM_PASSWORD }),
    })
    expect(accepted.ok).toBe(true)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments.length).toBe(1)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/doomed?vault=handbook`)).status()).toBe(200)

    // The tree's delete says where the folder goes; the sidebar has the entry.
    await page.goto(`${url}/v/handbook/n/guides/doomed`)
    await expect(page.getByRole('heading', { level: 1, name: 'Doomed' })).toBeVisible()
    await tree(page).getByRole('button', { name: 'trashy', exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Delete…' }).click()
    const confirm = page.getByRole('dialog')
    await expect(confirm).toContainText('It goes to Recently deleted')
    await confirm.getByRole('button', { name: 'Delete', exact: true }).click()
    await expect(tree(page).getByRole('button', { name: 'trashy', exact: true })).toHaveCount(0)
    // The note goes through the API: the entry order is newest first.
    const gone = await page.request.delete(`${url}/api/notes/guides/doomed?vault=handbook`, { data: {} })
    expect(gone.ok()).toBe(true)

    // Listed, newest first.
    await page.getByTestId('sb-trash').click()
    await expect(page.getByRole('heading', { level: 1, name: 'Recently deleted' })).toBeVisible()
    const rows = page.getByTestId('trash-row')
    await expect(rows.first()).toBeVisible()
    await expect(rows).toHaveCount(2)
    await expect(rows.first()).toContainText('guides/doomed')
    await expect(rows.last()).toContainText('trashy')
    await expect(rows.last()).toContainText('2 files')

    // Preview: a note's text, an image.
    await rows.last().click()
    const detail = page.getByRole('region', { name: 'Details of trashy' })
    await expect(detail.getByRole('region', { name: 'Text of the deleted note' })).toContainText('Inner text of the folder.')
    await detail.getByRole('button', { name: /pic\.png/ }).click()
    await expect(detail.locator('img.trash-image')).toHaveJSProperty('naturalWidth', 1)

    // A reader sees the list and the preview, not the actions (and the binary refuses them).
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      await signIn(readerPage.request, url, READER)
      await readerPage.goto(`${url}/v/handbook/trash`)
      await expect(readerPage.getByTestId('trash-row').first()).toBeVisible()
      await readerPage.getByTestId('trash-row').first().click()
      await expect(readerPage.getByRole('region', { name: /^Details of/ })).toBeVisible()
      await expect(readerPage.getByRole('button', { name: /^(Restore|Delete permanently|Empty)/ })).toHaveCount(0)
      const list = await (await readerPage.request.get(`${url}/api/trash?vault=handbook`)).json()
      const refused = await readerPage.request.post(`${url}/api/trash/${list.entries[0].id}/restore?vault=handbook`, { data: {} })
      expect(refused.status()).toBe(403)
    }
    finally {
      await reader.close()
    }

    // Restore the folder: no dialog, a toast names where it landed, the notes are back.
    await detail.getByRole('button', { name: 'Restore', exact: true }).click()
    await expect(page.getByText('Restored to trashy.')).toBeVisible()
    await expect(rows).toHaveCount(1)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/trashy/inner?vault=handbook`)).status()).toBe(200)
    // The note's versions come with it.
    expect((await page.request.get(`${url}/api/history?id=trashy/inner&vault=handbook`)).status()).toBe(200)

    // A taken path: the note comes back as `name (restored)`.
    const taken = await page.request.put(`${url}/api/notes/guides/doomed?vault=handbook`, { data: { content: '# New\n\nTaken.\n' } })
    expect(taken.ok()).toBe(true)
    await rows.first().click()
    await page.getByRole('region', { name: 'Details of guides/doomed' }).getByRole('button', { name: 'Restore', exact: true }).click()
    await expect(page.getByText(/Restored as guides\/doomed \(restored\)\.md/)).toBeVisible()
    await expect(page.getByText('Nothing deleted recently')).toBeVisible()
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/doomed (restored)?vault=handbook`)).status()).toBe(200)

    // A writer empties it (live: the list follows a delete made through the API).
    expect((await page.request.delete(`${url}/api/notes/guides/doomed?vault=handbook`, { data: {} })).ok()).toBe(true)
    await expect(rows).toHaveCount(1)
    await page.getByRole('button', { name: 'Empty Recently deleted…' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Empty', exact: true }).click()
    await expect(page.getByText('Nothing deleted recently')).toBeVisible()
    expect((await (await page.request.get(`${url}/api/trash?vault=handbook`)).json()).entries).toHaveLength(0)

    for (const [width, height] of [[375, 812], [1440, 900]] as const) {
      await page.setViewportSize({ width, height })
      await test.info().attach(`trash-${width}`, { body: await page.screenshot(), contentType: 'image/png' })
    }
  }
  finally {
    await instance.stop()
  }
})
