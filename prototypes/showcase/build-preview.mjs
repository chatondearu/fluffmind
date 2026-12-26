// One self-contained HTML file per variant: styles, scripts, icon and font inlined as data.
// Usage, from the repository root, after `pnpm install`:
//   node prototypes/showcase/build-preview.mjs <output folder>
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, extname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const out = process.argv[2]
if (!out) throw new Error('Give an output folder.')
mkdirSync(out, { recursive: true })

const MIME = { '.woff2': 'font/woff2', '.png': 'image/png' }
const data = file => `data:${MIME[extname(file)]};base64,${readFileSync(file).toString('base64')}`

for (const variant of ['a', 'b']) {
  const base = join(here, variant)
  const css = (href) => {
    const file = resolve(base, href)
    return readFileSync(file, 'utf8').replace(/url\("([^"]+)"\)/g, (all, url) =>
      url.startsWith('data:') ? all : `url("${data(resolve(dirname(file), url))}")`)
  }
  const html = readFileSync(join(base, 'index.html'), 'utf8')
    .replace(/<link rel="stylesheet" href="([^"]+)">/g, (_, href) => `<style>\n${css(href)}</style>`)
    .replace(/<script src="([^"]+)"><\/script>/g, (_, src) => `<script>\n${readFileSync(resolve(base, src), 'utf8')}</script>`)
    .replace(/(src|href)="([^"]+\.png)"/g, (_, attr, file) => `${attr}="${data(resolve(base, file))}"`)
  const left = html.match(/(?:src|href)="\.{1,2}\/[^"]*"/g)
  if (left) throw new Error(`${variant}: not inlined: ${left.join(', ')}`)
  writeFileSync(join(out, `${variant}.html`), html)
  console.log(`${variant}.html ${Math.round(html.length / 1024)} KB`)
}
