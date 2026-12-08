#!/usr/bin/env node
/**
 * Smoke of a running fluffmind container in team mode (PLAN-043 R8), as an admin sets up a
 * VPS: sign in → the default vault `notes` exists → add a vault under /vaults with a Git snapshot → a save → "Snapshot now"
 * commits it → an MCP call with an agent token reads it back. CI job `image`.
 *
 * Usage: node scripts/image-smoke.mjs <base url> <admin email> <admin password> [vaults dir]
 */
const [base, email, password, vaults = '/vaults'] = process.argv.slice(2)

function assert(cond, message) {
  if (!cond)
    throw new Error(`image smoke failed: ${message}`)
}

const json = { 'content-type': 'application/json' }

const login = await fetch(`${base}/login`, { method: 'POST', headers: json, body: JSON.stringify({ email, password }) })
assert(login.ok, `POST /login returned ${login.status}`)
const cookie = login.headers.getSetCookie().map(c => c.split(';')[0]).find(c => c.startsWith('fm_session='))
assert(cookie, 'no fm_session cookie')

async function call(method, path, body) {
  const response = await fetch(`${base}${path}`, { method, headers: { ...json, cookie }, body: JSON.stringify(body ?? {}) })
  const text = await response.text()
  assert(response.ok, `${method} ${path} returned ${response.status}: ${text.slice(0, 200)}`)
  return text ? JSON.parse(text) : null
}

// The first start created the default vault (FLUFFMIND_DEFAULT_VAULT of the image).
const first = await fetch(`${base}/api/vaults`, { headers: { cookie } }).then(r => r.json())
assert(first.some?.(v => v.id === 'notes'), `GET /api/vaults has no default vault: ${JSON.stringify(first).slice(0, 200)}`)

// A new folder under the vaults volume; `gitInit` lets the snapshot create its repository.
await call('PUT', '/api/admin/vaults/smoke', { path: `${vaults}/smoke`, git: 'commit', gitInit: true })
await call('PUT', '/api/notes/smoke?vault=smoke', { content: '# Smoke\n\nimage-ok\n' })
const read = await fetch(`${base}/api/notes/smoke?vault=smoke`, { headers: { cookie } }).then(r => r.json())
assert(read.note?.content?.includes('image-ok'), `GET /api/notes/smoke: ${JSON.stringify(read).slice(0, 200)}`)

const snap = await call('POST', '/api/sync/snapshot?vault=smoke')
assert(snap.snapshot?.status === 'clean', `snapshot: ${JSON.stringify(snap)}`)

await call('PATCH', '/api/vaults/smoke/agent', { agentEnabled: true })
const { token } = await call('POST', '/api/vaults/smoke/agent/tokens', { name: 'smoke', scope: 'read' })
const mcp = await fetch(`${base}/api/mcp`, {
  method: 'POST',
  headers: { ...json, 'accept': 'application/json, text/event-stream', 'authorization': `Bearer ${token}` },
  body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'read_note', arguments: { id: 'smoke' } } }),
})
const answer = await mcp.text()
assert(mcp.ok && answer.includes('image-ok'), `MCP read_note: ${mcp.status} ${answer.slice(0, 200)}`)
console.log('image smoke: ok')
