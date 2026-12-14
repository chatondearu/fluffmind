// The Markdown source view (#276, ADR-030): CodeMirror in a note's and a board's Markdown mode,
// loaded only when that mode opens. Not a parity item: the prototype's Markdown mode is a textarea.
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import type { Page } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const NOTE = `---
title: Source view
tags: [ops]
---
# Source view

See [[guides/onboarding]] and #ops.

\`\`\`ts
const answer: number = 42
\`\`\`
`

/** Whether the page has fetched the CodeMirror chunk (the one drawing the search panel). */
function watchEditorChunk (page: Page) {
  const seen = { editor: false }
  page.on('response', async (res) => {
    if (!/\/_nuxt\/.+\.js$/.test(res.url())) return
    if ((await res.text().catch(() => '')).includes('cm-search-panel')) seen.editor = true
  })
  return seen
}

/** CodeMirror chunks the page fetched: any CodeMirror / Lezer code, and the source view's own. */
function watchChunks (page: Page) {
  const seen = { codemirror: false, editor: false }
  page.on('response', async (res) => {
    if (!/\/_nuxt\/.+\.js$/.test(res.url())) return
    const body = await res.text().catch(() => '')
    // @lezer/common's error text: in every CodeMirror / Lezer chunk the app has.
    if (body.includes('No such node type')) seen.codemirror = true
    if (body.includes('cm-search-panel')) seen.editor = true
  })
  return seen
}

