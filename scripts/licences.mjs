// The Android app's licences page (PRD-055 O26): what the build is made of, written into the SPA
// build, which the server embeds. `android/build-rust.sh` runs it after `nuxt generate` and before
// compiling. Usage:
//   node scripts/licences.mjs <out.json>
//   node scripts/licences.mjs --check-gradle <output of `gradle :app:dependencies`>
// Sources: `cargo metadata` of android/rust (normal dependencies, both ABIs), the modules Vite
// put in the SPA (apps/web/nuxt.config.ts writes their list), the Gradle libraries and bundled
// assets named below. Each licence text is the package's own file; where a package ships none,
// the standard MIT or Apache 2.0 text stands in.
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..')
export const BUNDLE_LIST = 'apps/web/node_modules/.cache/fluffmind/bundled-modules.json'
const TARGETS = ['aarch64-linux-android', 'x86_64-linux-android']
const LICENCE_FILE = /^(?:un)?licen[cs]e|^copying|^notice/i
const NOTICE = /^notice/i

/** The app's Gradle runtime libraries (`--check-gradle` keeps this list true). */
export const GRADLE = [
  { name: 'org.jetbrains.kotlin:kotlin-stdlib', license: 'Apache-2.0', source: 'https://github.com/JetBrains/kotlin' },
  { name: 'org.jetbrains:annotations', license: 'Apache-2.0', source: 'https://github.com/JetBrains/java-annotations' },
  { name: 'org.rustls:rustls-platform-verifier', license: 'MIT OR Apache-2.0', source: 'https://github.com/rustls/rustls-platform-verifier' },
]

const mit = holder => `MIT License

Copyright (c) ${holder}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
`

// Lucide's licence: the icons are inlined into the CSS, and their npm package ships no file.
const LUCIDE = `ISC License

Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT).
All other copyright (c) for Lucide are held by Lucide Contributors 2022.

Permission to use, copy, modify, and/or distribute this software for any purpose with or without
fee is hereby granted, provided that the above copyright notice and this permission notice appear
in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE
AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT,
NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE
OF THIS SOFTWARE.
`

/** The licence and notice files at the top of a package folder, as written. */
export function licenceFiles(dir) {
  const names = readdirSync(dir).filter(name => LICENCE_FILE.test(name) && statSync(join(dir, name)).isFile()).sort()
  const read = list => list.map(name => readFileSync(join(dir, name), 'utf8'))
  return { texts: read(names.filter(n => !NOTICE.test(n))), notices: read(names.filter(n => NOTICE.test(n))) }
}

/** The crates the app's library links: normal dependencies from the root, our own left out. */
export function crateClosure(metadata) {
  const nodes = new Map(metadata.resolve.nodes.map(node => [node.id, node]))
  const seen = new Set()
  const walk = (id) => {
    if (seen.has(id)) return
    seen.add(id)
    for (const dep of nodes.get(id).deps) {
      if (dep.dep_kinds.some(kind => kind.kind === null)) walk(dep.pkg)
    }
  }
  walk(metadata.resolve.root)
  // A path crate (`source` null) is this repository's.
  return metadata.packages.filter(p => seen.has(p.id) && p.source)
}

/** The folder of the npm package a bundled module comes from; `null` for our own files. */
export function packageDir(id) {
  const path = id.replace(/^\0/, '').split('?')[0].split(sep).join('/')
  const found = path.match(/^(.*\/node_modules\/(?:@[^/]+\/)?[^/@.][^/]*)(?:\/|$)/)
  return found ? found[1] : null
}

/** `{ packages, texts }`, each text kept once, packages sorted by kind and name. */
export function assemble(entries) {
  const texts = []
  const index = new Map()
  const at = (text) => {
    const clean = text.replace(/\r\n/g, '\n').trim()
    if (!index.has(clean)) index.set(clean, texts.push(clean) - 1)
    return index.get(clean)
  }
  const apache = entries.flatMap(e => e.texts).find(t => /Apache License\s+Version 2\.0, January 2004/.test(t) && t.length > 8000)
  const packages = new Map()
  for (const entry of entries) {
    let own = entry.texts
    if (!own.length && apache && /Apache-2\.0/.test(entry.license)) own = [apache]
    else if (!own.length && /\bMIT\b/.test(entry.license)) own = [mit(entry.authors || `the ${entry.name} authors`)]
    const { kind, name, version, license, source } = entry
    packages.set(`${kind} ${name} ${version}`, { kind, name, version, license, source, texts: [...own, ...entry.notices ?? []].map(at) })
  }
  const sorted = [...packages.keys()].sort().map(key => packages.get(key))
  return { packages: sorted, texts }
}

