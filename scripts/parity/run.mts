/**
 * Parity runner (PLAN-043): asks the Node vault code and the Rust core (`fluffmind serve`)
 * the same list, read, graph and search questions over `fixture/`, and diffs the JSON.
 * Exits 1 on any difference not listed in README.md § Known differences.
 *
 * The Node side calls the functions behind `GET /api/notes`, `GET /api/notes/:id`,
 * `GET /api/graph` and the MCP `search_notes` tool in-process (booting Nuxt would need a
 * full build) and shapes them like those routes.
 *
 * Usage (after `cargo build -p fluffmind-server`): pnpm parity [path/to/fluffmind]
 */
import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { isDeepStrictEqual } from 'node:util'
import { listVaultFolders } from '../../apps/web/server/vault/folders.ts'
import { buildVaultIndex, getGraph, searchIndex } from '../../apps/web/server/vault/index.ts'
import { readNote } from '../../apps/web/server/vault/reader.ts'

const here = dirname(fileURLToPath(import.meta.url))
const repo = resolve(here, '../..')
const binary = resolve(process.argv[2] ?? join(repo, 'target/debug', process.platform === 'win32' ? 'fluffmind.exe' : 'fluffmind'))
const fixture = join(here, 'fixture')

type Json = unknown
const plain = (value: unknown): Json => JSON.parse(JSON.stringify(value))

/** `GET /api/notes` minus `filePath` (known difference 1). */
async function nodeList(roots: string[]) {
  const index = await buildVaultIndex(fixture, roots)
  const notes = [...index.notes.values()]
    .sort((a, b) => a.title.localeCompare(b.title))
    .map(({ id, title, frontmatter }) => ({ id, title, frontmatter }))
  return { index, body: plain({ notes, folders: await listVaultFolders(fixture, roots) }) }
}

/** `GET /api/notes/:id` minus `html` and `filePath` (known differences 1 and 2). */
async function nodeRead(index: Awaited<ReturnType<typeof buildVaultIndex>>, id: string) {
  const note = await readNote(index, id)
  if (!note) return { status: 404 }
  const { title, frontmatter, content } = note
  const backlinks = (index.backlinks.get(id) ?? [])
    .map(backlinkId => index.notes.get(backlinkId)!)
    .sort((a, b) => a.title.localeCompare(b.title))
    .map(({ id, title, frontmatter }) => ({ id, title, frontmatter }))
  return { status: 200, body: plain({ note: { id, title, frontmatter, content }, links: index.links.get(id) ?? [], backlinks }) }
}

/** Order-free form of a list: Node follows `readdir` order, Rust id order (difference 4). */
const unordered = (items: unknown[]) => items.map(x => JSON.stringify(x)).sort()

/** Search queries: id and title, case, accents, blank, no hit, and the limit clamp. */
const SEARCHES = ['q=note', 'q=CAF', 'q=caf%C3%A9', 'q=projets%2F', 'q=%20todo%20', 'q=%20', 'q=zzz', 'q=e&limit=3', 'q=e&limit=0', 'q=e&limit=500']

function freePort(): Promise<number> {
  return new Promise((done, fail) => {
    const server = createServer().listen(0, '127.0.0.1', () => {
      const { port } = server.address() as { port: number }
      server.close(() => done(port))
    }).on('error', fail)
  })
}

/** Starts the core, runs `work` against its base URL, stops it. */
async function withCore<T>(args: string[], work: (base: string) => Promise<T>): Promise<T> {
  const port = await freePort()
  const child = spawn(binary, ['serve', '--port', String(port), ...args], { stdio: ['ignore', 'ignore', 'inherit'] })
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

async function get(url: string) {
  const response = await fetch(url)
  return response.ok ? { status: response.status, body: await response.json() } : { status: response.status }
}

const encode = (id: string) => id.split('/').map(encodeURIComponent).join('/')

let failures = 0
function check(label: string, node: Json, rust: Json) {
  if (isDeepStrictEqual(node, rust)) return
  failures++
  console.error(`✗ ${label}\n  node: ${JSON.stringify(node)}\n  rust: ${JSON.stringify(rust)}`)
}

async function compare(label: string, roots: string[], args: string[]) {
  const { index, body: node } = await nodeList(roots)
  await withCore(args, async (base) => {
    const rust = await get(`${base}/notes`)
    check(`${label}: list status`, 200, rust.status)
    const [n, r] = [node as any, rust.body as any]
    // Notes with equal titles keep the walk order in Node (readdir order): compare the
    // title sequence, then the notes by id.
    check(`${label}: list order`, n.notes.map((x: any) => x.title), r.notes.map((x: any) => x.title))
    const byId = (notes: any[]) => Object.fromEntries(notes.map(x => [x.id, x]))
    check(`${label}: list notes`, byId(n.notes), byId(r.notes))
    check(`${label}: folders`, n.folders, r.folders)

    const ids = new Set<string>([...n.notes, ...r.notes].map((x: any) => x.id))
    ids.add('notes/does-not-exist')
    ids.add('notes/broken')
    for (const id of ids) {
      check(`${label}: read ${id}`, await nodeRead(index, id), await get(`${base}/notes/${encode(id)}`))
    }

    const nodeGraph = plain(getGraph(index)) as any
    const rustGraph = await get(`${base}/graph`)
    check(`${label}: graph status`, 200, rustGraph.status)
    check(`${label}: graph nodes`, unordered(nodeGraph.nodes), unordered(rustGraph.body.nodes))
    check(`${label}: graph edges`, unordered(nodeGraph.edges), unordered(rustGraph.body.edges))

    for (const query of SEARCHES) {
      const params = new URLSearchParams(query)
      const limit = params.has('limit') ? Number(params.get('limit')) : 20
      const node = plain(searchIndex(index, params.get('q') ?? '', limit))
      check(`${label}: search ${query}`, { status: 200, body: node }, await get(`${base}/search?${query}`))
    }
    console.log(`${label}: ${n.notes.length} notes, ${n.folders.length} folders, ${ids.size} reads, ${nodeGraph.edges.length} edges, ${SEARCHES.length} searches`)
  })
}

await compare('whole vault', [], ['--vault', fixture])

// Content roots (ADR-012) come from fluffmind.toml.
const dataDir = mkdtempSync(join(tmpdir(), 'fluffmind-parity-'))
try {
  writeFileSync(
    join(dataDir, 'fluffmind.toml'),
    `[[vaults]]\nid = "default"\npath = ${JSON.stringify(fixture)}\ncontent_roots = ["projets"]\n`,
  )
  await compare('content roots', ['projets'], ['--data-dir', dataDir])
}
finally {
  rmSync(dataDir, { recursive: true, force: true })
}

if (failures > 0) {
  console.error(`parity: ${failures} difference(s)`)
  process.exit(1)
}
console.log('parity: clean')
