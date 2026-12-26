// The page as one self-contained HTML file: styles, scripts, icon and font inlined as data.
// Usage, from the repository root, after `pnpm install`:
//   node prototypes/showcase/build-preview.mjs <output file>
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, extname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const out = process.argv[2]
if (!out) throw new Error('Give an output file.')

const MIME = { '.woff2': 'font/woff2', '.png': 'image/png' }
const data = file => `data:${MIME[extname(file)]};base64,${readFileSync(file).toString('base64')}`
const css = (href) => {
  const file = resolve(here, href)
  return readFileSync(file, 'utf8').replace(/url\("([^"]+)"\)/g, (all, url) =>
    url.startsWith('data:') ? all : `url("${data(resolve(dirname(file), url))}")`)
}

const html = readFileSync(resolve(here, 'index.html'), 'utf8')
  .replace(/<link rel="stylesheet" href="([^"]+)">/g, (_, href) => `<style>\n${css(href)}</style>`)
  .replace(/<script src="([^"]+)"><\/script>/g, (_, src) => `<script>\n${readFileSync(resolve(here, src), 'utf8')}</script>`)
  .replace(/(src|href)="([^"]+\.png)"/g, (_, attr, file) => `${attr}="${data(resolve(here, file))}"`)
// Every link that is left must be an anchor or an https address.
const left = html.match(/\s(?:src|href)="(?!#|https:|data:)[^"]*"/g)
if (left) throw new Error(`Not inlined: ${left.join(', ')}`)
mkdirSync(dirname(resolve(out)), { recursive: true })
writeFileSync(out, html)
console.log(`${out} ${Math.round(html.length / 1024)} KB`)
