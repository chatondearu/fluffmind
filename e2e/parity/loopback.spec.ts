// Card android-12: cookies ignore the port, so nothing a note holds may hand the session to
// another loopback port. A locked instance, a listener on another port of 127.0.0.1, and a "web
// host" on this machine's network address, which is not loopback for the browser.
import { writeFileSync } from 'node:fs'
import { createServer, request, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { networkInterfaces } from 'node:os'
import path from 'node:path'
import { devices } from '@playwright/test'
import { expect, freePort, test } from './parity'

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')

const listen = (server: Server, host: string) => new Promise<number>(resolve =>
  server.listen(0, host, () => resolve((server.address() as AddressInfo).port)))

test('a note, an HTML page and a board send another loopback port nothing (card android-12)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  const lan = Object.values(networkInterfaces()).flat().find(i => i?.family === 'IPv4' && !i.internal)?.address
  expect(lan, 'the "web host" needs a network address that is not loopback').toBeTruthy()

  // What the other program on the machine receives.
  const got: { url: string, cookie: boolean }[] = []
  const other = createServer((req, res) => {
    got.push({ url: req.url!, cookie: !!req.headers.cookie })
    res.writeHead(200, { 'content-type': 'image/png' }).end(PNG)
  })
  const port = await listen(other, '127.0.0.1')
  const web = createServer((req, res) => {
    if (req.url === '/redirect.png')
      return res.writeHead(302, { location: `http://127.0.0.1:${port}/redirected.png` }).end()
    res.writeHead(200, { 'content-type': 'image/png' }).end(PNG)
  })
  const webUrl = `http://${lan}:${await listen(web, lan!)}`

  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-loopback')
  const instance = await startInstance({ bin, out, port: await freePort(), lock: 'password' })
  try {
    const { url } = instance
    const vault = path.join(out, 'vaults/handbook')
    const at = (file: string) => `http://127.0.0.1:${port}/${file}`
    writeFileSync(path.join(vault, 'loop.md'), [
      `![a](${at('note.png')})`,
      `![b](http://127.1:${port}/short.png)`,
      `![c](http://localhost:${port}/localhost.png)`,
      `![web](${webUrl}/web.png)`,
      `![turned](${webUrl}/redirect.png)`,
      '',
    ].join('\n\n'))
    writeFileSync(path.join(vault, 'loop.html'), `<!doctype html>
<meta http-equiv="refresh" content="1;url=${at('refresh')}">
<link rel="stylesheet" href="${at('style.css')}">
<h1>Loopback page</h1>
<img src="${at('page.png')}"><iframe src="${at('frame')}"></iframe>
<script>fetch('${at('fetch')}', { credentials: 'include' }).catch(() => {})</script>
`)
    writeFileSync(path.join(vault, 'loop-board.md'), `---
kanban-plugin: basic
---

## Todo

- [ ] ![card](${at('card.png')}) picture
- [ ] [a link](${at('link')})
`)

    expect((await page.request.post(`${url}/login`, { data: { secret: 'fluffmind' } })).status()).toBe(200)
    const count = async (route: string, key: string) =>
      (await (await page.request.get(`${url}/api/${route}?vault=handbook`)).json())[key].length
    await expect.poll(async () => (await page.request.get(`${url}/api/notes/loop-board?vault=handbook`)).status()).toBe(200)
    await expect.poll(() => count('pages', 'pages')).toBeGreaterThan(0)

    await page.goto(`${url}/v/handbook/n/loop`)
    const loaded = (alt: string) => page.getByRole('img', { name: alt, exact: true })
      .evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth > 0)
    // Images from the web keep working, one that ends on the loopback port included…
    await expect.poll(() => loaded('web')).toBe(true)
    await expect.poll(() => loaded('turned')).toBe(true)
    await expect(page.getByTestId('broken-embed')).toHaveCount(3)
    // …but that one reaches it without the session, and the addresses written in the note never do.
    expect(got).toEqual([{ url: '/redirected.png', cookie: false }])

    // A frame made by the page itself is refused before any request.
    await page.evaluate((src) => {
      const frame = document.createElement('iframe')
      frame.src = src
      document.body.append(frame)
    }, at('own-frame'))

    await page.goto(`${url}/v/handbook/p/loop.html`)
    await expect(page.frameLocator('[data-testid="html-page-frame"]').getByRole('heading', { name: 'Loopback page' })).toBeVisible()
    await page.waitForTimeout(2000) // past the page's refresh

    await page.goto(`${url}/v/handbook/n/loop-board`)
    await expect(page.getByTestId('board-card').first()).toBeVisible()
    await page.waitForTimeout(1000)
    expect(got.map(r => r.url)).toEqual(['/redirected.png'])

    // WebKit ignores the embedder policy, so its page gets a policy of https images only. This
    // browser told it is Safari enforces that one: the http "web host" is refused outright.
    const safari = await page.context().browser()!.newContext({
      userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15',
    })
    const webkit = await safari.newPage()
    expect((await webkit.request.post(`${url}/login`, { data: { secret: 'fluffmind' } })).status()).toBe(200)
    await webkit.goto(`${url}/v/handbook/n/loop`)
    await expect(webkit.getByTestId('broken-embed')).toHaveCount(5)
    expect(got.map(r => r.url)).toEqual(['/redirected.png'])
    await safari.close()

    // The check can fail: asked for with credentials, the cookie does travel to that port.
    await page.evaluate((src) => {
      const img = new Image()
      img.crossOrigin = 'use-credentials'
      img.src = src
    }, at('control.png'))
    await expect.poll(() => got.find(r => r.url === '/control.png')?.cookie).toBe(true)
  }
  finally {
    await instance.stop()
    other.close()
    web.close()
  }
})