test('fenced code blocks in Blocks mode are highlighted, numbered at ≥ 768px, plain while edited (#277)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.slow() // four notes, a 2 000-line one among them
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-code-blocks')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const dir = path.join(out, 'vaults/handbook/guides')
    writeFileSync(path.join(dir, 'plain.md'), '# Plain\n\nNo code here.\n')
    const code = path.join(dir, 'code.md')
    writeFileSync(code, '# Code\n\nSome code:\n\n```ts\nconst a = 1\nconst b = 2\nconst c = a + b\n```\n')
    for (const id of ['plain', 'code'])
      await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/guides/${id}?vault=handbook`)).status()).toBe(200)

    // A Blocks page without a fence loads no CodeMirror or Lezer code.
    const chunks = watchChunks(page)
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto(`${instance.url}/v/handbook/n/guides/plain`)
    await expect(page.getByRole('main').getByText('No code here.')).toBeVisible()
    await page.waitForLoadState('load')
    expect(chunks.codemirror).toBe(false)

    // With a fence: the highlighter, not the source view; coloured, lines 1–3 numbered.
    await page.goto(`${instance.url}/v/handbook/n/guides/code`)
    const block = page.getByTestId('code-block')
    await expect(block.locator('.code-layer')).toBeVisible()
    await expect(block.locator('.syntax-keyword').first()).toHaveText('const')
    await expect(block.locator('.code-number')).toHaveText(['1', '2', '3'])
    expect(chunks.editor).toBe(false)

    // Below 768px: no line numbers.
    await page.setViewportSize({ width: 375, height: 812 })
    await expect(block.locator('.code-number').first()).toBeHidden()
    await expect(block.locator('.syntax-keyword').first()).toBeVisible()
    await page.setViewportSize({ width: 1440, height: 900 })

    // Focused: today's plain editing; typed text is highlighted once focus leaves, and saved.
    const text = block.getByRole('textbox')
    await text.click()
    await expect(block.locator('.code-layer')).toHaveCount(0)
    await page.keyboard.press('ControlOrMeta+End')
    await page.keyboard.type(' // sum')
    await page.getByRole('main').getByText('Some code:').click()
    await expect(block.locator('.code-layer')).toContainText('const c = a + b // sum')
    await expect(block.locator('.syntax-comment')).toHaveText('// sum')
    await expect.poll(() => readFileSync(code, 'utf8')).toBe('# Code\n\nSome code:\n\n```ts\nconst a = 1\nconst b = 2\nconst c = a + b // sum\n```\n')

    // Typing a 10th line keeps the text where it was (the gutter keeps its focus-time width).
    const textLeft = () => text.evaluate((el) => {
      const range = document.createRange()
      range.selectNodeContents(el)
      return range.getClientRects()[0]!.left
    })
    const nine = Array.from({ length: 9 }, (_, i) => `const n${i} = ${i}`).join('\n')
    writeFileSync(path.join(dir, 'nine.md'), `# Nine\n\nNine lines:\n\n\`\`\`ts\n${nine}\n\`\`\`\n`)
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/guides/nine?vault=handbook`)).status()).toBe(200)
    await page.goto(`${instance.url}/v/handbook/n/guides/nine`)
    await expect(block.locator('.code-number')).toHaveCount(9)
    await text.click()
    const before = await textLeft()
    await page.keyboard.press('ControlOrMeta+End')
    await page.keyboard.press('Shift+Enter')
    await page.keyboard.type('const n9 = 9')
    expect(await textLeft()).toBe(before)
    await page.getByRole('main').getByText('Nine lines:').click()
    await expect(block.locator('.code-number')).toHaveCount(10)

    // A 2 000-line fence: highlighted and numbered, and typing in it stays responsive.
    const long = Array.from({ length: 2000 }, (_, i) => `const n${i}: number = ${i} // line ${i}`).join('\n')
    writeFileSync(path.join(dir, 'long.md'), `# Long\n\nLong code:\n\n\`\`\`ts\n${long}\n\`\`\`\n`)
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/guides/long?vault=handbook`)).status()).toBe(200)
    let start = Date.now()
    await page.goto(`${instance.url}/v/handbook/n/guides/long`)
    await expect(block.locator('.code-number')).toHaveCount(2000, { timeout: 15_000 })
    const shown = Date.now() - start
    await text.click()
    await page.keyboard.press('ControlOrMeta+End')
    start = Date.now()
    await page.keyboard.type(' ok')
    const typed = Date.now() - start
    start = Date.now()
    await page.getByRole('main').getByText('Long code:').click()
    await expect(block.locator('.code-layer')).toContainText('// line 1999 ok')
    const rehighlighted = Date.now() - start
    test.info().annotations.push({ type: 'code-block-2000-lines', description: `load→highlighted ${shown} ms, 3 keys ${typed} ms, blur→highlighted ${rehighlighted} ms` })
    // Generous bounds (CI machines are slow); the measured values go in the card.
    expect(typed).toBeLessThan(3000)
    expect(rehighlighted).toBeLessThan(5000)
  }
  finally {
    await instance.stop()
  }
})

test('wikilinks open from the source view: modifier clicks and ⌘Enter, notes and boards', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-source-links')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const vault = path.join(out, 'vaults/handbook')
    writeFileSync(path.join(vault, 'guides/links.md'), '# Links\n\nSee [[guides/onboarding|the guide]], [[guides/fresh-note]] and [[brand-new]].\n\n```bash\nif [[ fenced ]]; then :; fi\n```\n')
    writeFileSync(path.join(vault, 'links-board.md'), '---\nkanban-plugin: basic\n---\n\n## To do\n\n- [ ] Read [[guides/onboarding]]\n')
    for (const id of ['guides/links', 'links-board'])
      await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/${id}?vault=handbook`)).status()).toBe(200)

    await page.setViewportSize({ width: 1440, height: 900 })
    const home = `${instance.url}/v/handbook/n/guides/links`
    await page.goto(home)
    await expect(page.getByRole('main').getByText('See')).toBeVisible()
    await page.keyboard.press('ControlOrMeta+Shift+M')
    const source = page.getByRole('textbox', { name: 'Markdown source of Links' })
    const guide = page.locator('.cm-wikilink', { hasText: 'onboarding' }).first()
    await expect(guide).toBeVisible()

    // A plain click places the caret, nothing opens; a `[[…]]` in code is never a link.
    await guide.click()
    await expect(source).toBeFocused()
    await expect(page).toHaveURL(home)
    await page.locator('.cm-wikilink', { hasText: 'fenced' }).first().click({ modifiers: ['ControlOrMeta'] })
    await page.waitForTimeout(500)
    await expect(page).toHaveURL(home)
    expect((await page.request.get(`${instance.url}/api/notes/fenced?vault=handbook`)).status()).toBe(404)
    await guide.click()

    // ⌘Enter on the link under the caret opens it in place.
    await page.keyboard.press('ControlOrMeta+Enter')
    await expect(page).toHaveURL(`${instance.url}/v/handbook/n/guides/onboarding`)
    await page.goto(home)

    // ⌘-click: in place; ⌘⇧-click: a new tab; Alt-click: the right pane.
    await guide.click({ modifiers: ['ControlOrMeta'] })
    await expect(page).toHaveURL(`${instance.url}/v/handbook/n/guides/onboarding`)
    await page.goto(home)
    const tabs = page.getByRole('navigation', { name: 'Open notes' })
    // Count once the strip shows this note's tab (it renders after the page).
    await expect(tabs.getByRole('link', { name: 'Links' })).toBeVisible()
    const before = await tabs.getByRole('link').count()
    await guide.click({ modifiers: ['ControlOrMeta', 'Shift'] })
    await expect(page).toHaveURL(`${instance.url}/v/handbook/n/guides/onboarding`)
    await expect(tabs.getByRole('link')).toHaveCount(before + 1)
    await page.goto(home)
    await guide.click({ modifiers: ['Alt'] })
    await expect(page.locator('section[data-pane="1"]')).toBeVisible()
    await expect(page).toHaveURL(new RegExp(`^${home}`))

    // A path that matches nothing creates nothing (wikilink-path-forms L3b). A bare name still does.
    await page.locator('.cm-wikilink', { hasText: 'fresh-note' }).first().click({ modifiers: ['ControlOrMeta'] })
    await expect(page.getByRole('alert')).toContainText('No note at guides/fresh-note.')
    await expect(page).toHaveURL(home)
    expect((await page.request.get(`${instance.url}/api/notes/guides/fresh-note?vault=handbook`)).status()).toBe(404)
    await page.locator('.cm-wikilink', { hasText: 'brand-new' }).first().click({ modifiers: ['ControlOrMeta'] })
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/brand-new?vault=handbook`)).status()).toBe(200)

    // A board's Markdown mode too.
    await page.goto(`${instance.url}/v/handbook/n/links-board`)
    await page.locator('.cm-wikilink', { hasText: 'onboarding' }).first().click({ modifiers: ['ControlOrMeta'] })
    await expect(page).toHaveURL(`${instance.url}/v/handbook/n/guides/onboarding`)
  }
  finally {
    await instance.stop()
  }
})

test('`[[` in the source view picks a note or a file in the palette, notes and boards', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-source-pick')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const vault = path.join(out, 'vaults/handbook')
    const note = path.join(vault, 'guides/pick.md')
    const boardFile = path.join(vault, 'pick-board.md')
    writeFileSync(note, '# Pick\n\nStart\n')
    writeFileSync(boardFile, '---\nkanban-plugin: basic\n---\n\n## To do\n\n- [ ] Card\n')
    writeFileSync(path.join(vault, 'guides/pic.png'), Buffer.from('89504e470d0a1a0a0000000d49484452', 'hex'))
    for (const id of ['guides/pick', 'pick-board'])
      await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/${id}?vault=handbook`)).status()).toBe(200)
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/attachments?vault=handbook`)).text()).toContain('guides/pic.png')

    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto(`${instance.url}/v/handbook/n/guides/pick`)
    await expect(page.getByRole('main').getByText('Start')).toBeVisible()
    await page.keyboard.press('ControlOrMeta+Shift+M')
    const source = page.getByRole('textbox', { name: 'Markdown source of Pick' })
    await expect(page.locator('.cm-editor')).toBeVisible()
    await source.click()
    // The end of the last line (the file ends with a newline).
    await page.keyboard.press('ControlOrMeta+End')
    await page.keyboard.press('ArrowLeft')

    // A note: `[[<id>]]` in place of the `[[`, the caret after it, the focus back in the view.
    const picker = page.getByRole('dialog', { name: 'Link to which note?' })
    await page.keyboard.type(' [[')
    await picker.getByRole('combobox').fill('guides/onboarding')
    await picker.getByRole('option').first().click()
    await expect(source).toBeFocused()
    await page.keyboard.type('!')
    await expect.poll(() => readFileSync(note, 'utf8')).toContain('Start [[guides/onboarding]]!\n')

    // Escape keeps `[[` as typed.
    await page.keyboard.type(' [[')
    await expect(picker).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(picker).toBeHidden()
    await expect(source).toBeFocused()
    await page.keyboard.type('x]]')
    await expect.poll(() => readFileSync(note, 'utf8')).toContain('Start [[guides/onboarding]]! [[x]]\n')

    // A file: `attachmentLink`'s text.
    await page.keyboard.type(' [[')
    await picker.getByRole('combobox').fill('pic')
    await picker.getByRole('option', { name: /^pic\.png/ }).click()
    await expect.poll(() => readFileSync(note, 'utf8')).toContain('Start [[guides/onboarding]]! [[x]] [[pic.png]]\n')

    // A board's Markdown mode too (the mode is the vault's: still Markdown).
    await page.goto(`${instance.url}/v/handbook/n/pick-board`)
    const boardSource = page.getByRole('textbox', { name: /^Markdown source of / })
    await expect(page.locator('.cm-editor')).toBeVisible()
    await boardSource.click()
    await page.keyboard.press('ControlOrMeta+End')
    await page.keyboard.press('ArrowLeft')
    await page.keyboard.type(' [[')
    await picker.getByRole('combobox').fill('guides/onboarding')
    await picker.getByRole('option').first().click()
    await expect.poll(() => readFileSync(boardFile, 'utf8')).toContain('- [ ] Card [[guides/onboarding]]')
  }
  finally {
    await instance.stop()
  }
})

test('a read member opens a source-view link but never creates its note', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-source-links-reader')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    writeFileSync(path.join(out, 'vaults/handbook/guides/links.md'), '# Links\n\nSee [[guides/onboarding]] and [[guides/never-made]].\n')
    // An admin invites a `read` member of Handbook (R5a), accepted outside the page's context.
    const admin = await page.request.post(`${url}/login`, { data: { email: 'ada@example.org', password: TEAM_PASSWORD } })
    expect(admin.status()).toBe(200)
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/guides/links?vault=handbook`)).status()).toBe(200)
    const invite = await page.request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role: 'read' } })
    const { path: link } = await invite.json()
    const accepted = await fetch(`${url}${link}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Reader', email: 'reader@example.org', password: TEAM_PASSWORD }),
    })
    expect(accepted.ok).toBe(true)
    await page.context().clearCookies()
    expect((await page.request.post(`${url}/login`, { data: { email: 'reader@example.org', password: TEAM_PASSWORD } })).status()).toBe(200)

    await page.setViewportSize({ width: 1440, height: 900 })
    const home = `${url}/v/handbook/n/guides/links`
    await page.goto(home)
    await expect(page.getByRole('main').getByText('See')).toBeVisible()
    await page.keyboard.press('ControlOrMeta+Shift+M')
    await expect(page.locator('.cm-editor')).toBeVisible()
    await page.locator('.cm-wikilink', { hasText: 'never-made' }).first().click({ modifiers: ['ControlOrMeta'] })
    await page.waitForTimeout(500)
    await expect(page).toHaveURL(home)
    expect((await page.request.get(`${url}/api/notes/guides/never-made?vault=handbook`)).status()).toBe(404)
    await page.locator('.cm-wikilink', { hasText: 'onboarding' }).first().click({ modifiers: ['ControlOrMeta'] })
    await expect(page).toHaveURL(`${url}/v/handbook/n/guides/onboarding`)
  }
  finally {
    await instance.stop()
  }
})

test('the Markdown mode is a source view: lazy, edits saved, fold, ⌘F, mobile, boards (#276)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-source-view')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const file = path.join(out, 'vaults/handbook/guides/source.md')
    writeFileSync(file, NOTE)
    const read = () => readFileSync(file, 'utf8')
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/guides/source?vault=handbook`)).status()).toBe(200)

    // Rendered (Blocks) mode loads no CodeMirror.
    const chunk = watchEditorChunk(page)
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto(`${instance.url}/v/handbook/n/guides/source`)
    await expect(page.getByRole('main').getByText('See')).toBeVisible()
    // Not `networkidle`: the event stream never idles. The chunk loads only when SourceEditor mounts.
    await page.waitForLoadState('load')
    expect(chunk.editor).toBe(false)

    // ⌘⇧M: the source view, highlighted, with line numbers.
    await page.keyboard.press('ControlOrMeta+Shift+M')
    const source = page.getByRole('textbox', { name: 'Markdown source of Source view' })
    await expect(page.locator('.cm-editor')).toBeVisible()
    await expect.poll(() => chunk.editor).toBe(true)
    await expect(page.locator('.cm-lineNumbers')).toBeVisible()
    // A mark may be cut into several spans by the grammar's own: check the joined text.
    await expect.poll(() => page.locator('.cm-wikilink').allTextContents().then(t => t.join(''))).toContain('[[guides/onboarding]]')
    await expect.poll(() => page.locator('.cm-tag').allTextContents().then(t => t.join(''))).toContain('#ops')
    await expect(page.locator('.cm-fence')).toHaveCount(3)

    // Type, then ⌘⇧M from inside the editor: Rendered shows the edit, the file holds it.
    await source.click()
    await page.keyboard.press('ControlOrMeta+End')
    await page.keyboard.type('Typed in the source.')
    await expect.poll(read).toContain('Typed in the source.')
    await page.keyboard.press('ControlOrMeta+Shift+M')
    await expect(page.getByRole('main').getByText('Typed in the source.')).toBeVisible()
    await page.keyboard.press('ControlOrMeta+Shift+M')
    await page.reload()
    await expect(page.locator('.cm-editor')).toBeVisible()
    await expect(source).toContainText('Typed in the source.')

    // The frontmatter folds by mouse and by keyboard; open on load.
    await expect(page.locator('.cm-foldPlaceholder')).toHaveCount(0)
    // The gutter's hidden spacer holds a copy of the marker: click the visible one.
    await page.locator('.cm-fold-gutter .cm-fold-marker >> visible=true').click()
    await expect(page.locator('.cm-foldPlaceholder')).toBeVisible()
    await expect(source).not.toContainText('tags: [ops]')
    await source.click()
    await page.keyboard.press('ControlOrMeta+Home')
    await page.keyboard.press('Control+Shift+BracketRight')
    await expect(page.locator('.cm-foldPlaceholder')).toHaveCount(0)
    await expect(source).toContainText('tags: [ops]')
    await page.keyboard.press('Control+Shift+BracketLeft')
    await expect(page.locator('.cm-foldPlaceholder')).toBeVisible()
    await page.keyboard.press('Control+Shift+BracketRight')

    // ⌘F searches in the source; Esc closes the panel and puts the focus back in the text.
    await source.click()
    await page.keyboard.press('ControlOrMeta+f')
    const find = page.getByRole('textbox', { name: 'Find' })
    await expect(find).toBeFocused()
    await find.fill('answer')
    await page.keyboard.press('Enter')
    await expect(page.locator('.cm-searchMatch')).toHaveCount(1)
    await page.keyboard.press('Escape')
    await expect(find).toBeHidden()
    await expect(source).toBeFocused()

    // Below 768px: no gutter; the fold marker sits at the start of line 1.
    await page.setViewportSize({ width: 375, height: 812 })
    await expect(page.locator('.cm-gutters')).toHaveCount(0)
    await expect(page.locator('.cm-fold-inline')).toBeVisible()
    await page.setViewportSize({ width: 1440, height: 900 })

    // A board's Markdown mode is the same view (the mode is the vault's: still Markdown).
    await page.goto(`${instance.url}/v/handbook/n/sprint-board`)
    await expect(page.getByRole('textbox', { name: /^Markdown source of / })).toBeVisible()
    await expect(page.locator('.cm-editor')).toBeVisible()
  }
  finally {
    await instance.stop()
  }
})
