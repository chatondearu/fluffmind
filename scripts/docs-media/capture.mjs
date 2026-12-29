// Re-makes the screenshots and GIFs of the README and docs (apps/docs/public/media/) on the
// invented demo vault next to this file. From the repository root:
//
//   pnpm install && pnpm build && cargo build -p fluffmind-server
//   pnpm run test:parity:install        # once: the Playwright browser
//   node scripts/docs-media/capture.mjs
//
// Needs `ffmpeg` on PATH (GIF encoding). FLUFFMIND_BIN picks another binary.
import { spawn, spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import { chromium } from '@playwright/test'

const here = path.dirname(fileURLToPath(import.meta.url))
const root = path.resolve(here, '../..')
const out = path.join(root, 'apps/docs/public/media')
const bin = process.env.FLUFFMIND_BIN ?? path.join(root, 'target/debug/fluffmind')
const port = 8795
const base = `http://127.0.0.1:${port}`
const VIEW = { width: 1200, height: 750 }
const answers = () => fetch(`${base}/health`).then(r => r.ok, () => false)

if (spawnSync('ffmpeg', ['-version']).status !== 0)
  throw new Error('ffmpeg is not on PATH')
if (await answers())
  throw new Error(`${base} already answers: stop that instance first`)

const work = mkdtempSync(path.join(tmpdir(), 'fluffmind-media-'))
mkdirSync(path.join(work, 'data'))
mkdirSync(out, { recursive: true })
let server, browser

/** A fresh copy of the demo vault and a server on it (each shot starts from the same notes). */
async function start () {
  rmSync(path.join(work, 'garden'), { recursive: true, force: true })
  cpSync(path.join(here, 'vault'), path.join(work, 'garden'), { recursive: true })
  writeFileSync(path.join(work, 'data/fluffmind.toml'), `[[vaults]]\nid = "garden"\nname = "Garden"\npath = ${JSON.stringify(path.join(work, 'garden'))}\n`)
  server = spawn(bin, ['serve', '--data-dir', path.join(work, 'data'), '--port', String(port)], {
    stdio: 'inherit',
    env: { ...process.env, FLUFFMIND_NO_OPEN: '1' },
  })
  for (let i = 0; !(await answers()); i++) {
    if (server.exitCode !== null || i === 100)
      throw new Error(`no answer from ${bin}`)
    await sleep(200)
  }
}

async function stop () {
  if (!server || server.exitCode !== null || server.signalCode !== null)
    return
  const exited = new Promise(resolve => server.once('exit', resolve))
  server.kill()
  await exited
}

/** Opens `route` in a new context; `ready` is a text that shows once the page has rendered. */
async function open (route, ready, video = false) {
  const context = await browser.newContext({
    viewport: VIEW,
    locale: 'en-US',
    colorScheme: 'light',
    ...(video ? { recordVideo: { dir: path.join(work, 'video'), size: VIEW } } : {}),
  })
  // Headless video has no mouse pointer: draw one.
  if (video) {
    await context.addInitScript(() => addEventListener('DOMContentLoaded', () => {
      const dot = document.body.appendChild(document.createElement('div'))
      dot.style.cssText = 'position:fixed;z-index:99999;width:16px;height:16px;margin:-8px;border-radius:50%;background:rgba(40,40,40,.45);pointer-events:none;left:-50px'
      addEventListener('mousemove', (e) => { dot.style.left = `${e.clientX}px`; dot.style.top = `${e.clientY}px` }, true)
      addEventListener('dragover', (e) => { dot.style.left = `${e.clientX}px`; dot.style.top = `${e.clientY}px` }, true)
    }))
  }
  const page = await context.newPage()
  const started = Date.now()
  await page.goto(`${base}${route}`)
  await page.getByText(ready).first().waitFor()
  await sleep(1200)
  return { context, page, lead: (Date.now() - started) / 1000 }
}

async function shot (name, route, ready, act = async () => {}) {
  await start()
  const { context, page } = await open(route, ready)
  await act(page)
  await sleep(800)
  await page.screenshot({ path: path.join(out, `${name}.png`) })
  await context.close()
  await stop()
}

async function gif (name, route, ready, act) {
  await start()
  const { context, page, lead } = await open(route, ready, true)
  await act(page)
  await sleep(1500)
  const video = page.video()
  await context.close()
  await stop()
  const filter = 'fps=8,scale=800:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle'
  const run = spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-ss', String(lead - 0.5), '-i', await video.path(), '-vf', filter, '-loop', '0', path.join(out, `${name}.gif`)], { stdio: 'inherit' })
  if (run.status !== 0)
    throw new Error(`ffmpeg ${name}: exit ${run.status}`)
}

const type = (page, text) => page.keyboard.type(text, { delay: 60 })
const palette = page => page.getByRole('dialog', { name: 'Command palette' })

try {
  browser = await chromium.launch()

  await shot('note', '/v/garden/n/index', 'Where to look')
  await shot('graph', '/v/garden/graph', 'Linked notes')
  await shot('board', '/v/garden/n/spring-board', 'Harden off')

  // Writing: the slash menu, a to-do, then a link picked from the list.
  await gif('write', '/v/garden/n/plants/basil', 'good neighbour', async (page) => {
    await page.getByTestId('block-text').last().click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await type(page, '/todo')
    await sleep(900)
    await page.keyboard.press('Enter')
    await type(page, 'Try it in [[soup')
    await sleep(1200)
    await page.keyboard.press('Enter')
    await sleep(600)
    await page.keyboard.press('Enter')
  })

  // Finding: the palette searches titles and text, Enter opens.
  await gif('search', '/v/garden/n/index', 'Where to look', async (page) => {
    await page.keyboard.press('ControlOrMeta+k')
    await palette(page).waitFor()
    await sleep(700)
    await type(page, 'roast')
    await sleep(1500)
    await page.keyboard.press('Enter')
    await page.getByText('Blend with warm stock').waitFor()
    await sleep(1200)
  })

  // Boards: drag a card to the next column.
  await gif('boards', '/v/garden/n/spring-board', 'Harden off', async (page) => {
    const card = page.getByTestId('board-card').filter({ hasText: 'Label the seed tray' })
    const column = page.getByRole('region', { name: 'Doing', exact: true })
    const from = await card.boundingBox()
    const to = await column.boundingBox()
    await page.mouse.move(from.x + 40, from.y + 15, { steps: 10 })
    await sleep(500)
    await page.mouse.down()
    await page.mouse.move(to.x + 60, to.y + 110, { steps: 40 })
    await sleep(500)
    await page.mouse.up()
    await sleep(800)
  })

  let total = 0
  for (const name of ['note.png', 'graph.png', 'board.png', 'write.gif', 'search.gif', 'boards.gif']) {
    const { size } = statSync(path.join(out, name))
    total += size
    console.log(`${name}\t${(size / 1024).toFixed(0)} KiB`)
  }
  console.log(`total\t${(total / 1024 / 1024).toFixed(2)} MiB in ${out}`)
}
finally {
  await browser?.close()
  await stop()
  rmSync(work, { recursive: true, force: true })
}
