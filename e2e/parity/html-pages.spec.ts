// Vault HTML pages (card html-pages-view, ADR-033, PLAN-051 § 1): the tree row, the sandboxed
// frame, what a page's script can reach, and the 25 MiB cap. Not a parity item: the prototype
// has no HTML pages (like attachments.spec.ts). A team instance, so there is a session to reach.
// It serves http://, where `connect-src https:` blocks the page's fetch before any request.
import { mkdirSync, readFileSync, truncateSync, writeFileSync } from 'node:fs'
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

test('html pages: a public link never gives its token to the page, and can be revoked (card html-pages-share)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-html-pages-share')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    writeFileSync(path.join(out, 'vaults/handbook/share.html'), '<!doctype html><h1>Shared page</h1>')

    expect((await page.request.post(`${url}/login`, { data: { email: ADMIN, password: TEAM_PASSWORD } })).status()).toBe(200)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/pages?vault=handbook`)).json()).pages.length).toBe(1)

    await page.goto(`${url}/v/handbook/p/share.html`)
    await page.getByTestId('html-page-share').click()
    await expect(page.getByTestId('share-residual')).toBeVisible()
    await page.getByRole('button', { name: 'Create link' }).click()
    const link = await page.getByTestId('share-open').getAttribute('href')
    expect(link).toContain(`${url}/s/`)
    const token = link!.split('/s/')[1]!
    await expect(page.getByTestId('share-link')).toHaveCount(1)

    const stranger = await browser.newContext()
    try {
      const visit = await stranger.newPage()
      await visit.goto(link!)
      await expect(visit.locator('iframe')).toHaveAttribute('sandbox', 'allow-scripts allow-forms allow-downloads')
      await expect(visit.frameLocator('iframe').getByRole('heading', { name: 'Shared page' })).toBeVisible()
      const frame = visit.frames().find(f => f !== visit.mainFrame())!
      const seen = await frame.evaluate(() => {
        let parentAccess = 'reached'
        try { void window.parent.document.title }
        catch (error) { parentAccess = (error as Error).name }
        return { location: location.href, referrer: document.referrer, parentAccess }
      })
      expect(seen.location).toContain('/s/v/')
      expect(seen.location).not.toContain(token)
      expect(seen.referrer).not.toContain(token)
      expect(seen.parentAccess).toBe('SecurityError')
      // The view id is spent.
      expect((await stranger.request.get(seen.location)).status()).toBe(404)

      await page.getByTestId('share-link').getByRole('button').click()
      await page.getByRole('button', { name: 'Revoke', exact: true }).click()
      await expect(page.getByTestId('share-link')).toHaveCount(0)
      expect((await stranger.request.get(link!)).status()).toBe(404)
    }
    finally {
      await stranger.close()
    }
  }
  finally {
    await instance.stop()
  }
})

test('html pages: a writer edits and saves, a conflict is refused, a reader gets no editor (card html-pages-edit)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-html-pages-edit')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    const file = path.join(out, 'vaults/handbook/edit.html')
    writeFileSync(file, '<!doctype html>\r\n<h1>Before</h1>\r\n')

    expect((await page.request.post(`${url}/login`, { data: { email: ADMIN, password: TEAM_PASSWORD } })).status()).toBe(200)
    await expect.poll(async () => (await (await page.request.get(`${url}/api/pages?vault=handbook`)).json()).pages.length).toBe(1)

    await page.goto(`${url}/v/handbook/p/edit.html`)
    await page.getByTestId('html-page-toggle').click()
    const editor = page.locator('.cm-content')
    await expect(editor).toBeVisible()
    await editor.click()
    await page.keyboard.press('Control+End')
    // The HTML mode closes the tag it opens: `<p>` brings its `</p>`.
    await page.keyboard.type('<p>after')
    await page.getByTestId('html-page-save').click()
    // The file's own CRLF endings round-trip; only what was typed is added.
    await expect.poll(() => readFileSync(file, 'utf8')).toBe('<!doctype html>\r\n<h1>Before</h1>\r\n<p>after</p>')

    // The page changed elsewhere: the next save is refused and the file keeps the other writer's text.
    writeFileSync(file, '<h1>Elsewhere</h1>')
    await editor.click()
    await page.keyboard.type('more')
    await page.getByTestId('html-page-save').click()
    await expect(page.getByTestId('html-editor-error')).toBeVisible()
    expect(readFileSync(file, 'utf8')).toBe('<h1>Elsewhere</h1>')

    // Back to View: the frame is still the sandboxed one.
    await page.getByTestId('html-page-toggle').click()
    await expect(page.getByTestId('html-page-frame')).toHaveAttribute('sandbox', 'allow-scripts allow-forms allow-downloads')

    // A read member sees the page and no way to edit it.
    const invite = await page.request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role: 'read' } })
    const accepted = await fetch(`${url}${(await invite.json()).path}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'Reader', email: 'reader@example.org', password: TEAM_PASSWORD }),
    })
    expect(accepted.ok).toBe(true)
    const reader = await browser.newContext()
    try {
      const readerPage = await reader.newPage()
      expect((await readerPage.request.post(`${url}/login`, { data: { email: 'reader@example.org', password: TEAM_PASSWORD } })).status()).toBe(200)
      await readerPage.goto(`${url}/v/handbook/p/edit.html`)
      await expect(readerPage.getByTestId('html-page-frame')).toBeVisible()
      await expect(readerPage.getByTestId('html-page-toggle')).toHaveCount(0)
      await expect(readerPage.locator('.cm-content')).toHaveCount(0)
    }
    finally {
      await reader.close()
    }
  }
  finally {
    await instance.stop()
  }
})
