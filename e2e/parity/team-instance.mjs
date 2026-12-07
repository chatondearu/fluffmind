// Starts the team-shape `app` instance of the parity suite (README.md § Targets):
//
//   node e2e/parity/team-instance.mjs <fluffmind binary> <out dir> [port, default 8789]
//
// It writes its own copy of the test vault (test-vault.mjs) into <out dir>, starts
// `fluffmind serve` on it in the background in team mode (the data.js admin, Ada, is the
// first admin), waits for it, then gives it the prototype's people
// (prototypes/ui-redesign/data.js `users`, `teams`, `grants`) through the R5a API: everyone
// else joins through an invitation link, then gets their teams, disabled flag and vault
// grants, and checks them back (and that Linus, the member parity.ts signs in as for read-only
// checks, sees Handbook as owner and Archive as read). Every account's password is PASSWORD
// (parity.ts signs in with it). The server keeps
// running after the script ends (its pid is printed; log in <out dir>/fluffmind.log).
import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { openSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'

const PASSWORD = 'fluffmind-parity' // = TEAM_PASSWORD in parity.ts

const here = path.dirname(fileURLToPath(import.meta.url))
const [bin, out, port = '8789'] = process.argv.slice(2)
if (!bin || !out) {
  console.error('usage: node e2e/parity/team-instance.mjs <fluffmind binary> <out dir> [port]')
  process.exit(2)
}

const context = { window: {} }
vm.runInNewContext(readFileSync(path.join(here, '../../prototypes/ui-redesign/data.js'), 'utf8'), context)
// A JSON round trip brings the data into this realm, so deepEqual compares plain values.
const { users, teams, grants } = JSON.parse(JSON.stringify(context.window.FM_DATA))
const admin = users.find(u => u.role === 'Admin')

const vault = spawnSync(process.execPath, [path.join(here, 'test-vault.mjs'), out], { stdio: 'inherit' })
if (vault.status !== 0)
  process.exit(1)

const base = `http://127.0.0.1:${port}`
const log = path.join(path.resolve(out), 'fluffmind.log')
const server = spawn(path.resolve(bin), ['serve', '--data-dir', path.join(out, 'data'), '--port', port], {
  detached: true,
  stdio: ['ignore', openSync(log, 'a'), openSync(log, 'a')],
  env: { ...process.env, FLUFFMIND_ADMIN_EMAIL: admin.email, FLUFFMIND_ADMIN_PASSWORD: PASSWORD },
})
server.unref()

async function ready () {
  for (let i = 0; i < 150; i++) {
    if (await fetch(`${base}/health`).then(r => r.ok, () => false))
      return
    await sleep(200)
  }
  console.error(readFileSync(log, 'utf8'))
  server.kill()
  throw new Error(`${base}/health: no answer`)
}
await ready()

async function call (method, url, body, cookie) {
  const res = await fetch(new URL(url, base), {
    method,
    headers: { 'content-type': 'application/json', ...(cookie ? { cookie } : {}) },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (!res.ok)
    throw new Error(`${method} ${url}: ${res.status} ${await res.text()}`)
  return res
}

const login = await call('POST', '/login', { email: admin.email, password: PASSWORD })
const cookie = login.headers.getSetCookie().find(c => c.startsWith('fm_session='))?.split(';')[0]
assert.ok(cookie, 'sign-in sets fm_session')
// The core's writes take a JSON body, so calls without one send `{}`.
const api = async (method, url, body = {}) => (await call(method, url, method === 'GET' ? undefined : body, cookie)).json()

const teamId = {}
for (const t of teams) teamId[t.name] = (await api('POST', '/api/admin/teams', { name: t.name })).id

// An invitation names a team or a vault: a team-less account joins the first team, then leaves it.
for (const u of users.filter(u => u !== admin)) {
  const { path: link } = await api('POST', '/api/admin/invitations', { team: teamId[u.teams[0] ?? teams[0].name] })
  await call('POST', link, { name: u.name, email: u.email, password: PASSWORD })
}

const accounts = await api('GET', '/api/admin/users')
const userId = email => accounts.find(a => a.email === email).id
for (const u of users) {
  const id = userId(u.email)
  await api('PATCH', `/api/admin/users/${id}`, { name: u.name, admin: u.role === 'Admin', disabled: u.disabled })
  for (const t of u.teams) await api('PUT', `/api/admin/teams/${teamId[t]}/members/${id}`)
  if (!u.teams.length)
    await api('DELETE', `/api/admin/teams/${teamId[teams[0].name]}/members/${id}`)
}

for (const [id, list] of Object.entries(grants)) {
  for (const g of list) {
    const who = g.kind === 'team' ? teamId[g.who] : userId(users.find(u => u.name === g.who).email)
    await api('PUT', `/api/vaults/${id}/grants/${g.kind}s/${who}`, { role: g.role })
  }
}

// Self-check: the instance now answers with data.js's people.
const seeded = await api('GET', '/api/admin/teams')
for (const t of teams) assert.equal(seeded.find(s => s.name === t.name).members.length, t.members, `team ${t.name}: members`)
for (const [id, list] of Object.entries(grants)) {
  const got = await api('GET', `/api/vaults/${id}/grants`)
  const names = [...got.teams.map(t => `${t.name} ${t.role}`), ...got.users.map(u => `${u.name} ${u.role}`)].sort()
  assert.deepEqual(names, list.map(g => `${g.who} ${g.role}`).sort(), `vault ${id}: grants`)
}
const disabled = (await api('GET', '/api/admin/users')).filter(a => a.disabled).map(a => a.email)
assert.deepEqual(disabled, users.filter(u => u.disabled).map(u => u.email), 'disabled accounts')
// The member parity.ts signs in as for read-only checks (OpenOptions.user 'linus').
const member = (await call('POST', '/login', { email: 'linus@example.org', password: PASSWORD }))
  .headers.getSetCookie().find(c => c.startsWith('fm_session='))?.split(';')[0]
const roles = await (await call('GET', '/api/vaults', undefined, member)).json()
assert.deepEqual(roles, [{ id: 'handbook', role: 'owner' }, { id: 'archive', role: 'read' }], 'Linus: Handbook owner, Archive read')
console.log(`team instance on ${base} (pid ${server.pid}): ${users.length} users, ${teams.length} teams, grants on ${Object.keys(grants).join(', ')}`)