// Second review of PR 442: what a diagram or a stylesheet could still ask for, in each engine.
// `crossorigin=use-credentials` is the one markup that sends the cookie despite the page's
// embedder policy, and Mermaid draws its labels as HTML.
for (const engine of ['chromium', 'firefox', 'webkit'] as const) {
  test(`a diagram and a stylesheet send another loopback port no cookie (${engine})`, async ({ playwright }) => {
    const bin = process.env.PARITY_APP_BIN
    test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
    test.setTimeout(150_000)
    const lan = Object.values(networkInterfaces()).flat().find(i => i?.family === 'IPv4' && !i.internal)?.address
    expect(lan, 'the "web host" needs a network address that is not loopback').toBeTruthy()

    const got: { url: string, cookie: boolean }[] = []
    const cors = (origin?: string) => ({ 'access-control-allow-origin': origin ?? '*', 'access-control-allow-credentials': 'true' })
    const other = createServer((req, res) => {
      got.push({ url: req.url!, cookie: !!req.headers.cookie })
      const css = req.url!.endsWith('.css')
      res.writeHead(200, { 'content-type': css ? 'text/css' : 'image/png', ...cors(req.headers.origin) }).end(css ? '' : PNG)
    })
    const port = await listen(other, '127.0.0.1')
    const at = (file: string) => `http://127.0.0.1:${port}/${file}`
    const web = createServer((req, res) =>
      res.writeHead(302, { location: at('diagram-redirected.png'), ...cors(req.headers.origin) }).end())
    const webUrl = `http://${lan}:${await listen(web, lan!)}`

    const { startInstance } = await import('./instances.mjs')
    const out = path.join(__dirname, `../../target/parity-loopback-${engine}`)
    const instance = await startInstance({ bin, out, port: await freePort(), lock: 'password' })
    const browser = await playwright[engine].launch()
    try {
      const { url } = instance
      const vault = path.join(out, 'vaults/handbook')
      const img = (src: string) => `<img src='${src}' crossorigin='use-credentials'/>`
      const diagram = (source: string) => `\`\`\`mermaid\n${source}\n\`\`\``
      const label = (html: string) => `flowchart TD\n  A["${html}"] --> B`
      const diagrams = [
        label(img(at('diagram-label.png'))),
        label(img(`${webUrl}/turn.png`)),
        `%%{init: {"dompurifyConfig": {}}}%%\n${label(img(at('diagram-override.png')))}`,
        `%%{init: {"themeCSS": "@import url('${at('diagram-theme.css')}');"}}%%\nflowchart TD\n  A --> B`,
        label(`<style>@import url('${at('diagram-style.css')}');</style>x`),
        `flowchart TD\n  A@{ img: "${at('diagram-shape.png')}", label: "x" }`,
      ]
      writeFileSync(path.join(vault, 'diagrams.md'), [
        `<style>@import url('${at('note.css')}');</style>`,
        img(at('note-raw.png')),
        ...diagrams.map(diagram),
        '',
      ].join('\n\n'))
      // Labels of other diagram kinds. No count asserted: only what they request matters.
      const kinds = [
        ['sequence', (html: string) => `sequenceDiagram\n  participant A as ${html}\n  A->>A: ${html}`],
        ['state', (html: string) => `stateDiagram-v2\n  state "${html}" as A\n  [*] --> A`],
        ['class', (html: string) => `classDiagram\n  class A["${html}"]`],
        ['mindmap', (html: string) => `mindmap\n  root["${html}"]`],
        ['block', (html: string) => `block-beta\n  A["${html}"]`],
        ['kanban', (html: string) => `kanban\n  todo["${html}"]\n    one["${html}"]`],
        ['markdown', (html: string) => `flowchart TD\n  A["\`${html}\`"]`],
        ['edge', (html: string) => `flowchart TD\n  A -->|"${html}"| B`],
      ] as const
      writeFileSync(path.join(vault, 'kinds.md'), kinds
        .map(([kind, source]) => diagram(source(img(at(`kind-${kind}.png`)))))
        .join('\n\n'))
      writeFileSync(path.join(vault, 'diagrams.html'), `<!doctype html>
<style>@import url('${at('page-style.css')}');</style>
<link rel="stylesheet" crossorigin="use-credentials" href="${at('page-link.css')}">
<h1>Sandboxed page</h1>
${img(at('page-image.png'))}
`)

      // The engine's own user agent (the project's says Chrome, and the binary picks the page's
      // policy by it); Firefox and WebKit know no clipboard permission.
      const device = { chromium: 'Desktop Chrome', firefox: 'Desktop Firefox', webkit: 'Desktop Safari' }[engine]
      const page = await (await browser.newContext({ userAgent: devices[device]!.userAgent, permissions: [] })).newPage()
      expect((await page.request.post(`${url}/login`, { data: { secret: 'fluffmind' } })).status()).toBe(200)
      await expect.poll(async () => (await page.request.get(`${url}/api/notes/diagrams?vault=handbook`)).status()).toBe(200)
      await expect.poll(async () => (await (await page.request.get(`${url}/api/pages?vault=handbook`)).json()).pages.length).toBeGreaterThan(0)

      await page.goto(`${url}/v/handbook/n/diagrams`)
      // Soft: one run reports every request, whatever one diagram does.
      await expect.soft(page.locator('svg[id^="mermaid-"]').filter({ visible: true })).toHaveCount(diagrams.length, { timeout: 30_000 })
      await page.waitForTimeout(3000)
      await page.goto(`${url}/v/handbook/n/kinds`)
      await page.waitForTimeout(5000)
      await page.goto(`${url}/v/handbook/p/diagrams.html`)
      await expect.soft(page.frameLocator('[data-testid="html-page-frame"]').getByRole('heading', { name: 'Sandboxed page' })).toBeVisible()
      await page.waitForTimeout(2000)

      console.log(`loopback ${engine}: ${JSON.stringify(got)}`)
      expect.soft(got.filter(r => r.cookie).map(r => r.url), `${engine}: requests carrying the session`).toEqual([])

      // The check can fail: a script asking with credentials does send the cookie.
      await page.goto(`${url}/v/handbook/n/diagrams`)
      await page.evaluate(src => fetch(src, { credentials: 'include' }).then(() => {}, () => {}), at('control'))
      await expect.poll(() => got.find(r => r.url === '/control')?.cookie, `${engine}: control`).toBe(true)
    }
    finally {
      await browser.close()
      await instance.stop()
      other.close()
      web.close()
    }
  })
}

