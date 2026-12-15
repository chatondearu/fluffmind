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
//   Settings (UI-9) adds the prototype's pending invitation and a second (Firefox) Ada session;
//   every seeded instance gets data.js's agent tokens on Handbook. Instances run with
//   FLUFFMIND_NO_OPEN (a server): an agent switch writes no credentials.toml (card A4).
//
// The server is a plain child (no detach): it is killed when start fails at any step, on
// stop(), and with the runner's process group on Ctrl+C. Log: <out dir>/fluffmind.log.
import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { mkdirSync, openSync, readFileSync, rmSync } from 'node:fs'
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
 * `lock`: `pin` or `password` locks a solo instance first. `only`: that vault alone, and a team
 * instance with its first admin only (data.js's people and grants name all three vaults).
 * `env`: more variables for the server (github.spec.ts: `FLUFFMIND_GIT_SSH`). `fresh`: a blank
 * solo data dir, no test vault and no seed: the binary creates its default vault `notes` in
 * `<out>/vaults/notes` (welcome.spec.ts).
 */
export async function startInstance ({ bin, out, port, team = false, lock = 'none', only, env = {}, fresh = false }) {
  const base = `http://127.0.0.1:${port}`
  if (await answers(base))
    throw new Error(`${base} already answers /health: a parity instance left over from another run? Stop it, then run again.`)
  if (fresh) {
    rmSync(out, { recursive: true, force: true })
    mkdirSync(out, { recursive: true })
    env = { ...env, FLUFFMIND_DEFAULT_VAULT: path.resolve(out, 'vaults/notes') }
  }
  else {
    const vault = spawnSync(process.execPath, [path.join(here, 'test-vault.mjs'), out, ...(only ? [only] : [])], { stdio: 'inherit' })
    if (vault.status !== 0)
      throw new Error(`test-vault.mjs ${out}: exit ${vault.status}`)
  }
  if (lock === 'pin' || lock === 'password') {
    const set = spawnSync(path.resolve(bin), [`set-${lock}`, '--data-dir', path.join(out, 'data')], { input: `${SECRETS[lock]}\n`, encoding: 'utf8' })
    if (set.status !== 0)
      throw new Error(`set-${lock}: exit ${set.status}\n${set.stderr}`)
  }

  const log = path.join(path.resolve(out), 'fluffmind.log')
  // A server, not a desktop (card A4): an agent switch never writes the user's credentials.toml.
  env = { FLUFFMIND_NO_OPEN: '1', ...env }
  let server, exited
  const launch = async () => {
    server = spawn(path.resolve(bin), ['serve', '--data-dir', path.join(out, 'data'), '--port', String(port)], {
      stdio: ['ignore', openSync(log, 'a'), openSync(log, 'a')],
      env: team
        ? { ...process.env, ...env, FLUFFMIND_ADMIN_EMAIL: admin.email, FLUFFMIND_ADMIN_PASSWORD: PASSWORD }
        : { ...process.env, ...env },
    })
    exited = new Promise(resolve => server.once('exit', resolve))
    for (let i = 0; !(await answers(base)); i++) {
      if (server.exitCode !== null || i === 150)
        throw new Error(`${base}/health: no answer (exit ${server.exitCode}). Log:\n${readFileSync(log, 'utf8')}`)
      await sleep(200)
    }
  }
  const stop = async () => {
    if (server.exitCode === null && server.signalCode === null)
      server.kill()
    await exited
  }
  try {
    await launch()
    if (team) {
      if (!only)
        await seed(base)
    }
    else if (!fresh) {
      const cookie = SECRETS[lock] ? await unlock(base, SECRETS[lock]) : undefined
      await seedPins(base, cookie)
      await seedTokens(base, cookie)
    }
  }
  catch (error) {
    await stop()
    throw error
  }
  /** Stops the server, then starts it again on the same data dir and port (a server back after an outage). */
  const restart = async () => {
    await stop()
    try {
      await launch()
    }
    catch (error) {
      await stop()
      throw error
    }
  }
  return { url: base, stop, restart }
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

/**
 * The prototype's agent tokens (data.js `tokens`) on Handbook, agent access on (R6), for the
 * Settings → Agents tests (UI-9). Their secrets are never used.
 */
async function seedTokens (base, cookie) {
  await send(base, 'PATCH', '/api/vaults/handbook/agent', { agentEnabled: true }, cookie)
  for (const t of context.window.FM_DATA.tokens)
    await send(base, 'POST', '/api/vaults/handbook/agent/tokens', { name: t.name, scope: t.scope }, cookie)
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
  // Settings → Agents (card A4): Handbook's agent access and tokens, as on the solo instances.
  await seedTokens(base, cookie)
  // Settings (UI-9): the prototype's pending invitation (team core · Handbook write, in 6 d)
  // and Ada's other session (Firefox on Linux).
  await api('POST', '/api/admin/invitations', { team: teamId.core, vault: 'handbook', role: 'write', expiresInHours: 144 })
  const firefox = await fetch(new URL('/login', base), {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'user-agent': 'Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0' },
    body: JSON.stringify({ email: admin.email, password: PASSWORD }),
  })
  assert.ok(firefox.ok, `Firefox sign-in: ${firefox.status}`)
  console.log(`team instance on ${base}: ${users.length} users, ${teams.length} teams, grants on ${Object.keys(grants).join(', ')}`)
}
