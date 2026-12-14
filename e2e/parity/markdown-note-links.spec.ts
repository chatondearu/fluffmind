// Markdown note links (card markdown-note-links): `[Index](../index.md)` opens the note, not a
// page named index.md. A missing path creates nothing. On a solo instance of its own. Not a
// parity item: the prototype follows the href.
import path from 'node:path'
import { expect, freePort, test } from './parity'

const NOTES: Record<string, string> = {
  'index': '# Index\n',
  'product/vision': '# Vision\n',
  'guides/page': '# Page\n\n[Index](../index.md)\n\n[Vision](<../product/vision.md>)\n\n[Gone](../missing.md)\n\n[Web](https://example.com/a.md)\n',
}

test('a markdown link opens the note; a missing path creates nothing', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(60_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-markdown-notes')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const { url } = instance
    for (const [id, content] of Object.entries(NOTES)) {
      const res = await page.request.put(`${url}/api/notes/${id}?vault=handbook`, { data: { content } })
      expect(res.ok(), id).toBe(true)
    }
    const from = `${url}/v/handbook/n/guides/page`
    const index = `${url}/v/handbook/n/index`
    const vision = `${url}/v/handbook/n/product/vision`
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto(from)
    const links = page.getByRole('main')

    await links.getByRole('link', { name: 'Index' }).click()
    await expect(page).toHaveURL(index)

    await page.goto(from)
    await links.getByRole('link', { name: 'Gone' }).click()
    await expect(page.getByRole('alert')).toContainText('No note at ../missing.md.')
    await expect(page).toHaveURL(from)
    const ids = async () => (await (await page.request.get(`${url}/api/notes?vault=handbook`)).json()).notes.map((n: { id: string }) => n.id)
    await expect.poll(ids).not.toContain('missing')
    await expect.poll(ids).not.toContain('guides/missing')

    const web = links.getByRole('link', { name: 'Web' })
    await expect(web).toHaveAttribute('href', 'https://example.com/a.md')
    await expect(web).toHaveAttribute('target', '_blank')

    await page.keyboard.press('ControlOrMeta+Shift+M')
    // A source line is full width: click the label, not the middle of the line box.
    await page.locator('.cm-line', { hasText: 'product/vision' }).click({ modifiers: ['ControlOrMeta'], position: { x: 24, y: 8 } })
    await expect(page).toHaveURL(vision)
  }
  finally {
    await instance.stop()
  }
})
