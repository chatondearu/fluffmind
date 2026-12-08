#!/usr/bin/env node
/**
 * Smoke of the `fluffmind` binary as a laptop user runs it (PLAN-043 R8):
 * start `serve --vault <tmp>` → the SPA shell and /health answer → a save writes the file
 * → "Snapshot now" commits it (when `git` is on PATH) → an MCP call with an agent token
 * reads it back → stop → the port is closed.
 *
 * Usage: node scripts/portable-smoke.mjs <path/to/fluffmind>
 */
import { spawn, spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const bin = resolve(process.argv[2] ?? '')

function assert(cond, message) {
  if (!cond)
    throw new Error(`smoke failed: ${message}`)
}

const freePort = () => new Promise((ok, fail) => {
  const srv = createServer().listen(0, '127.0.0.1', () => {
    const { port } = srv.address()
    srv.close(() => ok(port))
  }).on('error', fail)
})

const up = url => fetch(url, { signal: AbortSignal.timeout(2000) }).then(r => r.ok, () => false)

async function until(check, what, tries = 100) {
  for (let i = 0; i < tries; i++) {
    if (await check())
      return
    await new Promise(r => setTimeout(r, 200))
  }
  throw new Error(`smoke failed: timed out waiting for ${what}`)
}

const root = mkdtempSync(join(tmpdir(), 'fluffmind-smoke-'))
const vault = join(root, 'vault')
const data = join(root, 'data')
mkdirSync(vault)
// The binary never `git init`s a vault (ADR-021): a snapshot needs an existing repo.
const git = spawnSync('git', ['init', '-q', vault]).status === 0
const port = await freePort()
const base = `http://127.0.0.1:${port}`
// A clean environment: no token or admin variables of the caller's shell.
const env = { PATH: process.env.PATH, HOME: root, USERPROFILE: root, SYSTEMROOT: process.env.SYSTEMROOT ?? '' }
const json = { 'content-type': 'application/json' }

const server = spawn(bin, ['serve', '--vault', vault, '--data-dir', data, '--port', String(port), ...(git ? ['--git', 'commit'] : [])], { env, stdio: 'inherit' })
try {
  await until(() => up(`${base}/health`), 'the server')
  const shell = await fetch(`${base}/`).then(r => r.text())
  assert(shell.includes('__nuxt'), 'GET / is not the embedded SPA')

  const save = await fetch(`${base}/api/notes/smoke`, { method: 'PUT', headers: json, body: JSON.stringify({ content: '# Smoke\n\nsmoke-ok\n' }) })
  assert(save.ok, `PUT /api/notes/smoke returned ${save.status}`)
  assert(readFileSync(join(vault, 'smoke.md'), 'utf8').includes('smoke-ok'), 'smoke.md not written')

  if (git) {
    const snap = await fetch(`${base}/api/sync/snapshot`, { method: 'POST', headers: json, body: '{}' }).then(r => r.json())
    assert(snap.snapshot?.status === 'clean', `snapshot: ${JSON.stringify(snap)}`)
    const log = spawnSync('git', ['-C', vault, 'log', '--name-only', '--format=%s'], { encoding: 'utf8' })
    assert(/smoke\.md/.test(log.stdout), 'smoke.md not committed by the snapshot')
  }
  else {
    console.log('smoke: no git on PATH, snapshot skipped')
  }

  // An open loopback instance needs no login to manage tokens.
  await fetch(`${base}/api/vaults/default/agent`, { method: 'PATCH', headers: json, body: JSON.stringify({ agentEnabled: true }) })
  const { token } = await fetch(`${base}/api/vaults/default/agent/tokens`, { method: 'POST', headers: json, body: JSON.stringify({ name: 'smoke', scope: 'read' }) }).then(r => r.json())
  assert(token?.startsWith('fm_agent_'), 'no agent token')
  const mcp = await fetch(`${base}/api/mcp`, {
    method: 'POST',
    headers: { ...json, 'accept': 'application/json, text/event-stream', 'authorization': `Bearer ${token}` },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'read_note', arguments: { id: 'smoke' } } }),
  })
  const answer = await mcp.text()
  assert(mcp.ok && answer.includes('smoke-ok'), `MCP read_note: ${mcp.status} ${answer.slice(0, 200)}`)
}
finally {
  server.kill()
}
await until(async () => !(await up(`${base}/health`)), 'the server to stop', 50)
// Windows may hold fluffmind.db a moment after the process exits.
rmSync(root, { recursive: true, force: true, maxRetries: 10 })
console.log('smoke: ok')
