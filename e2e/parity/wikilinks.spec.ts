// Heading and block links (card wikilink-heading-targets, PRD-047 § 9 Q6): `[[x#H]]` and
// `[[x#^id]]` open `x` (at its top), never create a note named `x#H`; a missing `[[m#H]]` creates
// `m`. On a solo instance of its own. Not a parity item: the prototype resolves no such link.
import path from 'node:path'
import { expect, freePort, test } from './parity'

const NOTES: Record<string, string> = {
  'links/x': '# Ex\n\n## H\n\nA block ^blk\n',
  'links/from': '# From\n\nTo [[x#H]], [[x#^blk|the block]] and [[missing#H]].\n',
}

test('a heading or block link opens its note; a missing one creates the note, not "m#H"', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(60_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-wikilinks')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  try {
    const { url } = instance
    for (const [id, content] of Object.entries(NOTES)) {
      const res = await page.request.put(`${url}/api/notes/${id}?vault=handbook`, { data: { content } })
      expect(res.ok(), id).toBe(true)
    }
    const from = `${url}/v/handbook/n/links/from`
    const links = page.getByRole('main').getByTestId('wikilink')

    await page.goto(from)
    await expect(links).toHaveCount(2)
    await expect(links.nth(1)).toHaveText('the block')
    await links.first().click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/links/x`)
    await page.goto(from)
    await links.nth(1).click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/links/x`)

    await page.goto(from)
    await page.getByRole('main').getByTestId('wikilink-unresolved').click()
    await expect(page).toHaveURL(`${url}/v/handbook/n/missing`)
    const ids = async () => (await (await page.request.get(`${url}/api/notes?vault=handbook`)).json()).notes.map((n: { id: string }) => n.id)
    await expect.poll(ids).toContain('missing')
    expect((await ids()).filter((id: string) => id.includes('#'))).toEqual([])
  }
  finally {
    await instance.stop()
  }
})
