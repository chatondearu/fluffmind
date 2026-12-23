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
/** A right-click or a touch long press on `field` is the browser's: the line's file menu stays shut. */
async function expectNoFileMenu (page: Page, field: Locator) {
  const native = await field.evaluate(el => el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })))
  expect(native).toBe(true)
  await field.dispatchEvent('pointerdown', { pointerType: 'touch' })
  // Longer than the context menu's long-press delay (700 ms).
  await page.waitForTimeout(1000)
  await expect(page.getByRole('menu')).toHaveCount(0)
  await field.dispatchEvent('pointerup', { pointerType: 'touch' })
}

function pasteFile (loc: Locator,file: { name: string, type: string, bytes?: number[], size?: number }) {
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

    // Links: files resolve by the attachment rules and open in a new tab with ⌘/Ctrl (a plain
    // click is the media page: tree-move.spec.ts), a note link still opens the note.
    const line = page.getByTestId('block-text').filter({ hasText: 'Links:' })
    await expect(line.getByTestId('attachment-link')).toHaveText(['spec.pdf', 'photo.png', 'spec', 'evil.svg'])
    await expect(line.getByTestId('attachment-link').nth(1)).toHaveAttribute('href', '/api/attachments/attachments/photo.png?vault=handbook')
    await expect(line.getByTestId('attachment-link').nth(2)).toHaveAttribute('href', SPEC)
    await expect(line.getByTestId('attachment-unresolved')).toHaveText('../../etc/passwd.pdf')
    await expect(line.getByTestId('attachment-unresolved')).not.toHaveAttribute('href', /./)
    // A ⌘/Ctrl-click opens a background tab: a context `page`, not this page's `popup`.
    const photo = page.context().waitForEvent('page')
    await line.getByTestId('attachment-link').nth(1).click({ modifiers: ['ControlOrMeta'] })
    const photoTab = await photo
    await expect(photoTab).toHaveURL(`${url}/api/attachments/attachments/photo.png?vault=handbook`)
    await photoTab.close()

    // An SVG opened as a page: its CSP sandbox runs no script, no handler (no dialog at all).
    const dialogs: string[] = []
    page.context().on('dialog', (d) => {
      dialogs.push(d.message())
      void d.dismiss()
    })
    const svg = page.context().waitForEvent('page')
    await line.getByTestId('attachment-link').nth(3).click({ modifiers: ['ControlOrMeta'] })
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
    await expect(confirm).toContainText('It goes to Recently deleted')
    // Too large for the trash (a faked 413): a second confirm offers "Delete permanently".
    const sent: unknown[] = []
    await page.route(`**${SPEC.split('?')[0]}*`, async (route) => {
      if (route.request().method() !== 'DELETE') return route.continue()
      sent.push(route.request().postDataJSON())
      if (sent.length === 1) return route.fulfill({ status: 413, json: { error: 'too large', reason: 'too-large-for-trash' } })
      return route.continue()
    })
    await confirm.getByRole('button', { name: 'Delete file' }).click()
    await page.getByRole('dialog', { name: 'Delete permanently?' }).getByRole('button', { name: 'Delete permanently' }).click()
    await expect.poll(() => sent).toEqual([{}, { permanent: true }])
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

test('attachments: paste, drop and Attach file upload into the note\'s attachments/; a reader cannot; size and type refused (cards A4, MR3)', async ({ page, browser }) => {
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
    // Uploads go next to the note (ADR-029 § 1): `guides/attachments/`.
    const img = (file: string) => main.locator(`img[src="/api/attachments/guides/attachments/${file}?vault=handbook"]`)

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
    const pasted = main.locator('img[src^="/api/attachments/guides/attachments/pasted-"]')
    await expect(pasted).toHaveJSProperty('naturalWidth', 1)
    const pasteMs = Date.now() - started
    test.info().annotations.push({ type: 'paste to image', description: `${pasteMs} ms` })
    expect(pasteMs).toBeLessThan(2000)

    // Drop a PDF on "Second": its name is sanitized; it is a link line, shown as a chip.
    await page.getByTestId('block-text').filter({ hasText: 'Second' }).evaluate((el, bytes) => {
      const dt = new DataTransfer()
      dt.items.add(new File([new Uint8Array(bytes)], 'Spec sheet.pdf', { type: 'application/pdf' }))
      el.dispatchEvent(new DragEvent('dragover', { dataTransfer: dt, bubbles: true, cancelable: true }))
      el.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true }))
    }, [...Buffer.from(PDF)])
    await expect(page.getByTestId('attachment-chip')).toContainText('Spec-sheet.pdf')

    // The top bar's button opens the file picker.
    const chooser = page.waitForEvent('filechooser')
    await page.getByRole('button', { name: 'Attach file' }).click()
    await (await chooser).setFiles({ name: 'photo.png', mimeType: 'image/png', buffer: PNG })
    await expect(img('photo.png')).toHaveJSProperty('naturalWidth', 1)

    // The note on disk: one note-relative line per file (an image embed, a link for the PDF); the
    // files byte for byte (Q6).
    const note = path.join(vault, 'guides/upload.md')
    await expect.poll(() => readFileSync(note, 'utf8').match(/^!?\[[^\]]*\]\(attachments\//gm)?.length ?? 0).toBe(3)
    const saved = readFileSync(note, 'utf8')
    const name = /^!\[\]\(attachments\/(pasted-\d{8}-\d{6}\.png)\)$/m.exec(saved)?.[1]
    expect(name, saved).toBeTruthy()
    expect(saved).toMatch(/^\[Spec-sheet\.pdf\]\(attachments\/Spec-sheet\.pdf\)$/m)
    expect(saved).toMatch(/^!\[\]\(attachments\/photo\.png\)$/m)
    expect(readFileSync(path.join(vault, 'guides/attachments', name!)).equals(PNG)).toBe(true)
    expect(readFileSync(path.join(vault, 'guides/attachments/photo.png')).equals(PNG)).toBe(true)
    expect(readFileSync(path.join(vault, 'guides/attachments/Spec-sheet.pdf'), 'utf8')).toBe(PDF)

    // After a reload, from the saved lines.
    await page.reload()
    await expect(img(name!)).toHaveJSProperty('naturalWidth', 1)
    await expect(img('photo.png')).toHaveJSProperty('naturalWidth', 1)
    await expect(page.getByTestId('attachment-chip')).toContainText('Spec-sheet.pdf')

    // Over 25 MiB: refused before sending; HTML named `.png`: the binary's 415. Each says why.
    await first.click()
    await pasteFile(first, { name: 'big.png', type: 'image/png', size: 25 * 1024 * 1024 + 1 })
    await expect(page.getByRole('alert').filter({ hasText: 'big.png is too large: files up to 25 MB.' })).toBeVisible()
    await pasteFile(first, { name: 'fake.png', type: 'image/png', bytes: [...Buffer.from(HTML_PNG)] })
    await expect(page.getByRole('alert').filter({ hasText: 'fake.png cannot be attached' })).toBeVisible()
    await expect(page.getByTestId('upload-placeholder')).toHaveCount(0)
    expect(existsSync(path.join(vault, 'guides/attachments/big.png'))).toBe(false)
    expect(existsSync(path.join(vault, 'guides/attachments/fake.png'))).toBe(false)

    // A read member sees the files, has no way to add one, and the binary refuses it (403).
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      await signIn(readerPage.request, url, READER)
      await readerPage.goto(`${url}/v/handbook/n/guides/upload`)
      await expect(readerPage.getByRole('main').locator('img[src="/api/attachments/guides/attachments/photo.png?vault=handbook"]')).toHaveJSProperty('naturalWidth', 1)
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

    // At rest: the image only. Focus in it: the fields (a click on the image opens its media
    // page, card inline-file-link-alt-click); a click elsewhere: gone.
    const fields = block.locator('input')
    await expect(fields).toHaveCount(0)
    await block.focus()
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
    await block.focus()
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

    // A web image (no vault file) is still focused by a click: its fields, the page stays.
    const webSrc = `${url}/api/attachments/attachments/photo.png?vault=handbook`
    writeFileSync(path.join(vault, 'guides/web.md'), `# Web\n\n![A web cat](${webSrc})\n`)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/web?vault=handbook`)).status()).toBe(200)
    await page.goto(`${url}/v/handbook/n/guides/web`)
    const web = main.getByTestId('image-block')
    await expect(web.locator('img')).toHaveJSProperty('naturalWidth', 1)
    await expect(web.locator('img')).not.toHaveAttribute('data-vault-file')
    await web.locator('img').click()
    await expect(web).toBeFocused()
    await expect(web.getByRole('textbox', { name: 'Alt text' })).toHaveValue('A web cat')
    await expect(page).toHaveURL(`${url}/v/handbook/n/guides/web`)
  }
  finally {
    await instance.stop()
  }
})

const CHIP_NOTE = '# Acme\n\nIntro\n\n[[spec.pdf]]\n\n[spec](../files/spec.pdf)\n\nSee [[spec.pdf]] and [spec](../files/spec.pdf) inline.\n\nEnd\n'

test('attachments: files dropped next to the note, images inline, other files as chips; the chip\'s keys and menu (card MR3)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-attachments-chips')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    mkdirSync(path.join(vault, 'files'), { recursive: true })
    mkdirSync(path.join(vault, 'clients'), { recursive: true })
    writeFileSync(path.join(vault, 'files/spec.pdf'), PDF)
    writeFileSync(path.join(vault, 'clients/acme.md'), CHIP_NOTE)
    await signIn(page.request, url, ADMIN)
    await addReader(page.request, url)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments.length).toBe(1)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/clients/acme?vault=handbook`)).status()).toBe(200)

    await page.goto(`${url}/v/handbook/n/clients/acme`)
    const main = page.getByRole('main')
    const spec = '/api/attachments/files/spec.pdf?vault=handbook'

    // Hand-written links alone on a line are chips (name and size, a link to the file in a new
    // tab); the same links in a sentence stay inline links.
    const chips = main.getByTestId('attachment-chip')
    await expect(chips).toHaveCount(2)
    await expect(chips.first()).toHaveAccessibleName(/^spec\.pdf, \d+\s?B$/)
    await expect(chips.nth(1)).toHaveAccessibleName(/^spec, \d+\s?B$/)
    for (const chip of [chips.first(), chips.nth(1)]) {
      await expect(chip).toHaveAttribute('href', spec)
      await expect(chip).toHaveAttribute('target', '_blank')
      await expect(chip).toHaveAttribute('rel', 'noopener noreferrer')
    }
    const sentence = main.getByTestId('block-text').filter({ hasText: 'inline.' })
    await expect(sentence.getByTestId('attachment-link')).toHaveText(['spec.pdf', 'spec'])

    // A reader: chips that open, no focusable line, no block menu, no Delete file.
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      await signIn(readerPage.request, url, READER)
      await readerPage.goto(`${url}/v/handbook/n/clients/acme`)
      await expect(readerPage.getByTestId('attachment-chip').first()).toHaveAttribute('href', spec)
      await expect(readerPage.getByRole('group', { name: /^File:/ })).toHaveCount(0)
      await expect(readerPage.getByText('Delete file')).toHaveCount(0)
    }
    finally {
      await reader.close()
    }

    // Drop an image and a PDF on "Intro": both in `clients/attachments/`, an image line (no field
    // shown) and a link line (a chip); the hand-written lines keep their bytes.
    await main.getByTestId('block-text').filter({ hasText: 'Intro' }).evaluate((el, bytes) => {
      const dt = new DataTransfer()
      dt.items.add(new File([new Uint8Array(bytes.png)], 'photo.png', { type: 'image/png' }))
      dt.items.add(new File([new Uint8Array(bytes.pdf)], 'Quote.pdf', { type: 'application/pdf' }))
      el.dispatchEvent(new DragEvent('dragover', { dataTransfer: dt, bubbles: true, cancelable: true }))
      el.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true }))
    }, { png: [...PNG], pdf: [...Buffer.from(PDF)] })
    // The dropped image's block (a pasted one comes below).
    const image = main.getByTestId('image-block').filter({ has: page.locator('img[src*="/clients/attachments/photo.png"]') })
    await expect(image.locator('img')).toHaveJSProperty('naturalWidth', 1)
    await expect(image.locator('input')).toHaveCount(0)
    const quote = chips.filter({ hasText: 'Quote.pdf' })
    await expect(quote).toHaveAttribute('href', '/api/attachments/clients/attachments/Quote.pdf?vault=handbook')
    await expect(quote).toHaveAccessibleName(/^Quote\.pdf, \d+\s?B$/)
    const note = path.join(vault, 'clients/acme.md')
    const dropped = CHIP_NOTE.replace('Intro\n\n', 'Intro\n\n![](attachments/photo.png)\n\n[Quote.pdf](attachments/Quote.pdf)\n\n')
    await expect.poll(() => readFileSync(note, 'utf8')).toBe(dropped)
    expect(readFileSync(path.join(vault, 'clients/attachments/photo.png')).equals(PNG)).toBe(true)
    expect(readFileSync(path.join(vault, 'clients/attachments/Quote.pdf'), 'utf8')).toBe(PDF)

    // Paste a screenshot on "End": an image line, next to the note too.
    const end = main.getByTestId('block-text').filter({ hasText: 'End' })
    await end.click()
    await pasteFile(end, { name: 'image.png', type: 'image/png', bytes: [...PNG] })
    await expect(main.locator('img[src^="/api/attachments/clients/attachments/pasted-"]')).toHaveJSProperty('naturalWidth', 1)
    await expect.poll(() => readFileSync(note, 'utf8')).toMatch(/^End\n\n!\[\]\(attachments\/pasted-\d{8}-\d{6}\.png\)\n$/m)

    // Keyboard only: ↓ from "Intro" reaches the image, then the chip's line (a ring).
    const quoteBlock = main.getByTestId('file-block').filter({ hasText: 'Quote.pdf' })
    await main.getByTestId('block-text').filter({ hasText: 'Intro' }).click()
    await page.keyboard.press('End')
    await page.keyboard.press('ArrowDown')
    await expect(image).toBeFocused()
    await page.keyboard.press('ArrowDown')
    await expect(quoteBlock).toBeFocused()
    await expect(quoteBlock).toHaveAccessibleName('File: Quote.pdf')
    expect(await quoteBlock.evaluate(el => getComputedStyle(el).outlineStyle)).toBe('solid')

    // ⌘/: the block menu, Edit, "Embed" (MR4), "Delete file" and "Delete block"; Esc closes it.
    await page.keyboard.press('ControlOrMeta+/')
    const menu = page.getByRole('listbox', { name: 'Block actions' })
    await expect(menu.getByRole('option')).toHaveText([/^Edit/, /^Embed/, /^Delete file/, /^Delete block/])
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
    await expect(quoteBlock).toBeFocused()

    // Enter: an empty line below; ↑ / ↓ reach the neighbours.
    await page.keyboard.press('Enter')
    // `has` is matched inside each `.block`: its locator starts at `page` (`main` is outside).
    const quoteLine = main.locator('.block', { has: page.getByTestId('file-block').filter({ hasText: 'Quote.pdf' }) })
    const below = quoteLine.locator('xpath=following-sibling::div[1]').locator('[contenteditable]')
    await expect(below).toBeFocused()
    await expect(below).toHaveText('')
    await page.keyboard.press('ArrowUp')
    await expect(quoteBlock).toBeFocused()
    await page.keyboard.press('ArrowUp')
    await expect(image).toBeFocused()
    await page.keyboard.press('ArrowDown')
    await expect(quoteBlock).toBeFocused()
    await page.keyboard.press('ArrowDown')
    await expect(below).toBeFocused()
    await page.keyboard.press('ArrowUp')
    await expect(quoteBlock).toBeFocused()

    // Tab then ⌘/Ctrl+Enter on the link: the file in a new tab (Enter alone is the media page).
    // Headless Chromium has no PDF viewer (a download, the tab may stay `about:blank`): the new
    // tab's request is the check.
    await page.keyboard.press('Tab')
    await expect(quote).toBeFocused()
    const popup = page.context().waitForEvent('page')
    const opened = page.context().waitForEvent('request', r => r.url() === `${url}/api/attachments/clients/attachments/Quote.pdf?vault=handbook`)
    await page.keyboard.press('ControlOrMeta+Enter')
    const tab = await popup
    await opened
    await tab.close()
    await page.bringToFront()

    // Back on the line, Backspace deletes the block; the file stays.
    await page.keyboard.press('Shift+Tab')
    await expect(quoteBlock).toBeFocused()
    await page.keyboard.press('Backspace')
    await expect(quoteBlock).toHaveCount(0)
    await expect.poll(() => readFileSync(note, 'utf8')).not.toContain('Quote.pdf')
    expect(existsSync(path.join(vault, 'clients/attachments/Quote.pdf'))).toBe(true)

    // "Delete file" asks first, then the file goes and its chips show it missing.
    await main.getByTestId('file-block').first().focus()
    await page.keyboard.press('ControlOrMeta+/')
    await expect(menu.getByRole('option').nth(2)).toHaveText('Delete file')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Enter')
    const confirm = page.getByRole('dialog', { name: 'Delete this file?' })
    await confirm.getByRole('button', { name: 'Delete file' }).click()
    await expect(main.getByTestId('attachment-chip').filter({ hasText: 'File not found' })).toHaveCount(2)
    expect((await page.request.get(`${url}${spec}`)).status()).toBe(404)
  }
  finally {
    await instance.stop()
  }
})