// TEMPORARY DIAGNOSTIC (to remove once the cause is known): in Firefox an HTML page was not found
// in its frame. Opens one with this PR's embedder policy kept, then stripped by a proxy from the
// page, from the app's shell, and from both. It only logs.
test('diagnostic: an HTML page in Firefox with and without the embedder policy', async ({ playwright }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(240_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-loopback-diagnostic')
  const port = await freePort()
  const instance = await startInstance({ bin, out, port, lock: 'password' })

  let strip = 'nothing'
  const proxy = createServer((req, res) => {
    const up = request({ host: '127.0.0.1', port, method: req.method, path: req.url, headers: req.headers }, (answer) => {
      const framed = req.url!.startsWith('/api/pages/')
      if (strip === 'both' || strip === (framed ? 'page' : 'shell'))
        delete answer.headers['cross-origin-embedder-policy']
      res.writeHead(answer.statusCode!, answer.headers)
      answer.pipe(res)
    })
    res.on('close', () => up.destroy())
    req.pipe(up)
  })
  const url = `http://127.0.0.1:${await listen(proxy, '127.0.0.1')}`
  const browser = await playwright.firefox.launch()
  try {
    const vault = path.join(out, 'vaults/handbook')
    // The script tells the shell it ran, whatever Playwright can see inside the frame.
    const body = '<h1>Sandboxed page</h1>\n<script>parent.postMessage(\'page-ran\', \'*\')</script>\n'
    writeFileSync(path.join(vault, 'plain.html'), `<!doctype html>\n${body}`)
    writeFileSync(path.join(vault, 'styled.html'), `<!doctype html>
<style>@import url('http://127.0.0.1:1/a.css');</style>
<link rel="stylesheet" crossorigin="use-credentials" href="http://127.0.0.1:1/b.css">
${body}`)
    for (strip of ['nothing', 'page', 'shell', 'both']) {
      for (const file of ['plain.html', 'styled.html']) {
        const context = await browser.newContext({ userAgent: devices['Desktop Firefox']!.userAgent, permissions: [] })
        const page = await context.newPage()
        const notes: string[] = []
        page.on('console', m => notes.push(m.text().slice(0, 200)))
        page.on('requestfailed', r => notes.push(`failed ${new URL(r.url()).pathname}: ${r.failure()?.errorText}`))
        page.on('response', (r) => {
          if (r.url().includes('/api/pages/'))
            notes.push(`${r.status()} coep=${r.headers()['cross-origin-embedder-policy'] ?? 'none'}`)
        })
        await page.addInitScript(() => addEventListener('message', (e) => {
          if (e.data === 'page-ran')
            (window as unknown as { pageRan: boolean }).pageRan = true
        }))
        await page.request.post(`${url}/login`, { data: { secret: 'fluffmind' } })
        await expect.poll(async () => (await (await page.request.get(`${url}/api/pages?vault=handbook`)).json()).pages.some((p: { path: string }) => p.path === file)).toBe(true)
        await page.goto(`${url}/v/handbook/p/${file}`)
        const found = await page.frameLocator('[data-testid="html-page-frame"]').getByRole('heading', { name: 'Sandboxed page' })
          .waitFor({ timeout: 10_000 }).then(() => true, () => false)
        const ran = await page.evaluate(() => (window as unknown as { pageRan?: boolean }).pageRan === true)
        console.log(`diagnostic strip=${strip} file=${file} heading=${found} scriptRan=${ran} frames=${JSON.stringify(page.frames().map(f => f.url().replace(url, '')))} notes=${JSON.stringify(notes)}`)
        await context.close()
      }
    }
  }
  finally {
    await browser.close()
    await instance.stop()
    proxy.closeAllConnections()
    proxy.close()
  }
})
