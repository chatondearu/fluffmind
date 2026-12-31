// HTTPS and the sync targets on an emulator (card android-5). The far sides run on this computer,
// reached through `adb reverse`: a WebDAV server, an S3 store, and two HTTPS doors in front of
// the WebDAV server, one with a certificate of a CA installed on the emulator as a user CA, one
// of a CA that is not. Usage: node android/e2e/sync.mjs <apk> [screenshot folder]
// Needs `openssl`, `aws` and `age`; an emulator that allows `adb root`; the app is uninstalled
// first. Environment: FLUFFMIND_TEST_WEBDAV_* and FLUFFMIND_TEST_S3_*, as for the server tests.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import http from 'node:http'
import https from 'node:https'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import { _android as android, expect } from '@playwright/test'

import { adb, airplaneMode, dumpLogs, files, launch, onDisk, PKG, shooter, stop } from './device.mjs'

const [apk, shots = 'android-smoke'] = process.argv.slice(2)
assert(apk, 'usage: sync.mjs <apk> [screenshot folder]')
mkdirSync(shots, { recursive: true })
const shot = shooter(shots)

const env = name => process.env[name] ?? assert.fail(`${name} is not set`)
const DAV = {
  url: env('FLUFFMIND_TEST_WEBDAV_URL').replace(/\/?$/, '/'),
  user: env('FLUFFMIND_TEST_WEBDAV_USER'),
  password: env('FLUFFMIND_TEST_WEBDAV_PASSWORD'),
}
const S3 = {
  endpoint: env('FLUFFMIND_TEST_S3_ENDPOINT'),
  bucket: env('FLUFFMIND_TEST_S3_BUCKET'),
  key: env('FLUFFMIND_TEST_S3_KEY'),
  secret: env('FLUFFMIND_TEST_S3_SECRET'),
}
const run = Date.now()
const tmp = mkdtempSync(path.join(tmpdir(), 'fm-android-sync-'))
const file = name => path.join(tmp, name)

// ── Certificates: two CAs made for this run, each with a server certificate for 127.0.0.1. ──
const openssl = (...args) => execFileSync('openssl', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })
const newKey = ['-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes']
function certificate (name) {
  openssl('req', '-x509', ...newKey, '-days', '7', '-subj', `/CN=fluffmind test CA ${name} ${run}`,
    '-addext', 'keyUsage=critical,keyCertSign,cRLSign', '-keyout', file(`${name}-ca.key`), '-out', file(`${name}-ca.pem`))
  openssl('req', ...newKey, '-subj', '/CN=127.0.0.1', '-keyout', file(`${name}.key`), '-out', file(`${name}.csr`))
  writeFileSync(file(`${name}.ext`), 'subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n')
  openssl('x509', '-req', '-in', file(`${name}.csr`), '-CA', file(`${name}-ca.pem`), '-CAkey', file(`${name}-ca.key`),
    '-CAcreateserial', '-days', '7', '-extfile', file(`${name}.ext`), '-out', file(`${name}.pem`))
  return { key: readFileSync(file(`${name}.key`)), cert: readFileSync(file(`${name}.pem`)) }
}

/** An HTTPS door to the WebDAV server, counting what gets through and the refused handshakes. */
async function door (port, tls) {
  const seen = { requests: 0, refused: 0 }
  const server = https.createServer(tls, (request, response) => {
    seen.requests++
    const to = new URL(request.url.slice(1), DAV.url)
    const forward = http.request(to, { method: request.method, headers: request.headers }, (answer) => {
      response.writeHead(answer.statusCode, answer.headers)
      answer.pipe(response)
    })
    forward.on('error', () => response.destroy())
    request.pipe(forward)
  })
  server.on('tlsClientError', () => seen.refused++)
  await new Promise(resolve => server.listen(port, '127.0.0.1', resolve))
  return { seen, close: () => { server.closeAllConnections(); server.close() } }
}

/** Installs `pem` in the emulator's store of user CAs, as Settings does (needs `adb root`). */
async function installUserCa (pem) {
  const name = `${openssl('x509', '-subject_hash_old', '-noout', '-in', pem).trim()}.0`
  const dir = '/data/misc/user/0/cacerts-added'
  // adbd restarts: `wait-for-device` alone may answer the one about to stop.
  const restart = async (as) => {
    adb(as)
    await sleep(3000)
    adb('wait-for-device')
  }
  await restart('root')
  adb('shell', 'mkdir', '-p', dir)
  adb('push', pem, `${dir}/${name}`)
  adb('shell', `chown -R system:system ${dir} && chmod 755 ${dir} && chmod 644 ${dir}/${name} && restorecon -R ${dir}`)
  await restart('unroot')
}

