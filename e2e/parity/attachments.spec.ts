// Attachments, card A3 (PRD-046 § 6, ADR-026 § 5): a PDF line, links to vault files, the `[[`
// picker and "Delete file", on a team instance of its own (an admin writes, a `read` member does
// not). Not a parity item: the prototype has no attachments (like github.spec.ts). Headless
// Chromium has no PDF viewer (`navigator.pdfViewerEnabled` false), so a PDF line shows the
// attachment-card; the frame is checked by its request's headers with the property forced on.
// The browsers' own viewers are the owner's manual check (card A3).
import { mkdirSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import type { APIRequestContext, Page } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const ADMIN = 'ada@example.org'
const READER = 'reader@example.org'
const PDF = '%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n'
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')
// Opened as a page, its script and onload handler must not run (CSP `sandbox`).
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><rect width="10" height="10"/></svg>\n'
const NOTE = `# Files

![[spec.pdf]]

Links: [[spec.pdf]] [[photo.png]] [spec](../attachments/spec.pdf) [[roadmap]] [[../../etc/passwd.pdf]] [[evil.svg]]

Pick:
`
const SPEC = '/api/attachments/attachments/spec.pdf?vault=handbook'

async function signIn (request: APIRequestContext, url: string, email: string) {
  const res = await request.post(`${url}/login`, { data: { email, password: TEAM_PASSWORD } })
  expect(res.status(), `sign in ${email}`).toBe(200)
}

async function openNote (page: Page, url: string) {
  await page.goto(`${url}/v/handbook/n/guides/files`)
  await expect(page.getByRole('main').getByText('Links:')).toBeVisible()
}

test('attachments: PDF line, links to files, the [[ picker, Delete file (card A3)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-attachments')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    mkdirSync(path.join(vault, 'attachments'), { recursive: true })
    mkdirSync(path.join(vault, 'docs'), { recursive: true })
    writeFileSync(path.join(vault, 'attachments/spec.pdf'), PDF)
    writeFileSync(path.join(vault, 'attachments/photo.png'), PNG)
    writeFileSync(path.join(vault, 'attachments/Invoice #12.pdf'), PDF)
    writeFileSync(path.join(vault, 'docs/evil.svg'), SVG)
    writeFileSync(path.join(vault, 'guides/files.md'), NOTE)

    await signIn(page.request, url, ADMIN)
    // A `read` member, through an invitation link (R5a).
    const invite = await page.request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role: 'read' } })
    const { path: link } = await invite.json()
    // Accepted outside the page's context: it signs the reader in.
    const accepted = await fetch(`${url}${link}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Reader', email: READER, password: TEAM_PASSWORD }),
    })
    expect(accepted.ok).toBe(true)
    // The watcher has indexed the files.
    await expect.poll(async () => (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments.length).toBe(4)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/files?vault=handbook`)).status()).toBe(200)

    // The PDF response: never sniffed, not sandboxed (the viewers refuse it), not framed elsewhere.
    const pdf = await page.request.get(`${url}${SPEC}`)
    expect(pdf.headers()['content-type']).toBe('application/pdf')
    expect(pdf.headers()['x-content-type-options']).toBe('nosniff')
    expect(pdf.headers()['content-security-policy']).toBe('default-src \'none\'; frame-ancestors \'self\'')

    // Headless: no inline viewer, so the card, with Open and (a writer's) Delete file.
    await openNote(page, url)
    expect(await page.evaluate(() => navigator.pdfViewerEnabled)).toBe(false)
    const card = page.getByTestId('attachment-card')
    await expect(card).toContainText('spec.pdf')
    await expect(card.getByRole('link', { name: 'Open' })).toHaveAttribute('href', SPEC)
    await expect(card.getByRole('link', { name: 'Open' })).toHaveAttribute('rel', 'noopener noreferrer')
    await expect(card.getByRole('button', { name: 'Delete file' })).toBeVisible()
    await expect(page.getByTestId('pdf-frame')).toHaveCount(0)

    // Links: files open in a new tab by the attachment rules, a note link still opens the note.
    const line = page.getByTestId('block-text').filter({ hasText: 'Links:' })
    await expect(line.getByTestId('attachment-link')).toHaveText(['spec.pdf', 'photo.png', 'spec', 'evil.svg'])
    await expect(line.getByTestId('attachment-link').nth(1)).toHaveAttribute('href', '/api/attachments/attachments/photo.png?vault=handbook')
    await expect(line.getByTestId('attachment-link').nth(2)).toHaveAttribute('href', SPEC)
    await expect(line.getByTestId('attachment-unresolved')).toHaveText('../../etc/passwd.pdf')
    await expect(line.getByTestId('attachment-unresolved')).not.toHaveAttribute('href', /./)
    const photo = page.waitForEvent('popup')
    await line.getByTestId('attachment-link').nth(1).click()
    const photoTab = await photo
    await expect(photoTab).toHaveURL(`${url}/api/attachments/attachments/photo.png?vault=handbook`)
    await photoTab.close()

    // An SVG opened as a page: its CSP sandbox runs no script, no handler (no dialog at all).
    const dialogs: string[] = []
    page.context().on('dialog', (d) => {
      dialogs.push(d.message())
      void d.dismiss()
    })
    const svg = page.waitForEvent('popup')
    await line.getByTestId('attachment-link').nth(3).click()
    const svgTab = await svg
    await svgTab.waitForLoadState('load')
    await expect(svgTab).toHaveURL(`${url}/api/attachments/docs/evil.svg?vault=handbook`)
    await svgTab.waitForTimeout(500)
    expect((await page.request.get(svgTab.url())).headers()['content-security-policy']).toMatch(/; sandbox$/)
    expect(dialogs).toEqual([])
    await svgTab.close()

    await line.getByTestId('wikilink').filter({ hasText: 'roadmap' }).click()
    await expect(page).toHaveURL(/\/v\/handbook\/n\/roadmap$/)

    // The picker: `[[` + "spe" lists spec.pdf under Attachments; picking it writes `[[spec.pdf]]`.
    await openNote(page, url)
    await page.getByTestId('block-text').filter({ hasText: 'Pick:' }).click()
    await page.keyboard.press('End')
    await page.keyboard.type(' [[')
    const picker = page.getByRole('dialog', { name: 'Link to which note?' })
    await picker.getByRole('combobox').fill('spe')
    await expect(picker.getByText('Attachments', { exact: true })).toBeVisible()
    await picker.getByRole('option', { name: /^spec\.pdf/ }).click()
    const pickLine = page.getByTestId('block-text').filter({ hasText: 'Pick:' })
    await expect(pickLine).toHaveText('Pick: [[spec.pdf]]')
    // A name a wikilink cannot hold (`#` would link note "Invoice "): a Markdown link to the file.
    await page.keyboard.type(' [[')
    await picker.getByRole('combobox').fill('invoice')
    await picker.getByRole('option', { name: /^Invoice #12\.pdf/ }).click()
    await expect(pickLine).toHaveText('Pick: [[spec.pdf]] [Invoice #12.pdf](../attachments/Invoice%20%2312.pdf)')
    await page.keyboard.press('Enter')
    await expect(pickLine.getByTestId('attachment-link')).toHaveText(['spec.pdf', 'Invoice #12.pdf'])
    await expect(pickLine.getByTestId('attachment-link').nth(1)).toHaveAttribute('href', '/api/attachments/attachments/Invoice%20%2312.pdf?vault=handbook')
    // The "Link to note" picker (slash command; a note link block's too) lists notes only.
    await page.keyboard.type('/link')
    await page.keyboard.press('Enter')
    await picker.getByRole('combobox').fill('spe')
    await expect(picker.getByRole('option').first()).toBeVisible()
    await expect(picker.getByText('Attachments', { exact: true })).toHaveCount(0)
    await page.keyboard.press('Escape')

    // A read member: the card and Open, no Delete file.
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      await signIn(readerPage.request, url, READER)
      await openNote(readerPage, url)
      await expect(readerPage.getByTestId('attachment-card').getByRole('link', { name: 'Open' })).toBeVisible()
      await expect(readerPage.getByRole('button', { name: 'Delete file' })).toHaveCount(0)
    }
    finally {
      await reader.close()
    }

    // A writer deletes the PDF from its card after confirming; the line stays, now missing.
    await page.getByTestId('attachment-card').getByRole('button', { name: 'Delete file' }).click()
    const confirm = page.getByRole('dialog', { name: 'Delete this file?' })
    await confirm.getByRole('button', { name: 'Delete file' }).click()
    await expect(page.getByTestId('attachment-card')).toHaveCount(0)
    await expect(page.getByTestId('broken-embed')).toContainText('File not found')
    expect((await page.request.get(`${url}${SPEC}`)).status()).toBe(404)
  }
  finally {
    await instance.stop()
  }
})

