/**
 * Parity runner (PLAN-043): asks the Rust core (`fluffmind serve`) the list, read, graph and
 * search questions over `fixture/` and diffs its JSON with `expected.json`, the answers the
 * Node server gave on the same fixture before R8 deleted it. Exits 1 on any difference.
 *
 * Usage (after `cargo build -p fluffmind-server`): pnpm run parity [path/to/fluffmind]
 * `--update` rewrites `expected.json` from the binary: only for a deliberate change, listed
 * in README.md § Known differences.
 */
import { spawn } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { isDeepStrictEqual } from 'node:util'

const here = dirname(fileURLToPath(import.meta.url))
const repo = resolve(here, '../..')
const args = process.argv.slice(2)
const update = args.includes('--update')
const binaryArg = args.find(a => a !== '--update')
const binary = resolve(binaryArg ?? join(repo, 'target/debug', process.platform === 'win32' ? 'fluffmind.exe' : 'fluffmind'))
const fixture = join(here, 'fixture')
const expectedFile = join(here, 'expected.json')
const expected = JSON.parse(readFileSync(expectedFile, 'utf8'))

/** Order-free form of a list: Node listed the graph in `readdir` order, Rust in id order. */
const unordered = items => items.map(x => JSON.stringify(x)).sort()

/** Search queries: id and title, case, accents, blank, no hit, and the limit clamp. */
const SEARCHES = ['q=note', 'q=CAF', 'q=caf%C3%A9', 'q=projets%2F', 'q=%20todo%20', 'q=%20', 'q=zzz', 'q=e&limit=3', 'q=e&limit=0', 'q=e&limit=500']

function freePort() {
  return new Promise((done, fail) => {
    const server = createServer().listen(0, '127.0.0.1', () => {
      const { port } = server.address()
      server.close(() => done(port))
    }).on('error', fail)
  })
}

/** Starts the core, runs `work` against its base URL, stops it. */
async function withCore(coreArgs, work) {
  const port = await freePort()
  const child = spawn(binary, ['serve', '--port', String(port), ...coreArgs], { stdio: ['ignore', 'ignore', 'inherit'] })
  const base = `http://127.0.0.1:${port}`
  try {
    for (let i = 0; ; i++) {
      if (child.exitCode !== null) throw new Error(`${binary} exited with ${child.exitCode}`)
      if (await fetch(`${base}/health`).then(r => r.ok, () => false)) break
      if (i > 100) throw new Error('core did not start in 10 s')
      await new Promise(r => setTimeout(r, 100))
    }
    return await work(`${base}/core/v1/vaults/default`)
  }
  finally {
    child.kill()
  }
}

async function get(url) {
  const response = await fetch(url)
  return response.ok ? { status: response.status, body: await response.json() } : { status: response.status }
}

const encode = id => id.split('/').map(encodeURIComponent).join('/')

let failures = 0
const actual = {}
function check(label, rust) {
  actual[label] = rust
  if (update || isDeepStrictEqual(expected[label], rust)) return
  failures++
  console.error(`✗ ${label}\n  expected: ${JSON.stringify(expected[label])}\n  rust:     ${JSON.stringify(rust)}`)
}

async function compare(label, coreArgs) {
  await withCore(coreArgs, async (base) => {
    const list = await get(`${base}/notes`)
    check(`${label}: list status`, list.status)
    const notes = list.body?.notes ?? []
    // Notes with equal titles followed the walk order in Node: compare the title sequence,
    // then the notes by id.
    check(`${label}: list order`, notes.map(x => x.title))
    check(`${label}: list notes`, Object.fromEntries(notes.map(x => [x.id, x])))
    check(`${label}: folders`, list.body?.folders)

    const ids = new Set([...Object.keys(expected[`${label}: list notes`] ?? {}), ...notes.map(x => x.id)])
    ids.add('notes/does-not-exist')
    ids.add('notes/broken')
    for (const id of ids)
      check(`${label}: read ${id}`, await get(`${base}/notes/${encode(id)}`))

    const graph = await get(`${base}/graph`)
    check(`${label}: graph status`, graph.status)
    check(`${label}: graph nodes`, unordered(graph.body.nodes))
    check(`${label}: graph edges`, unordered(graph.body.edges))

    for (const query of SEARCHES)
      check(`${label}: search ${query}`, await get(`${base}/search?${query}`))
    console.log(`${label}: ${notes.length} notes, ${ids.size} reads, ${graph.body.edges.length} edges, ${SEARCHES.length} searches`)
  })
}

await compare('whole vault', ['--vault', fixture])

// Content roots (ADR-012) come from fluffmind.toml.
const dataDir = mkdtempSync(join(tmpdir(), 'fluffmind-parity-'))
try {
  writeFileSync(
    join(dataDir, 'fluffmind.toml'),
    `[[vaults]]\nid = "default"\npath = ${JSON.stringify(fixture)}\ncontent_roots = ["projets"]\n`,
  )
  await compare('content roots', ['--data-dir', dataDir])
}
finally {
  rmSync(dataDir, { recursive: true, force: true })
}

// A check that no longer runs is a difference too.
for (const label of Object.keys(expected)) {
  if (!update && !(label in actual)) {
    failures++
    console.error(`✗ ${label}: not checked`)
  }
}

if (update) {
  writeFileSync(expectedFile, `${JSON.stringify(actual, null, 2)}\n`)
  console.log(`parity: wrote ${expectedFile}`)
}
else if (failures > 0) {
  console.error(`parity: ${failures} difference(s)`)
  process.exit(1)
}
else {
  console.log('parity: clean')
}
