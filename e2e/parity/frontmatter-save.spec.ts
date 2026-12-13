// Guard (#272): a save from the app keeps the note's frontmatter text. The binary does it
// (parser.rs `patch_note_file`); this checks the whole path, UI to file on disk. Not a parity
// item: the prototype writes no file.
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect, expectSource, freePort, test } from './parity'

const HEAD = `---
# owner
title: Kept   # shown in the header
status: 'draft'
tags:
  - one
  - two
---
`
const BODY = `
First paragraph.
`

test('a save keeps the frontmatter text: comments, quoting, block list (#272)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-frontmatter')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const file = path.join(out, 'vaults/handbook/guides/kept.md')
    writeFileSync(file, HEAD + BODY)
    const read = () => readFileSync(file, 'utf8')
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/guides/kept?vault=handbook`)).status()).toBe(200)
    await page.goto(`${instance.url}/v/handbook/n/guides/kept`)

    // Body edit: the YAML block is the same bytes.
    await page.getByRole('main').getByText('First paragraph.').click()
    await page.keyboard.press('End')
    await page.keyboard.type(' More.')
    await expect.poll(read).toContain('First paragraph. More.')
    expect(read().startsWith(HEAD)).toBe(true)
    const body = read().slice(HEAD.length)

    // One property changed: only its line.
    await page.getByRole('button', { name: 'Edit status' }).click()
    await page.getByRole('textbox', { name: 'Edit status' }).fill('done')
    await page.keyboard.press('Enter')
    const changed = HEAD.replace('status: \'draft\'', 'status: done')
    await expect.poll(read).toBe(changed + body)

    // One added: appended after the last key.
    await page.getByRole('button', { name: 'Add property' }).click()
    await page.getByRole('textbox', { name: 'Property name' }).fill('owner')
    await page.getByRole('textbox', { name: 'Value' }).fill('ada')
    await page.keyboard.press('Enter')
    await expect.poll(read).toBe(changed.replace(/---\n$/, 'owner: ada\n---\n') + body)

    // One removed: only its lines.
    await page.getByRole('button', { name: 'Remove tags' }).click()
    await expect.poll(read).toBe(changed.replace('tags:\n  - one\n  - two\n', 'owner: ada\n') + body)
  }
  finally {
    await instance.stop()
  }
})

const STYLED = `---
status: draft  # review Friday
aliases: [one, two]
tags:
    - a
---
`

test('a changed key keeps its comment and its list style (note-frontmatter-patch-style)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-frontmatter-style')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const file = path.join(out, 'vaults/handbook/guides/styled.md')
    writeFileSync(file, `${STYLED}\nBody.\n`)
    const read = () => readFileSync(file, 'utf8')
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/guides/styled?vault=handbook`)).status()).toBe(200)
    await page.goto(`${instance.url}/v/handbook/n/guides/styled`)

    const edit = async (key: string, value: string) => {
      await page.getByRole('button', { name: `Edit ${key}` }).click()
      await page.getByRole('textbox', { name: `Edit ${key}` }).fill(value)
      await page.keyboard.press('Enter')
    }
    await edit('status', 'final')
    await expect.poll(read).toContain('status: final  # review Friday\n')
    await edit('aliases', 'one, two, three')
    await expect.poll(read).toContain('aliases: [one, two, three]\n')
    await edit('tags', 'a, b')
    await expect.poll(read).toContain('tags:\n    - a\n    - b\n---\n')
  }
  finally {
    await instance.stop()
  }
})

// PRD-049 D17 (card note-frontmatter-source-fidelity): Markdown mode shows the frontmatter as
// written and saves it as typed; a block the binary would not read is refused, nothing written.
const TYPED = `---
# owner
title: Typed   # shown in the header
status: 'draft'
tags: [one, two]
list:
  - x
kind: plain
---
`