test('attachments: the PDF frame where the browser has a viewer, the card on a phone (card A3)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-attachments-frame')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    mkdirSync(path.join(vault, 'attachments'), { recursive: true })
    writeFileSync(path.join(vault, 'attachments/spec.pdf'), PDF)
    writeFileSync(path.join(vault, 'guides/files.md'), NOTE)
    await signIn(page.request, url, ADMIN)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/files?vault=handbook`)).status()).toBe(200)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments.length).toBe(1)

    // A browser with an inline viewer (forced on: headless Chromium has none).
    await page.addInitScript(() => Object.defineProperty(Navigator.prototype, 'pdfViewerEnabled', { get: () => true }))
    const framed = page.waitForResponse(r => r.url().endsWith(SPEC) && r.request().frame() !== page.mainFrame())
    await openNote(page, url)
    const frame = page.getByTestId('pdf-frame')
    await expect(frame.locator('iframe')).toHaveAttribute('title', 'spec.pdf')
    await expect(frame.locator('iframe')).not.toHaveAttribute('sandbox', /.*/)
    await expect(frame.getByRole('link', { name: 'Open' })).toHaveAttribute('href', SPEC)
    await expect(frame.getByRole('button', { name: 'Delete file' })).toBeVisible()
    const res = await framed
    expect(res.headers()['content-type']).toBe('application/pdf')
    expect(res.headers()['x-content-type-options']).toBe('nosniff')
    expect(res.headers()['content-security-policy']).toBe('default-src \'none\'; frame-ancestors \'self\'')

    // Below 768px: the card, with Open.
    await page.setViewportSize({ width: 375, height: 800 })
    await expect(page.getByTestId('attachment-card').getByRole('link', { name: 'Open' })).toBeVisible()
    await expect(page.getByTestId('pdf-frame')).toHaveCount(0)
  }
  finally {
    await instance.stop()
  }
})
