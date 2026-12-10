// Attachments, cards A3 and A4 (PRD-046 § 6, 10, ADR-026 § 5): upload by paste, drop and the
// button, a PDF line, links to vault files, the `[[` picker and "Delete file", on a team instance
// of its own (an admin writes, a `read` member does not). Not a parity item: the prototype has no
// attachments (like github.spec.ts). Headless Chromium has no PDF viewer
// (`navigator.pdfViewerEnabled` false), so a PDF line shows the attachment-card; the frame is
// checked by its request's headers with the property forced on. The browsers' own viewers are
// the owner's manual check (card A3).
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import type { APIRequestContext, Locator, Page } from '@playwright/test'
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

/** A `read` member of Handbook, through an invitation link (R5a), accepted outside the page's context. */
async function addReader (request: APIRequestContext, url: string) {
  const invite = await request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role: 'read' } })
  const { path: link } = await invite.json()
  const accepted = await fetch(`${url}${link}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ name: 'Reader', email: READER, password: TEAM_PASSWORD }),
  })
  expect(accepted.ok).toBe(true)
}

/** Fires a paste carrying one file (a screenshot has no text) on a line, as the browser does. */
function pasteFile (loc: Locator, file: { name: string, type: string, bytes?: number[], size?: number }) {
  return loc.evaluate((el, f) => {
    const dt = new DataTransfer()
    dt.items.add(new File([f.bytes ? new Uint8Array(f.bytes) : new Uint8Array(f.size ?? 0)], f.name, { type: f.type }))
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }))
  }, file)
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
    await addReader(page.request, url)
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
    expect(dialogs).toEqual([])
    expect((await page.request.get(svgTab.url())).headers()['content-security-policy']).toMatch(/; sandbox$/)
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

const UPLOAD_NOTE = '# Upload\n\nFirst\n\nSecond\n'
const OBSIDIAN_NOTE = '# Obsidian\n\n![[diagram.png]]\n'
// An HTML page named `.png`: never served, never uploaded (the type is checked by its bytes).
const HTML_PNG = '<html><head><title>page</title></head><body><script>document.title = "pwned"</script></body></html>\n'

test('attachments: paste, drop and Attach file upload into attachments/; a reader cannot; size and type refused (card A4)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-attachments-upload')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    mkdirSync(path.join(vault, 'assets'), { recursive: true })
    mkdirSync(path.join(vault, 'docs'), { recursive: true })
    writeFileSync(path.join(vault, 'assets/diagram.png'), PNG)
    writeFileSync(path.join(vault, 'docs/page.png'), HTML_PNG)
    writeFileSync(path.join(vault, 'guides/obsidian.md'), OBSIDIAN_NOTE)
    writeFileSync(path.join(vault, 'guides/upload.md'), UPLOAD_NOTE)
    await signIn(page.request, url, ADMIN)
    await addReader(page.request, url)
    const listed = async () => (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments.length
    await expect.poll(listed).toBe(2)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/upload?vault=handbook`)).status()).toBe(200)
    const main = page.getByRole('main')
    const img = (file: string) => main.locator(`img[src="/api/attachments/attachments/${file}?vault=handbook"]`)

    // A `.png` that is HTML, opened top-level: 415, not a page, nothing runs.
    const fake = await page.goto(`${url}/api/attachments/docs/page.png?vault=handbook`)
    expect(fake!.status()).toBe(415)
    expect(fake!.headers()['content-type'] ?? '').not.toMatch(/html/)
    expect(await page.title()).not.toBe('pwned')

    // An Obsidian embed of a file in another folder shows (PRD-046 § 10).
    await page.goto(`${url}/v/handbook/n/guides/obsidian`)
    await expect(main.locator('img[src="/api/attachments/assets/diagram.png?vault=handbook"]')).toHaveJSProperty('naturalWidth', 1)

    // Paste a screenshot (a file, no text) on "First": visible in ≤ 2 s on loopback (§ 10).
    await page.goto(`${url}/v/handbook/n/guides/upload`)
    const first = page.getByTestId('block-text').filter({ hasText: 'First' })
    await first.click()
    const started = Date.now()
    await pasteFile(first, { name: 'image.png', type: 'image/png', bytes: [...PNG] })
    const pasted = main.locator('img[src^="/api/attachments/attachments/pasted-"]')
    await expect(pasted).toHaveJSProperty('naturalWidth', 1)
    const pasteMs = Date.now() - started
    test.info().annotations.push({ type: 'paste to image', description: `${pasteMs} ms` })
    expect(pasteMs).toBeLessThan(2000)

    // Drop a PDF on "Second": its name is sanitized; headless Chromium shows the card.
    await page.getByTestId('block-text').filter({ hasText: 'Second' }).evaluate((el, bytes) => {
      const dt = new DataTransfer()
      dt.items.add(new File([new Uint8Array(bytes)], 'Spec sheet.pdf', { type: 'application/pdf' }))
      el.dispatchEvent(new DragEvent('dragover', { dataTransfer: dt, bubbles: true, cancelable: true }))
      el.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true }))
    }, [...Buffer.from(PDF)])
    await expect(page.getByTestId('attachment-card')).toContainText('Spec-sheet.pdf')

    // The top bar's button opens the file picker.
    const chooser = page.waitForEvent('filechooser')
    await page.getByRole('button', { name: 'Attach file' }).click()
    await (await chooser).setFiles({ name: 'photo.png', mimeType: 'image/png', buffer: PNG })
    await expect(img('photo.png')).toHaveJSProperty('naturalWidth', 1)

    // The note on disk: one note-relative line per file; the files byte for byte (Q6).
    const note = path.join(vault, 'guides/upload.md')
    await expect.poll(() => readFileSync(note, 'utf8').match(/^!\[\]\(\.\.\/attachments\//gm)?.length ?? 0).toBe(3)
    const saved = readFileSync(note, 'utf8')
    const name = /^!\[\]\(\.\.\/attachments\/(pasted-\d{8}-\d{6}\.png)\)$/m.exec(saved)?.[1]
    expect(name, saved).toBeTruthy()
    expect(saved).toMatch(/^!\[\]\(\.\.\/attachments\/Spec-sheet\.pdf\)$/m)
    expect(saved).toMatch(/^!\[\]\(\.\.\/attachments\/photo\.png\)$/m)
    expect(readFileSync(path.join(vault, 'attachments', name!)).equals(PNG)).toBe(true)
    expect(readFileSync(path.join(vault, 'attachments/photo.png')).equals(PNG)).toBe(true)
    expect(readFileSync(path.join(vault, 'attachments/Spec-sheet.pdf'), 'utf8')).toBe(PDF)

    // After a reload, from the saved lines.
    await page.reload()
    await expect(img(name!)).toHaveJSProperty('naturalWidth', 1)
    await expect(img('photo.png')).toHaveJSProperty('naturalWidth', 1)
    await expect(page.getByTestId('attachment-card')).toContainText('Spec-sheet.pdf')

    // Over 25 MiB: refused before sending; HTML named `.png`: the binary's 415. Each says why.
    await first.click()
    await pasteFile(first, { name: 'big.png', type: 'image/png', size: 25 * 1024 * 1024 + 1 })
    await expect(page.getByRole('alert').filter({ hasText: 'big.png is too large: files up to 25 MB.' })).toBeVisible()
    await pasteFile(first, { name: 'fake.png', type: 'image/png', bytes: [...Buffer.from(HTML_PNG)] })
    await expect(page.getByRole('alert').filter({ hasText: 'fake.png cannot be attached' })).toBeVisible()
    await expect(page.getByTestId('upload-placeholder')).toHaveCount(0)
    expect(existsSync(path.join(vault, 'attachments/big.png'))).toBe(false)
    expect(existsSync(path.join(vault, 'attachments/fake.png'))).toBe(false)

    // A read member sees the files, has no way to add one, and the binary refuses it (403).
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      await signIn(readerPage.request, url, READER)
      await readerPage.goto(`${url}/v/handbook/n/guides/upload`)
      await expect(readerPage.getByRole('main').locator('img[src="/api/attachments/attachments/photo.png?vault=handbook"]')).toHaveJSProperty('naturalWidth', 1)
      await expect(readerPage.getByRole('button', { name: 'Attach file' })).toHaveCount(0)
      await expect(readerPage.getByTestId('file-picker')).toHaveCount(0)
      await pasteFile(readerPage.getByTestId('block-text').filter({ hasText: 'First' }), { name: 'image.png', type: 'image/png', bytes: [...PNG] })
      await expect(readerPage.getByTestId('upload-placeholder')).toHaveCount(0)
      const refused = await readerPage.request.post(`${url}/api/attachments?vault=handbook&name=x.png`, { data: PNG, headers: { 'content-type': 'application/octet-stream' } })
      expect(refused.status()).toBe(403)
    }
    finally {
      await reader.close()
    }
    expect(await listed()).toBe(5)
    // Opening the Obsidian note changed none of its bytes.
    expect(readFileSync(path.join(vault, 'guides/obsidian.md'), 'utf8')).toBe(OBSIDIAN_NOTE)
  }
  finally {
    await instance.stop()
  }
})

