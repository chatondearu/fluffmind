// Assembles the GitHub Pages artifact: the site (apps/site) at the root, the VitePress docs
// under docs/, and a redirect page at every address the docs had before they moved there.
// Usage, after `pnpm install` and `pnpm run docs:build`:
//   node scripts/build-pages.mjs <empty output folder>
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { basename, dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const site = join(root, 'apps/site')
const docs = join(root, 'apps/docs/.vitepress/dist')
const origin = 'https://chatondearu.github.io'
const docsBase = '/fluffmind/docs/'

if (!process.argv[2]) throw new Error('Give an output folder.')
const out = resolve(process.argv[2])
if (existsSync(out) && readdirSync(out).length) throw new Error(`${out} is not empty.`)
if (!existsSync(join(docs, 'index.html'))) throw new Error('Build the docs first: pnpm run docs:build')
mkdirSync(join(out, 'assets'), { recursive: true })

// The site. Files it takes from elsewhere in the repository ("../…") are copied to assets/.
for (const name of readdirSync(site)) {
  if (!/\.(?:html|css|js)$/.test(name)) continue
  const text = readFileSync(join(site, name), 'utf8').replace(/((?:src|href)="|url\(")(\.\.\/[^"]+)"/g, (_, attr, path) => {
    cpSync(resolve(site, path), join(out, 'assets', basename(path)))
    return `${attr}assets/${basename(path)}"`
  })
  writeFileSync(join(out, name), text)
}

cpSync(docs, join(out, 'docs'), { recursive: true })
// Pages only serves the 404.html of the root. VitePress's one uses absolute asset paths.
cpSync(join(docs, '404.html'), join(out, '404.html'))

// Redirects, from the pages the build made (GitHub Pages has no server redirects). The
// script keeps the query and #anchor; the refresh is for readers without JavaScript only,
// as it would drop them.
for (const file of readdirSync(docs, { recursive: true })) {
  if (!file.endsWith('.html') || file === 'index.html' || file === '404.html') continue
  const path = docsBase + file.replace(/\\/g, '/').replace(/(^|\/)index\.html$|\.html$/, '$1')
  const target = join(out, file)
  if (existsSync(target)) throw new Error(`A redirect would overwrite ${relative(out, target)}`)
  mkdirSync(dirname(target), { recursive: true })
  writeFileSync(target, `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>This page moved</title>
<meta name="robots" content="noindex">
<link rel="canonical" href="${origin}${path}">
<script>location.replace('${path}' + location.search + location.hash)</script>
<noscript><meta http-equiv="refresh" content="0; url=${path}"></noscript>
<p><a href="${path}">This page moved.</a></p>
`)
}
console.log(`Pages artifact in ${out}`)