// ── The far sides, read and written as another device would. ──
const davAuth = { authorization: `Basic ${Buffer.from(`${DAV.user}:${DAV.password}`).toString('base64')}` }
async function webdav (folder) {
  const base = `${DAV.url}${folder}/`
  assert.equal((await fetch(base, { method: 'MKCOL', headers: davAuth })).status, 201, 'MKCOL')
  return {
    write: async (name, body) => assert((await fetch(base + name, { method: 'PUT', headers: davAuth, body })).ok, `PUT ${name}`),
    read: async (name) => {
      const answer = await fetch(base + name, { headers: davAuth })
      return answer.ok ? Buffer.from(await answer.arrayBuffer()) : null
    },
  }
}
function s3 (prefix) {
  const aws = (args, input) => execFileSync('aws', ['--endpoint-url', S3.endpoint, 's3', ...args], {
    input,
    stdio: ['pipe', 'pipe', 'pipe'],
    env: { ...process.env, AWS_ACCESS_KEY_ID: S3.key, AWS_SECRET_ACCESS_KEY: S3.secret, AWS_DEFAULT_REGION: 'us-east-1' },
  })
  const at = name => `s3://${S3.bucket}/${prefix}/${name}`
  return {
    write: async (name, body) => void aws(['cp', '-', at(name)], body),
    read: async (name) => {
      try { return aws(['cp', at(name), '-']) }
      catch { return null }
    },
  }
}
/** `inner` as a device holding the vault's age key sees an encrypted target. */
function sealed (inner, identity, recipient) {
  writeFileSync(file('identity'), `${identity}\n`, { mode: 0o600 })
  const age = (args, input) => execFileSync('age', args, { input })
  return {
    write: (name, body) => inner.write(`${name}.age`, age(['-r', recipient], body)),
    read: async (name) => {
      const body = await inner.read(`${name}.age`)
      if (!body) return null
      assert(body.toString('latin1').startsWith('age-encryption.org/v1'), `${name} is not ciphertext`)
      assert.equal(await inner.read(name), null, `${name} is also there in clear`)
      return age(['-d', '-i', file('identity')], body)
    },
  }
}

// ── The app. ──
const trusted = certificate('installed')
const unknown = certificate('unknown')

try { adb('uninstall', PKG) }
catch { /* not installed */ }
adb('install', apk)
// A failure here prints logcat: not the lines the smoke before it left (its start error).
adb('logcat', '-c')
await installUserCa(file('installed-ca.pem'))
airplaneMode()

const doors = { trusted: await door(18443, trusted), unknown: await door(18444, unknown) }
const ports = [DAV.url, S3.endpoint].map(url => new URL(url).port).concat('18443', '18444')
for (const port of ports) adb('reverse', `tcp:${port}`, `tcp:${port}`)

const [device] = await android.devices({ omitDriverInstall: true })
assert(device, 'no device on adb')
let page

