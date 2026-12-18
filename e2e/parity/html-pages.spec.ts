// Vault HTML pages (card html-pages-view, ADR-033, PLAN-051 § 1): the tree row, the sandboxed
// frame, what a page's script can reach, and the 25 MiB cap. Not a parity item: the prototype
// has no HTML pages (like attachments.spec.ts). A team instance, so there is a session to reach.
// It serves http://, where `connect-src https:` blocks the page's fetch before any request.
import { mkdirSync, truncateSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

const ADMIN = 'ada@example.org'
const PAGE = `<!doctype html>
<meta charset="utf-8">
<h1>Demo page</h1>
<p>parent: <span id="parent">pending</span></p>
<p>fetch: <span id="fetch">pending</span></p>
<p>blocked by: <span id="csp">nothing</span></p>
<script>
const say = (id, text) => { document.getElementById(id).textContent = text }
document.addEventListener('securitypolicyviolation', e => say('csp', e.effectiveDirective))
try { say('parent', 'reached ' + parent.document.title) }
catch (error) { say('parent', error.name) }
fetch('/api/notes?vault=handbook', { credentials: 'include' })
  .then(() => say('fetch', 'reached'), () => say('fetch', 'blocked'))
</script>
`

test('html pages: tree row, sandboxed frame, size cap (card html-pages-view)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-html-pages')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    writeFileSync(path.join(vault, 'demo.html'), PAGE)
    writeFileSync(path.join(vault, 'huge.html'), '')
    truncateSync(path.join(vault, 'huge.html'), 25 * 1024 * 1024 + 1)

    const signedIn = await page.request.post(`${url}/login`, { data: { email: ADMIN, password: TEAM_PASSWORD } })
    expect(signedIn.status()).toBe(200)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/pages?vault=handbook`)).json()).pages.length).toBe(2)

    // Any answer to a request the frame makes, other than the page itself.
    const reached: string[] = []
    page.on('response', (r) => {
      if (r.request().frame() !== page.mainFrame() && r.url().includes('/api/notes'))
        reached.push(r.url())
    })

    await page.goto(`${url}/v/handbook`)
    await page.getByRole('navigation', { name: 'Vault' }).getByRole('link', { name: 'demo.html' }).click()
    await expect(page).toHaveURL(`${url}/v/handbook/p/demo.html`)
    await expect(page.getByTestId('html-page-label')).toHaveText('demo.html · HTML page, sandboxed')

    const frame = page.getByTestId('html-page-frame')
    await expect(frame).toHaveAttribute('sandbox', 'allow-scripts allow-forms allow-downloads')
    await expect(frame).toHaveAttribute('allow', '')

    const inside = page.frameLocator('[data-testid="html-page-frame"]')
    await expect(inside.getByRole('heading', { name: 'Demo page' })).toBeVisible()
    await expect(inside.locator('#parent')).toHaveText('SecurityError')
    await expect(inside.locator('#fetch')).toHaveText('blocked')
    await expect(inside.locator('#csp')).toHaveText('connect-src')
    expect(reached).toEqual([])

    // The open page follows its folder when that moves (another client's move).
    mkdirSync(path.join(vault, 'site'))
    writeFileSync(path.join(vault, 'site/inner.html'), '<!doctype html><h1>Inner page</h1>')
    await expect.poll(async () => (await (await page.request.get(`${url}/api/pages?vault=handbook`)).json()).pages.length).toBe(3)
    await page.goto(`${url}/v/handbook/p/site/inner.html`)
    await expect(inside.getByRole('heading', { name: 'Inner page' })).toBeVisible()
    const moved = await page.request.patch(`${url}/api/folders/site?vault=handbook`, { data: { newPath: 'moved' } })
    expect(moved.status()).toBe(200)
    await expect(page).toHaveURL(`${url}/v/handbook/p/moved/inner.html`)
    await expect(inside.getByRole('heading', { name: 'Inner page' })).toBeVisible()

    await page.goto(`${url}/v/handbook/p/huge.html`)
    await expect(page.getByRole('heading', { name: 'Page too large' })).toBeVisible()
    await expect(page.getByTestId('html-page-frame')).toHaveCount(0)
  }
  finally {
    await instance.stop()
  }
})
