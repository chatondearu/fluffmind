// The `app` instances of the parity suite (README.md § Targets), started by global-setup.ts
// and always stopped by its teardown:
//
// - solo (project `app`): `fluffmind serve` on the test vault (test-vault.mjs), with the
//   prototype's pinned notes (per user, R5c: set through the API, never in the vault);
// - pin / password (projects `app-pin`, `app-password`, UI-8): a solo instance on its own copy,
//   locked first with `fluffmind set-pin` / `set-password` (one stdin line): PIN, MASTER;
// - team (project `app-team`): the same on its own copy, in team mode (the data.js admin, Ada,
//   is the first admin), then given the prototype's people (prototypes/ui-redesign/data.js
//   `users`, `teams`, `grants`) through the R5a API: everyone else joins through an invitation
//   link, then gets their teams, disabled flag and vault grants. The seed checks them back (and
//   that Linus, the member parity.ts signs in as for read-only checks, sees Handbook as owner
//   and Archive as read). Every account's password is PASSWORD (parity.ts signs in with it).
//
// The server is a plain child (no detach): it is killed when start fails at any step, on
// stop(), and with the runner's process group on Ctrl+C. Log: <out dir>/fluffmind.log.
import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { openSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'

const PASSWORD = 'fluffmind-parity' // = TEAM_PASSWORD in parity.ts
// The prototype's lock secrets (app.js submitLock), so one test types the same on both targets.
const SECRETS = { pin: '123456', password: 'fluffmind' }

const here = path.dirname(fileURLToPath(import.meta.url))

const context = { window: {} }
vm.runInNewContext(readFileSync(path.join(here, '../../prototypes/ui-redesign/data.js'), 'utf8'), context)
// A JSON round trip brings the data into this realm, so deepEqual compares plain values.
const { users, teams, grants } = JSON.parse(JSON.stringify(context.window.FM_DATA))
const admin = users.find(u => u.role === 'Admin')

const answers = base => fetch(`${base}/health`).then(r => r.ok, () => false)

/**
 * Starts one instance; resolves to `{ url, stop }` once it answers (and, for team, is seeded).
 * `lock`: `pin` or `password` locks a solo instance first.
 */
export async function startInstance ({ bin, out, port, team = false, lock = 'none' }) {
  const base = `http://127.0.0.1:${port}`
  if (await answers(base))
    throw new Error(`${base} already answers /health: a parity instance left over from another run? Stop it, then run again.`)
  const vault = spawnSync(process.execPath, [path.join(here, 'test-vault.mjs'), out], { stdio: 'inherit' })
  if (vault.status !== 0)
    throw new Error(`test-vault.mjs ${out}: exit ${vault.status}`)
  if (lock === 'pin' || lock === 'password') {
    const set = spawnSync(path.resolve(bin), [`set-${lock}`, '--data-dir', path.join(out, 'data')], { input: `${SECRETS[lock]}\n`, encoding: 'utf8' })
    if (set.status !== 0)
      throw new Error(`set-${lock}: exit ${set.status}\n${set.stderr}`)
  }

  const log = path.join(path.resolve(out), 'fluffmind.log')
  const server = spawn(path.resolve(bin), ['serve', '--data-dir', path.join(out, 'data'), '--port', String(port)], {
    stdio: ['ignore', openSync(log, 'a'), openSync(log, 'a')],
    env: team ? { ...process.env, FLUFFMIND_ADMIN_EMAIL: admin.email, FLUFFMIND_ADMIN_PASSWORD: PASSWORD } : process.env,
  })
  const exited = new Promise(resolve => server.once('exit', resolve))
  const stop = async () => {
    if (server.exitCode === null && server.signalCode === null)
      server.kill()
    await exited
  }
  try {
    for (let i = 0; !(await answers(base)); i++) {
      if (server.exitCode !== null || i === 150)
        throw new Error(`${base}/health: no answer (exit ${server.exitCode}). Log:\n${readFileSync(log, 'utf8')}`)
      await sleep(200)
    }
    if (team)
      await seed(base)
    else if (SECRETS[lock])
      await seedPins(base, await unlock(base, SECRETS[lock]))
    else
      await seedPins(base)
  }
  catch (error) {
    await stop()
    throw error
  }
  return { url: base, stop }
}

async function send (base, method, url, body, cookie) {
  const res = await fetch(new URL(url, base), {
    method,
    headers: { 'content-type': 'application/json', ...(cookie ? { cookie } : {}) },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (!res.ok)
    throw new Error(`${method} ${url}: ${res.status} ${await res.text()}`)
  return res
}

/**
 * The prototype's pinned notes (app.js sidebarHtml: index, roadmap, memory/index where they
 * exist), for whoever `cookie` signs in (the solo owner without one): pins are per user (R5c).
 */
async function seedPins (base, cookie) {
  const vaults = await (await send(base, 'GET', '/api/vaults', undefined, cookie)).json()
  for (const { id } of vaults) {
    const notes = Object.keys(context.window.FM_DATA.vaults.find(v => v.id === id)?.notes ?? {})
    const pins = ['index', 'roadmap', 'memory/index'].filter(p => notes.includes(p))
    await send(base, 'PUT', `/api/vaults/${id}/prefs/pins`, { pins }, cookie)
  }
}

/** The session cookie of a solo lock opened with `secret` (`fm_session=…`). */
async function unlock (base, secret) {
  const res = await send(base, 'POST', '/login', { secret })
  const cookie = res.headers.getSetCookie().find(c => c.startsWith('fm_session='))?.split(';')[0]
  assert.ok(cookie, 'unlock sets fm_session')
  return cookie
}

async function seed (base) {
  const call = (method, url, body, cookie) => send(base, method, url, body, cookie)
  const signIn = async email => (await call('POST', '/login', { email, password: PASSWORD }))
    .headers.getSetCookie().find(c => c.startsWith('fm_session='))?.split(';')[0]

  const cookie = await signIn(admin.email)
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
  const linus = await signIn('linus@example.org')
  const roles = await (await call('GET', '/api/vaults', undefined, linus)).json()
  assert.deepEqual(roles.map(v => `${v.id} ${v.role}`), ['handbook owner', 'archive read'], 'Linus: Handbook owner, Archive read')
  // The prototype's pins, for both people the tests sign in as.
  await seedPins(base, cookie)
  await seedPins(base, linus)
  console.log(`team instance on ${base}: ${users.length} users, ${teams.length} teams, grants on ${Object.keys(grants).join(', ')}`)
}