/** A call of the app's own API, with its session. */
const api = (method, url, body) => page.evaluate(async ([method, url, body]) => {
  const answer = await fetch(url, body === null ? { method } : { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
  return { status: answer.status, body: await answer.json().catch(() => null) }
}, [method, url, body ?? null])
const ok = async (method, url, body) => {
  const answer = await api(method, url, body)
  assert(answer.status < 300, `${method} ${url}: ${answer.status} ${JSON.stringify(answer.body)}`)
  return answer.body
}
const moduleStates = async () => Object.fromEntries((await ok('GET', '/api/modules'))
  .map(m => [m.id, { instance: m.instance, notes: m.vaults.notes }]))

const TARGETS = '/api/vaults/notes/sync/targets'
const status = async id => (await ok('GET', TARGETS)).targets.find(t => t.id === id)?.status?.status
/** Sync now, waited for, past the 10 s limit between two. */
const syncNow = async (id) => {
  let answer
  await expect.poll(async () => (answer = await api('POST', `${TARGETS}/${id}/run`, {})).status, { timeout: 60_000 }).toBe(200)
  assert.equal(answer.body.status, 'ok', JSON.stringify(answer.body))
}

/**
 * One target from the phone's form to its removal: test, first run and its confirm, push,
 * pull, a conflict.
 */
async function roundTrip (id, fill, remote) {
  const note = name => `${name}-${id}`
  await ok('POST', '/api/notes', { id: note('phone'), content: 'written on the phone\n' })

  await page.goto(new URL('/settings/vault?vault=notes&tab=sync', page.url()).href)
  await page.getByRole('button', { name: 'Add a target' }).click()
  const form = page.getByTestId('sync-add')
  const far = await fill(form)
  // After `fill`: choosing a kind names the target anew.
  await form.getByLabel('Name', { exact: true }).fill(id)
  // Something on the other side already: the first run waits for a confirm.
  await far.write(`${note('desktop')}.md`, 'written on the desktop\n')
  await form.getByRole('button', { name: 'Test connection' }).click()
  await expect(form.getByRole('status')).toHaveText('The connection works.')
  await form.getByRole('button', { name: 'Test and add' }).click()

  await expect.poll(() => status(id), { timeout: 60_000 }).toBe('dry-run')
  assert.equal(await far.read(`${note('phone')}.md`), null, 'nothing is uploaded before the confirm')
  const section = page.locator(`details[data-target="${id}"]`)
  if (await section.getAttribute('open') === null) await section.locator('summary').click()
  shot(`sync-${id}-first-run`)
  await section.getByRole('button', { name: 'Review and sync…' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Sync', exact: true }).click()
  await expect.poll(() => status(id), { timeout: 60_000 }).toBe('ok')
  assert.equal(onDisk(`${note('desktop')}.md`), 'written on the desktop\n')
  assert.equal(String(await far.read(`${note('phone')}.md`)), 'written on the phone\n')
  shot(`sync-${id}-up-to-date`)

  // Push, then pull.
  await ok('POST', '/api/notes', { id: note('later'), content: 'written later on the phone\n' })
  await syncNow(id)
  assert.equal(String(await far.read(`${note('later')}.md`)), 'written later on the phone\n')
  await far.write(`${note('pulled')}.md`, 'written later on the desktop\n')
  await syncNow(id)
  assert.equal(onDisk(`${note('pulled')}.md`), 'written later on the desktop\n')

  // Both sides edit one note: ours stays at the path, theirs is kept beside it, on both sides.
  const [ours, theirs] = ['edited on the phone\n', 'edited on the desktop, and longer\n']
  await far.write(`${note('phone')}.md`, theirs)
  await ok('PUT', `/api/notes/${note('phone')}`, { content: ours })
  await syncNow(id)
  assert.equal(onDisk(`${note('phone')}.md`), ours)
  const copies = files('ls', 'files/vaults/notes').split('\n').filter(f => f.startsWith(`${note('phone')}.conflict-${id}-`))
  assert.equal(copies.length, 1, `conflict copies: ${copies}`)
  assert.equal(onDisk(copies[0]), theirs)
  assert.equal(String(await far.read(copies[0])), theirs)

  await ok('DELETE', `${TARGETS}/${id}`, {})
  console.log(`ok: ${id}`)
}

async function fillWebdav (form, folder) {
  await form.getByLabel('WebDAV address (required)').fill(DAV.url)
  await form.getByLabel('Folder', { exact: true }).fill(folder)
  await form.getByLabel('User name (required)').fill(DAV.user)
  await form.getByLabel('Password (required)').fill(DAV.password)
}

try {
  page = await launch(device)

  // A fresh install: both modules allowed, the vault's switches off. A switch-off stays.
  assert.deepEqual(await moduleStates(), { webdav: { instance: true, notes: false }, s3: { instance: true, notes: false } })
  await ok('PUT', '/api/admin/modules/s3', { enabled: false })
  await stop()
  page = await launch(device)
  assert.equal((await moduleStates()).s3.instance, false, 'a switch-off stays after a restart')
  await ok('PUT', '/api/admin/modules/s3', { enabled: true })
  for (const id of ['webdav', 's3']) await ok('PUT', `/api/vaults/notes/modules/${id}`, { enabled: true })

  // HTTPS from the server: the installed CA's certificate passes, the other CA's does not.
  const probe = port => ok('POST', '/api/vaults/notes/sync/probe', {
    kind: 'webdav',
    settings: { url: `https://127.0.0.1:${port}/`, user: DAV.user },
    secrets: { password: DAV.password },
  })
  const good = await probe(18443)
  assert.equal(good.ok, true, `installed CA: ${JSON.stringify(good)}`)
  assert(doors.trusted.seen.requests > 0, 'the request went through HTTPS')
  const bad = await probe(18444)
  assert.equal(bad.ok, false, 'a certificate of an unknown CA is refused')
  assert.deepEqual({ requests: doors.unknown.seen.requests, reached: doors.unknown.seen.refused > 0 }, { requests: 0, reached: true })
  console.log(`ok: TLS (refused: ${bad.error})`)

  await roundTrip('dav', async (form) => {
    const folder = `android-dav-${run}`
    const far = await webdav(folder)
    await fillWebdav(form, folder)
    return far
  })

  await roundTrip('store', async (form) => {
    const prefix = `android-s3-${run}`
    await form.getByLabel('Kind').selectOption('s3')
    await form.getByLabel('Endpoint (required)').fill(S3.endpoint)
    await form.getByLabel('Bucket (required)').fill(S3.bucket)
    await form.getByLabel('Folder in the bucket').fill(prefix)
    await form.getByLabel('Access key ID (required)').fill(S3.key)
    await form.getByLabel('Secret access key (required)').fill(S3.secret)
    await form.getByLabel('Path-style addressing').check()
    return s3(prefix)
  })

  await roundTrip('sealed', async (form) => {
    const folder = `android-age-${run}`
    const far = await webdav(folder)
    await fillWebdav(form, folder)
    await form.getByLabel('Encrypt files on the target').check()
    const key = form.getByTestId('sync-key')
    await key.getByRole('button', { name: 'Create a key' }).click()
    await expect(key).toContainText('AGE-SECRET-KEY-1')
    const identity = (await key.innerText()).match(/AGE-SECRET-KEY-1[0-9A-Z]+/)[0]
    await key.getByLabel('I saved this key').check()
    const { recipient } = await ok('GET', '/api/vaults/notes/sync/key')
    return sealed(far, identity, recipient)
  })
}
catch (error) {
  dumpLogs()
  throw error
}
finally {
  shot('sync-last')
  await device.close()
  doors.trusted.close()
  doors.unknown.close()
}