const EMBED_NOTE = '# Acme\n\nIntro\n\n[x.pdf](attachments/x.pdf)\n\n[[photo.png]]\n\n![[photo.png|300]]\n\nEnd\n'

test('attachments: embed or link, the chip\'s Edit, /embed, /image and /media (card MR4)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-attachments-embed')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    mkdirSync(path.join(vault, 'clients/attachments'), { recursive: true })
    mkdirSync(path.join(vault, 'assets'), { recursive: true })
    writeFileSync(path.join(vault, 'clients/attachments/x.pdf'), PDF)
    writeFileSync(path.join(vault, 'clients/attachments/photo.png'), PNG)
    writeFileSync(path.join(vault, 'assets/diagram.png'), PNG)
    writeFileSync(path.join(vault, 'clients/acme.md'), EMBED_NOTE)
    await signIn(page.request, url, ADMIN)
    await addReader(page.request, url)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/attachments?vault=handbook`)).json()).attachments.length).toBe(3)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/clients/acme?vault=handbook`)).status()).toBe(200)

    await page.goto(`${url}/v/handbook/n/clients/acme`)
    const main = page.getByRole('main')
    const note = path.join(vault, 'clients/acme.md')
    const xChip = main.getByTestId('file-block').filter({ hasText: 'x.pdf' })
    await expect(xChip.getByTestId('attachment-chip')).toHaveAccessibleName(/^x\.pdf, \d+\s?B$/)

    // Keyboard only: the line, its link, then its `⋯`; "Show as embed" adds the `!` and nothing else.
    await xChip.focus()
    await page.keyboard.press('Tab')
    await page.keyboard.press('Tab')
    const more = page.getByRole('button', { name: 'Actions for x.pdf' })
    await expect(more).toBeFocused()
    await page.keyboard.press('Enter')
    const moreMenu = page.getByRole('menu', { name: 'Actions for x.pdf' })
    await expect(moreMenu.getByRole('menuitem')).toHaveText(['Edit', 'Show as embed', 'Open', 'Delete file'])
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Enter')
    const embedded = EMBED_NOTE.replace('[x.pdf](', '![x.pdf](')
    await expect.poll(() => readFileSync(note, 'utf8')).toBe(embedded)
    // Headless Chromium has no PDF viewer: the attachment card, in an image line that has the focus.
    const xEmbed = main.getByTestId('image-block').filter({ has: page.locator('.attachment-card') })
    await expect(xEmbed).toBeFocused()
    await expect(xChip).toHaveCount(0)

    // ⌘/ on the embed: "Turn into" lists only "Link"; back to the same bytes, the chip focused.
    await page.keyboard.press('ControlOrMeta+/')
    const blockMenu = page.getByRole('listbox', { name: 'Block actions' })
    await expect(blockMenu.getByRole('option')).toHaveText([/^Edit/, /^Link/, /^Delete file/, /^Delete block/])
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Enter')
    await expect.poll(() => readFileSync(note, 'utf8')).toBe(EMBED_NOTE)
    await expect(xChip).toBeFocused()

    // A sized embed has no "Show as link" (its right-click menu).
    const sized = main.getByTestId('image-block').filter({ has: page.locator('img[width="300"]') })
    await sized.click({ button: 'right' })
    await expect(page.getByRole('menu', { name: 'Actions for photo.png' }).getByRole('menuitem')).toHaveText(['Edit', 'Open', 'Delete file'])
    await page.keyboard.press('Escape')

    // The image's fields keep the browser's own menu too.
    await sized.focus()
    await expectNoFileMenu(page, sized.locator('input[data-field="url"]'))

    // The chip's Edit: link text and path, written in its own form (a wikilink); hidden on blur.
    const photoChip = main.getByTestId('file-block').nth(1)
    await photoChip.focus()
    await page.keyboard.press('ControlOrMeta+/')
    await expect(blockMenu.getByRole('option').first()).toHaveText('Edit')
    await page.keyboard.press('Enter')
    const linkText = photoChip.getByRole('textbox', { name: 'Link text' })
    await expect(linkText).toBeFocused()
    await expectNoFileMenu(page, linkText)
    await linkText.fill('The photo')
    await photoChip.getByRole('textbox', { name: 'Path' }).fill('attachments/photo.png')
    await expect.poll(() => readFileSync(note, 'utf8')).toBe(EMBED_NOTE.replace('[[photo.png]]\n', '[[attachments/photo.png|The photo]]\n'))
    await main.getByTestId('block-text').filter({ hasText: 'Intro' }).click()
    await expect(photoChip.locator('input')).toHaveCount(0)
    await expect(photoChip.getByTestId('attachment-chip')).toHaveAccessibleName(/^The photo, \d+\s?B$/)

    // `/embed` on an empty line: the palette's files (the note's folder first), fuzzy; a
    // note-relative image line, shown.
    const end = main.getByTestId('block-text').filter({ hasText: 'End' })
    await end.click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/embed')
    await expect(page.getByRole('listbox', { name: 'Insert block' }).getByRole('option')).toHaveText([/^Embed a file/])
    await page.keyboard.press('Enter')
    const picker = page.getByRole('combobox', { name: 'Embed which file?' })
    await expect(picker).toBeFocused()
    await expect(page.getByRole('option')).toHaveText([/^photo\.png/, /^x\.pdf/, /^diagram\.png/])
    await picker.fill('diag')
    await expect(page.getByRole('option')).toHaveText([/^diagram\.png/])
    await page.keyboard.press('Enter')
    await expect(main.locator('img[src*="/api/attachments/assets/diagram.png"]')).toHaveJSProperty('naturalWidth', 1)
    await expect.poll(() => readFileSync(note, 'utf8')).toContain('End\n\n![](../assets/diagram.png)\n')

    // `/image` asks for images only; `/media` takes a PDF, which becomes a chip line.
    await end.click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/image')
    let chooser = page.waitForEvent('filechooser')
    await page.keyboard.press('Enter')
    const image = await chooser
    expect(await image.element().getAttribute('accept')).toBe('.png,.jpg,.jpeg,.gif,.webp,.avif,.svg')
    // A chooser left open blocks the next one: settle it (an image line).
    await image.setFiles({ name: 'pic.png', mimeType: 'image/png', buffer: PNG })
    await expect.poll(() => readFileSync(note, 'utf8')).toContain('![](attachments/pic.png)')
    await end.click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/media')
    chooser = page.waitForEvent('filechooser')
    await page.keyboard.press('Enter')
    const media = await chooser
    expect(await media.element().getAttribute('accept')).toContain('.pdf')
    await media.setFiles({ name: 'Quote.pdf', mimeType: 'application/pdf', buffer: Buffer.from(PDF) })
    await expect(main.getByTestId('attachment-chip').filter({ hasText: 'Quote.pdf' })).toHaveAttribute('href', '/api/attachments/clients/attachments/Quote.pdf?vault=handbook')
    await expect.poll(() => readFileSync(note, 'utf8')).toContain('[Quote.pdf](attachments/Quote.pdf)')

    // A reader: Open only.
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      await signIn(readerPage.request, url, READER)
      await readerPage.goto(`${url}/v/handbook/n/clients/acme`)
      await readerPage.getByTestId('file-block').filter({ hasText: 'x.pdf' }).click({ button: 'right' })
      await expect(readerPage.getByRole('menu', { name: 'Actions for x.pdf' }).getByRole('menuitem')).toHaveText(['Open'])
    }
    finally {
      await reader.close()
    }
  }
  finally {
    await instance.stop()
  }
})
