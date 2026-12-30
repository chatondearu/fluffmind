// Export and import (card android-3, PRD-055 O6–O8): Settings → Vault downloads the vault as a
// zip, imports it back without overwriting, and a `read` member only exports. Not a parity item:
// the prototype has no such buttons. Its own team instance.
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import type { APIRequestContext } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const ADMIN = 'ada@example.org'
const READER = 'reader@example.org'

async function signIn (request: APIRequestContext, url: string, email: string) {
  const res = await request.post(`${url}/login`, { data: { email, password: TEAM_PASSWORD } })
  expect(res.status(), `sign in ${email}`).toBe(200)
}

test('export and import a vault from Settings (card android-3)', async ({ page, browser }, testInfo) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(180_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-transfer')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const note = path.join(out, 'vaults/handbook/guides/carried.md')
    writeFileSync(note, '# Carried\n\nAs exported.\n')

    await signIn(page.request, url, ADMIN)
    await page.goto(`${url}/settings/vault?vault=handbook`)

    // Export: the browser saves a zip named after the vault.
    const downloading = page.waitForEvent('download')
    await page.getByRole('button', { name: 'Export', exact: true }).click()
    const download = await downloading
    expect(download.suggestedFilename()).toMatch(/\.zip$/)
    const zip = testInfo.outputPath('vault.zip')
    await download.saveAs(zip)
    expect(readFileSync(zip).subarray(0, 2).toString()).toBe('PK')

    // Import into the changed vault: the edited note is kept, the zip's beside it.
    writeFileSync(note, '# Carried\n\nEdited since.\n')
    await page.getByTestId('import-file').setInputFiles(zip)
    await expect(page.getByTestId('import-renamed')).toContainText('guides/carried.md → guides/carried (imported).md')
    await expect(page.getByTestId('import-identical')).toBeVisible()
    await expect(page.getByTestId('import-added')).toHaveCount(0)
    await expect(page.getByTestId('import-refused')).toHaveCount(0)
    expect(readFileSync(note, 'utf8')).toBe('# Carried\n\nEdited since.\n')
    expect(readFileSync(note.replace('.md', ' (imported).md'), 'utf8')).toBe('# Carried\n\nAs exported.\n')

    // A file that is no zip adds nothing and says so.
    await page.getByTestId('import-file').setInputFiles({ name: 'x.zip', mimeType: 'application/zip', buffer: Buffer.from('not a zip') })
    await expect(page.getByText('This file is not a readable zip.')).toBeVisible()

    // A read member exports, and has no Import.
    const invite = await page.request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role: 'read' } })
    const accepted = await fetch(`${url}${(await invite.json()).path}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Reader', email: READER, password: TEAM_PASSWORD }),
    })
    expect(accepted.ok).toBe(true)
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      await signIn(readerPage.request, url, READER)
      await readerPage.goto(`${url}/settings/vault?vault=handbook`)
      await expect(readerPage.getByRole('button', { name: 'Export', exact: true })).toBeVisible()
      await expect(readerPage.getByRole('button', { name: 'Import…' })).toHaveCount(0)
    }
    finally {
      await reader.close()
    }
  }
  finally {
    await instance.stop()
  }
})