test('Markdown mode shows and saves the frontmatter text as typed (PRD-049 D17)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-frontmatter-source')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const file = path.join(out, 'vaults/handbook/guides/typed.md')
    writeFileSync(file, TYPED + BODY)
    const read = () => readFileSync(file, 'utf8')
    const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/guides/typed?vault=handbook`)).status()).toBe(200)
    await page.goto(`${instance.url}/v/handbook/n/guides/typed`)
    await expect(page.getByRole('main').getByText('First paragraph.')).toBeVisible()

    // Byte for byte: the comments, the quotes, the flow and the block list.
    await page.keyboard.press('ControlOrMeta+Shift+M')
    const source = page.getByRole('textbox', { name: 'Markdown source of Typed' })
    await expect(page.locator('.cm-editor')).toBeVisible()
    await expectSource(source, new RegExp(`^${escape(TYPED)}`))

    // A comment typed there is saved as typed.
    const line = async (index: number) => {
      await source.click()
      await page.keyboard.press('ControlOrMeta+Home')
      for (let i = 0; i < index; i++) await page.keyboard.press('ArrowDown')
      await page.keyboard.press('Home')
    }
    await line(3)
    await page.keyboard.press('End')
    await page.keyboard.type(' # typed')
    const typed = TYPED.replace('status: \'draft\'', 'status: \'draft\' # typed')
    await expect.poll(read).toMatch(new RegExp(`^${escape(typed)}`))
    const saved = read()

    // A tag js-yaml 3 does not know: refused with its reason, the file untouched, the text kept.
    await line(7)
    await page.keyboard.press('Shift+End')
    await page.keyboard.type('kind: !custom x')
    const refusal = page.getByRole('alert').filter({ hasText: 'the frontmatter does not read as properties' })
    await expect(refusal).toBeVisible()
    expect(read()).toBe(saved)
    await expectSource(source, /kind: !custom x/)

    // Fixed: saved again; Rendered reads the saved property, Markdown still shows the comment.
    await line(7)
    await page.keyboard.press('Shift+End')
    await page.keyboard.type('kind: fixed')
    await expect.poll(read).toMatch(new RegExp(`^${escape(typed.replace('kind: plain', 'kind: fixed'))}`))
    await expect(refusal).toHaveCount(0)
    await page.keyboard.press('ControlOrMeta+Shift+M')
    await expect(page.getByRole('main').getByText('fixed', { exact: true })).toBeVisible()
    await page.keyboard.press('ControlOrMeta+Shift+M')
    await expectSource(source, /status: 'draft' # typed\n/)
  }
  finally {
    await instance.stop()
  }
})

// Card board-markdown-source-fidelity: a board's Markdown mode is the note's (PRD-049 D17).
const BOARD_HEAD = `---
# board settings
title: Typed board
kanban-plugin: basic   # Obsidian
tags: [plan, q1]
kind: plain
---
`
const BOARD_BODY = `
## To do

- [ ] One
`
const literal = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

test('a board\'s Markdown mode shows and saves its frontmatter as typed (PRD-049 D17)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-frontmatter-board')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const file = path.join(out, 'vaults/handbook/typed-board.md')
    writeFileSync(file, BOARD_HEAD + BOARD_BODY)
    const read = () => readFileSync(file, 'utf8')
    await expect.poll(async () => (await page.request.get(`${instance.url}/api/notes/typed-board?vault=handbook`)).status()).toBe(200)
    await page.goto(`${instance.url}/v/handbook/n/typed-board`)
    await expect(page.getByTestId('board-card')).toHaveText('One')

    // Byte for byte: the comments and the flow list.
    await page.keyboard.press('ControlOrMeta+Shift+M')
    const source = page.getByRole('textbox', { name: 'Markdown source of Typed board' })
    await expect(page.locator('.cm-editor')).toBeVisible()
    await expectSource(source, new RegExp(`^${literal(BOARD_HEAD)}`))

    const line = async (index: number) => {
      await source.click()
      await page.keyboard.press('ControlOrMeta+Home')
      for (let i = 0; i < index; i++) await page.keyboard.press('ArrowDown')
      await page.keyboard.press('Home')
    }
    // A comment typed there is saved as typed; the rest of the file is the same bytes.
    await line(4)
    await page.keyboard.press('End')
    await page.keyboard.type(' # typed')
    const typed = BOARD_HEAD.replace('tags: [plan, q1]', 'tags: [plan, q1] # typed')
    await expect.poll(read).toBe(typed + BOARD_BODY)

    // A tag js-yaml 3 does not know: refused with its reason, the file untouched, the text kept.
    await line(5)
    await page.keyboard.press('Shift+End')
    await page.keyboard.type('kind: !custom x')
    const refusal = page.getByRole('alert').filter({ hasText: 'the frontmatter does not read as properties' })
    await expect(refusal).toBeVisible()
    expect(read()).toBe(typed + BOARD_BODY)
    await expectSource(source, /kind: !custom x/)

    // Fixed: saved again.
    await line(5)
    await page.keyboard.press('Shift+End')
    await page.keyboard.type('kind: fixed')
    const fixed = typed.replace('kind: plain', 'kind: fixed')
    await expect.poll(read).toBe(fixed + BOARD_BODY)
    await expect(refusal).toHaveCount(0)

    // Back to the board: a card added there keeps the frontmatter as typed.
    await page.keyboard.press('ControlOrMeta+Shift+M')
    await page.getByRole('button', { name: 'Add card' }).click()
    await page.getByRole('textbox', { name: 'New card text' }).fill('Two')
    await page.keyboard.press('Enter')
    await expect.poll(read).toContain('- [ ] Two')
    expect(read().startsWith(fixed)).toBe(true)
    await page.keyboard.press('ControlOrMeta+Shift+M')
    await expectSource(source, new RegExp(`^${literal(fixed)}`))
  }
  finally {
    await instance.stop()
  }
})
