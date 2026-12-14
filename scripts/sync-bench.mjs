#!/usr/bin/env node
// PRD-050 § Success metrics (card sync-6): a 5 000-note vault (200 folders) syncs to WebDAV for
// the first time, then an idle run (nothing changed) must take under 10 s and write nothing.
// Usage: node scripts/sync-bench.mjs <fluffmind binary>, with FLUFFMIND_TEST_WEBDAV_URL, _USER and
// _PASSWORD set (CI job `parity-ui`: the Apache container). Prints the timings; exits 1 when the
// idle run breaks the metric.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { startInstance } from '../e2e/parity/instances.mjs'

const NOTES = 5000
const FOLDERS = 200
const IDLE_LIMIT_MS = 10_000

const bin = process.argv[2]
const dav = process.env.FLUFFMIND_TEST_WEBDAV_URL
assert.ok(bin && dav, 'usage: node scripts/sync-bench.mjs <binary>, with FLUFFMIND_TEST_WEBDAV_URL set')

const port = await new Promise((resolve) => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const { port } = server.address()
    server.close(() => resolve(port))
  })
})
const out = path.join(path.dirname(fileURLToPath(import.meta.url)), '../target/sync-bench')
const { url, stop } = await startInstance({ bin, out, port, fresh: true })

async function call (method, uri, body) {
  const res = await fetch(`${url}${uri}`, { method, headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body) })
  if (!res.ok) throw new Error(`${method} ${uri}: ${res.status} ${await res.text()}`)
  return res.json()
}
const status = async () => (await call('GET', '/api/vaults/notes/sync/targets')).targets[0].status

try {
  const vault = path.join(out, 'vaults/notes')
  for (let i = 0; i < NOTES; i++) {
    const folder = path.join(vault, `folder-${i % FOLDERS}`)
    mkdirSync(folder, { recursive: true })
    writeFileSync(path.join(folder, `note-${i}.md`), `# Note ${i}\n\nSome text for note ${i}, linking [[note-${(i + 1) % NOTES}]].\n`)
  }
  for (const uri of ['/api/admin/modules/webdav', '/api/vaults/notes/modules/webdav'])
    await call('PUT', uri, { enabled: true })

  // A new target runs at once: its first run is timed from the create to its end.
  const started = Date.now()
  await call('POST', '/api/vaults/notes/sync/targets', {
    id: 'bench',
    kind: 'webdav',
    mode: 'sync',
    settings: { url: dav, folder: `sync-bench-${Date.now()}`, user: process.env.FLUFFMIND_TEST_WEBDAV_USER ?? '' },
    secrets: { password: process.env.FLUFFMIND_TEST_WEBDAV_PASSWORD ?? '' },
  })
  let first = await status()
  while (first.status === 'never') {
    await new Promise(resolve => setTimeout(resolve, 200))
    first = await status()
  }
  const firstMs = Date.now() - started
  assert.equal(first.status, 'ok', `first run: ${JSON.stringify(first)}`)
  assert.equal(first.summary.pushed, NOTES, `first run pushed: ${JSON.stringify(first.summary)}`)

  const idleStart = Date.now()
  const idle = await call('POST', '/api/vaults/notes/sync/targets/bench/run', {})
  const idleMs = Date.now() - idleStart
  console.log(JSON.stringify({ notes: NOTES, folders: FOLDERS, firstMs, idleMs, idle }, null, 2))
  assert.equal(idle.status, 'ok')
  for (const count of ['pushed', 'pulled', 'deletedRemote', 'deletedLocal', 'renamed', 'conflicts'])
    assert.equal(idle.summary[count] ?? 0, 0, `idle run ${count}: ${JSON.stringify(idle.summary)}`)
  assert.ok(idleMs < IDLE_LIMIT_MS, `idle run took ${idleMs} ms (limit ${IDLE_LIMIT_MS} ms)`)
}
finally {
  await stop()
}
