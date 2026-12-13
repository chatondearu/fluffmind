// Guard (#272): a save from the app keeps the note's frontmatter text. The binary does it
// (parser.rs `patch_note_file`); this checks the whole path, UI to file on disk. Not a parity
// item: the prototype writes no file.
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect, freePort, test } from './parity'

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