function cargoMetadata(target) {
  const out = execFileSync('cargo', ['metadata', '--locked', '--format-version', '1', '--filter-platform', target,
    '--manifest-path', join(ROOT, 'android/rust/Cargo.toml')], { encoding: 'utf8', maxBuffer: 2 ** 28 })
  return JSON.parse(out)
}

const crates = () => TARGETS.flatMap(target => crateClosure(cargoMetadata(target))).map(p => ({
  kind: 'crate',
  name: p.name,
  version: p.version,
  license: p.license ?? '',
  source: p.repository ?? `https://crates.io/crates/${p.name}`,
  authors: p.authors.join(', '),
  ...licenceFiles(dirname(p.manifest_path)),
}))

function npm() {
  const list = join(ROOT, BUNDLE_LIST)
  if (!existsSync(list)) throw new Error(`no ${BUNDLE_LIST}: build the SPA first (pnpm --filter @fluffmind/web run generate)`)
  const dirs = new Set(JSON.parse(readFileSync(list, 'utf8')).map(packageDir).filter(Boolean))
  const found = [...dirs].map((dir) => {
    const json = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'))
    const repository = typeof json.repository === 'string' ? json.repository : json.repository?.url
    const author = typeof json.author === 'string' ? json.author : json.author?.name
    return {
      kind: 'npm',
      name: json.name,
      version: json.version,
      license: typeof json.license === 'string' ? json.license : '',
      source: repository ?? `https://www.npmjs.com/package/${json.name}`,
      authors: author,
      ...licenceFiles(dir),
    }
  })
  if (!found.some(p => p.name === 'vue')) throw new Error(`${BUNDLE_LIST} names no "vue": the list is wrong`)
  return found
}

function others() {
  const read = path => readFileSync(join(ROOT, path), 'utf8')
  const gradle = read('android/build.gradle.kts').match(/org\.jetbrains\.kotlin\.android"\) version "([^"]+)"/)[1]
  const verifier = read('android/rust/Cargo.lock').match(/name = "rustls-platform-verifier-android"\s+version = "([^"]+)"/)[1]
  const versions = { 'org.jetbrains.kotlin:kotlin-stdlib': gradle, 'org.rustls:rustls-platform-verifier': verifier }
  const version = read('crates/fluffmind-server/Cargo.toml').match(/^version = "([^"]+)"/m)[1]
  return [
    { kind: 'app', name: 'FluffMind', version, license: 'MIT', source: 'https://github.com/chatondearu/fluffmind', texts: [read('LICENSE')] },
    ...GRADLE.map(g => ({ kind: 'android', ...g, version: versions[g.name] ?? '', texts: [] })),
    { kind: 'asset', name: 'Inter (font)', version: '', license: 'OFL-1.1', source: 'https://github.com/rsms/inter', texts: [read('apps/web/app/assets/css/Inter-OFL.txt')] },
    { kind: 'asset', name: 'Lucide (icons)', version: '', license: 'ISC AND MIT', source: 'https://github.com/lucide-icons/lucide', texts: [LUCIDE] },
    { kind: 'asset', name: 'SQLite', version: '', license: 'Public domain', source: 'https://sqlite.org/copyright.html', texts: ['SQLite is in the public domain.'] },
    { kind: 'asset', name: 'Rust standard library', version: '', license: 'MIT OR Apache-2.0', source: 'https://github.com/rust-lang/rust', texts: [] },
  ]
}

/** Throws unless `GRADLE` names exactly the libraries `gradle :app:dependencies` printed. */
export function checkGradle(output) {
  const found = new Set([...output.matchAll(/^[| ]*[+\\]--- ([\w.-]+:[\w.-]+)/gm)].map(m => m[1]))
  // Version-alignment entries of Kotlin's own libraries.
  for (const name of found) if (/-bom$/.test(name)) found.delete(name)
  const named = GRADLE.map(g => g.name).sort()
  const got = [...found].sort()
  if (JSON.stringify(got) !== JSON.stringify(named)) {
    throw new Error(`scripts/licences.mjs GRADLE differs from the build:\n  build: ${got.join(', ')}\n  list:  ${named.join(', ')}`)
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [first, second] = process.argv.slice(2)
  if (first === '--check-gradle') {
    checkGradle(readFileSync(second, 'utf8'))
  }
  else {
    if (!first) throw new Error('usage: licences.mjs <out.json>')
    const data = assemble([...others(), ...crates(), ...npm()])
    writeFileSync(first, JSON.stringify(data))
    console.log(`${data.packages.length} packages, ${data.texts.length} licence texts in ${first}`)
  }
}