const IMAGE_NOTE = '# Image\n\nBefore\n\n![A cat](../attachments/photo.png)\n\nAfter\n'

/** Drags a file over `loc` and drops it there: whether the page took each event, and the cursor it asked for. */
function dropFile (loc: Locator) {
  return loc.evaluate((el) => {
    const dt = new DataTransfer()
    dt.items.add(new File(['x'], 'x.png', { type: 'image/png' }))
    // Chromium ignores `dropEffect` writes on a script-built DataTransfer (it belongs to no drag):
    // an own accessor records them. It starts at `link`, which no handler sets.
    let effect = 'link'
    Object.defineProperty(dt, 'dropEffect', { get: () => effect, set: (value: string) => { effect = value } })
    const over = new DragEvent('dragover', { dataTransfer: dt, bubbles: true, cancelable: true })
    el.dispatchEvent(over)
    const asked = effect
    const drop = new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true })
    el.dispatchEvent(drop)
    return { over: over.defaultPrevented, effect: asked, drop: drop.defaultPrevented }
  })
}

test('attachments: a file dropped outside the editor stays out; the image block shows its fields only when focused (card MR0)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-attachments-image')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    mkdirSync(path.join(vault, 'attachments'), { recursive: true })
    writeFileSync(path.join(vault, 'attachments/photo.png'), PNG)
    writeFileSync(path.join(vault, 'guides/image.md'), IMAGE_NOTE)
    await signIn(page.request, url, ADMIN)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments.length).toBe(1)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/image?vault=handbook`)).status()).toBe(200)

    await page.goto(`${url}/v/handbook/n/guides/image`)
    const main = page.getByRole('main')
    const block = main.getByTestId('image-block')
    await expect(block.locator('img')).toHaveJSProperty('naturalWidth', 1)

    // A file dropped on the sidebar or the top bar: taken by the page, a "no drop" cursor, nothing
    // opens; one dropped on the editor is still the editor's (its upload: the A4 test).
    const at = page.url()
    for (const target of [page.getByRole('navigation', { name: 'Vault' }), page.getByRole('button', { name: 'Attach file' })])
      expect(await dropFile(target)).toEqual({ over: true, effect: 'none', drop: true })
    expect(await dropFile(main.getByTestId('block-text').filter({ hasText: 'After' }))).toEqual({ over: true, effect: 'copy', drop: true })
    // Its bytes are no PNG: the binary refuses it, and the note keeps its blocks.
    await expect(page.getByRole('alert').filter({ hasText: 'x.png cannot be attached' })).toBeVisible()
    await expect(main.getByTestId('upload-placeholder')).toHaveCount(0)
    expect(page.url()).toBe(at)

    // At rest: the image only. A click on it: the fields; a click elsewhere: gone.
    const fields = block.locator('input')
    await expect(fields).toHaveCount(0)
    await block.locator('img').click()
    await expect(block).toBeFocused()
    await expect(block.getByRole('textbox', { name: 'URL' })).toHaveValue('../attachments/photo.png')
    await expect(block.getByRole('textbox', { name: 'Alt text' })).toHaveValue('A cat')
    await expect(block.getByRole('checkbox', { name: 'Decorative image (no alt text)' })).toBeVisible()
    const before = main.getByTestId('block-text').filter({ hasText: 'Before' })
    await before.click()
    await expect(fields).toHaveCount(0)

    // Keyboard only: ↓ from the line above focuses the block's root (a ring), ⌘/ opens the block
    // menu, Edit puts the caret in alt text, Tab reaches the other fields.
    await page.keyboard.press('End')
    await page.keyboard.press('ArrowDown')
    await expect(block).toBeFocused()
    await expect(block).toHaveAccessibleName('A cat')
    expect(await block.evaluate(el => getComputedStyle(el).outlineStyle)).toBe('solid')
    await page.keyboard.press('ControlOrMeta+/')
    const menu = page.getByRole('listbox', { name: 'Block actions' })
    await expect(menu.getByRole('option').first()).toHaveText('Edit')
    await page.keyboard.press('Enter')
    const altText = block.getByRole('textbox', { name: 'Alt text' })
    await expect(altText).toBeFocused()
    await page.keyboard.press('Shift+Tab')
    await expect(block.getByRole('textbox', { name: 'URL' })).toBeFocused()
    await page.keyboard.press('Tab')
    await page.keyboard.press('Tab')
    await expect(block.getByRole('checkbox', { name: 'Decorative image (no alt text)' })).toBeFocused()

    // A missing alt text is help text, not an error.
    await altText.fill('')
    await expect(block.getByText('Describe the image, or mark it decorative.')).toBeVisible()
    await expect(altText).not.toHaveAttribute('aria-invalid', /./)
    await altText.fill('A cat')

    // Enter on the focused root: an empty line below, the alt text kept.
    await block.locator('img').click()
    await page.keyboard.press('Enter')
    const below = main.locator('.block:has([data-testid="image-block"]) + .block [contenteditable]')
    await expect(below).toBeFocused()
    await expect(below).toHaveText('')
    await expect(block).toHaveAccessibleName('A cat')

    // ↑ / ↓ from the root reach the neighbours; Backspace deletes the block.
    await page.keyboard.press('ArrowUp')
    await expect(block).toBeFocused()
    await page.keyboard.press('ArrowUp')
    await expect(before).toBeFocused()
    await page.keyboard.press('End')
    await page.keyboard.press('ArrowDown')
    await expect(block).toBeFocused()
    await page.keyboard.press('ArrowDown')
    await expect(below).toBeFocused()
    await page.keyboard.press('ArrowUp')
    await page.keyboard.press('Backspace')
    await expect(main.getByTestId('image-block')).toHaveCount(0)
    await expect.poll(() => readFileSync(path.join(vault, 'guides/image.md'), 'utf8')).not.toContain('A cat')
  }
  finally {
    await instance.stop()
  }
})
