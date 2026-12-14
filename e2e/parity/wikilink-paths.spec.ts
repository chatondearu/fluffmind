// Path forms (card wikilink-path-forms, ADR-028 amendment 2026-12-14): a suffix and a relative
// link open the note; an unresolved path creates nothing and says it was not found. On a solo
// instance of its own. Not a parity item: the prototype resolves no such link.
import path from 'node:path'
import { expect, freePort, test } from './parity'

const NOTES: Record<string, string> = {
  'foam/product/vision': '# Vision\n',
  'foam/index': '# Index\n\n[[product/vision|Vision]] [[./product/vision|Relative]] [[missing/path|Gone]]\n',
}

test('a suffix and a relative link open the note; a missing path creates nothing', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(60_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-wikilink-paths')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const { url } = instance
    for (const [id, content] of Object.entries(NOTES)) {
      const res = await page.request.put(`${url}/api/notes/${id}?vault=handbook`, { data: { content } })
      expect(res.ok(), id).toBe(true)
    }
    const from = `${url}/v/handbook/n/foam/index`
    const vision = `${url}/v/handbook/n/foam/product/vision`
    const links = page.getByRole('main').getByTestId('wikilink')

    await page.goto(from)
    await expect(links).toHaveCount(2)
    await links.first().click()
    await expect(page).toHaveURL(vision)

    await page.goto(from)
    await links.nth(1).click()
    await expect(page).toHaveURL(vision)

    await page.goto(from)
    await page.getByRole('main').getByTestId('wikilink-unresolved').click()
    await expect(page.getByRole('alert')).toContainText('No note at missing/path.')
    await expect(page).toHaveURL(from)
    const ids = async () => (await (await page.request.get(`${url}/api/notes?vault=handbook`)).json()).notes.map((n: { id: string }) => n.id)
    await expect.poll(ids).not.toContain('missing/path')
  }
  finally {
    await instance.stop()
  }
})
