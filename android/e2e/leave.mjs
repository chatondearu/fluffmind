// Sync on open and on leave on an emulator (card android-6), with two vaults, each on its own
// WebDAV folder, behind a door on this computer that can fail, hold an upload's answer or trickle
// a listing for ever. Usage: node android/e2e/leave.mjs <apk> [screenshot folder]
// (one device on adb, a debuggable APK; the app is uninstalled first). Environment:
// FLUFFMIND_TEST_WEBDAV_*, as for the server tests. Takes about 5 minutes: one case waits for the
// service's own time limit.
import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'
import http from 'node:http'
import { setTimeout as sleep } from 'node:timers/promises'

import { _android as android, expect } from '@playwright/test'

import { adb, airplaneMode, dumpLogs, files, launch, onDisk, PKG, shooter, start, stop, webdavFolder } from './device.mjs'

const [apk, shots = 'android-smoke'] = process.argv.slice(2)
assert(apk, 'usage: leave.mjs <apk> [screenshot folder]')
mkdirSync(shots, { recursive: true })
const shot = shooter(shots)

const env = name => process.env[name] ?? assert.fail(`${name} is not set`)
const DAV = {
  url: env('FLUFFMIND_TEST_WEBDAV_URL').replace(/\/?$/, '/'),
  user: env('FLUFFMIND_TEST_WEBDAV_USER'),
  password: env('FLUFFMIND_TEST_WEBDAV_PASSWORD'),
}
const run = Date.now()

// ── The door the phone's targets go through. ──
const door = { mode: 'pass', puts: 0, held: [], lists: 0 }
const server = http.createServer((request, response) => {
  if (door.mode === 'fail') return void response.writeHead(500).end()
  if (door.mode === 'trickle' && request.method === 'PROPFIND') {
    door.lists++
    response.writeHead(207, { 'content-type': 'application/xml' })
    // Often enough that the server's 60 s read timeout never ends the run.
    const drip = setInterval(() => response.write(' '), 20_000)
    response.on('close', () => clearInterval(drip))
    door.held.push(response)
    return
  }
  // The server gets the fourth upload and on; the phone never hears of it.
  const hold = door.mode === 'hold' && request.method === 'PUT' && ++door.puts > 3
  const forward = http.request(new URL(request.url.slice(1), DAV.url), { method: request.method, headers: request.headers }, (answer) => {
    if (hold) {
      answer.resume()
      door.held.push(response)
      return
    }
    response.writeHead(answer.statusCode, answer.headers)
    answer.pipe(response)
  })
  forward.on('error', () => response.destroy())
  request.pipe(forward)
})
const setDoor = (mode) => {
  for (const response of door.held.splice(0)) response.destroy()
  Object.assign(door, { mode, puts: 0, lists: 0 })
}
await new Promise(resolve => server.listen(18081, '127.0.0.1', resolve))

const home = () => adb('shell', 'input', 'keyevent', 'KEYCODE_HOME')
const serviceRuns = () => /ServiceRecord\{[^}]*SyncService/.test(adb('shell', 'dumpsys', 'activity', 'services', PKG))
const serviceGone = (timeout = 60_000) => expect.poll(serviceRuns, { timeout, message: 'the service is still there' }).toBe(false)
const pid = () => adb('shell', 'pidof', PKG).trim()
const noCrash = () => {
  assert.doesNotMatch(adb('logcat', '-d', '-s', 'AndroidRuntime:E'), new RegExp(PKG), 'a crash')
  assert.doesNotMatch(adb('logcat', '-d', '-s', 'ActivityManager:E'), new RegExp(`ANR in ${PKG}`), 'an ANR')
}

try { adb('uninstall', PKG) }
catch { /* not installed */ }
adb('install', apk)
adb('logcat', '-c')
airplaneMode()
adb('reverse', 'tcp:18081', 'tcp:18081')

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
const targets = vault => `/api/vaults/${vault}/sync/targets`
const status = async vault => (await ok('GET', targets(vault))).targets[0].status.status
const upToDate = async () => {
  for (const vault of ['notes', 'work']) await expect.poll(() => status(vault), { timeout: 60_000 }).toBe('ok')
}
/** Sync now, waited for, past the 10 s limit between two. */
const syncNow = async (vault) => {
  let answer
  await expect.poll(async () => (answer = await api('POST', `${targets(vault)}/nas/run`, {})).status, { timeout: 60_000 }).toBe(200)
  assert.equal(answer.body.status, 'ok', JSON.stringify(answer.body))
}
const text = async (far, name) => String(await far.read(name))

try {
  page = await launch(device)

  // Two vaults, each with its own two-way target.
  const root = files('pwd').trim()
  await ok('PUT', '/api/admin/vaults/work', { path: `${root}/files/vaults/work` })
  const far = {}
  for (const vault of ['notes', 'work']) {
    const folder = `android-leave-${vault}-${run}`
    far[vault] = await webdavFolder(DAV, folder)
    await ok('PUT', `/api/vaults/${vault}/modules/webdav`, { enabled: true })
    await ok('POST', targets(vault), {
      id: 'nas',
      kind: 'webdav',
      mode: 'sync',
      settings: { url: 'http://127.0.0.1:18081/', folder, user: DAV.user },
      secrets: { password: DAV.password },
    })
  }
  await ok('POST', '/api/notes?vault=notes', { id: 'typed', content: 'first line\n' })
  for (const vault of ['notes', 'work']) await syncNow(vault)

  // Leaving: a text typed less than the autosave pause (1.5 s) before HOME is what gets
  // uploaded, and the other vault's note with it. The 2 min after a write are far off.
  await page.goto(new URL('/v/notes/n/typed', page.url()).href)
  await ok('POST', '/api/notes?vault=work', { id: 'work-note', content: 'from the work vault\n' })
  await page.getByTestId('block-text').filter({ hasText: 'first line' }).click()
  await page.keyboard.press('End')
  await page.keyboard.type(' typed just before leaving')
  const typedAt = Date.now()
  home()
  assert(Date.now() - typedAt < 1500, 'HOME came too late to tell the autosave from the leave')
  await expect.poll(() => text(far.notes, 'typed.md'), { timeout: 60_000 }).toContain('typed just before leaving')
  await expect.poll(() => text(far.work, 'work-note.md'), { timeout: 60_000 }).toBe('from the work vault\n')
  await serviceGone()
  noCrash()
  console.log('ok: sent on leave, the service is gone')

  // Coming forward brings the far side's changes, and the open note reloads.
  await far.notes.write('typed.md', 'changed on the desktop, while the phone was away\n')
  await far.work.write('from-desktop.md', 'new on the desktop\n')
  start()
  await expect(page.getByTestId('block-text').filter({ hasText: 'changed on the desktop' })).toBeVisible({ timeout: 60_000 })
  await expect.poll(() => files('ls', 'files/vaults/work'), { timeout: 60_000 }).toContain('from-desktop.md')
  console.log('ok: received on coming forward')
  shot('leave-1-forward')

  // A run that failed is visible at the next open.
  setDoor('fail')
  await stop()
  page = await launch(device)
  await page.getByRole('button', { name: 'Open sidebar' }).click()
  await expect(page.getByTestId('snapshot-status')).toContainText('Sync needs attention', { timeout: 60_000 })
  shot('leave-2-attention')

  // A failed target is retried on leave and on open, in the same process, inside its backoff
  // (10 min): the 2 min after a write do not shorten it.
  const same = pid()
  setDoor('pass')
  await ok('POST', '/api/notes?vault=notes', { id: 'after-failure', content: 'written while failing\n' })
  home()
  await expect.poll(() => text(far.notes, 'after-failure.md'), { timeout: 60_000 }).toBe('written while failing\n')
  await serviceGone()
  start()
  await upToDate()
  setDoor('fail')
  home()
  await serviceGone()
  for (const vault of ['notes', 'work']) await expect.poll(() => status(vault), { timeout: 60_000 }).toBe('error')
  setDoor('pass')
  await far.work.write('after-failure-work.md', 'new while failing\n')
  start()
  await expect.poll(() => files('ls', 'files/vaults/work'), { timeout: 60_000 }).toContain('after-failure-work.md')
  assert.equal(pid(), same, 'the process was restarted: that would forget the backoff')

  // The process killed in the middle of a run, one upload done on the far side and not
  // recorded on the phone: the next run ends with both sides identical and no conflict copy.
  await stop()
  page = await launch(device)
  await upToDate()
  setDoor('hold')
  for (let n = 1; n <= 6; n++) await ok('POST', '/api/notes?vault=notes', { id: `batch-${n}`, content: `note ${n}\n` })
  await ok('PUT', '/api/notes/typed?vault=notes', { content: 'edited before the kill\n' })
  home()
  await expect.poll(() => door.held.length, { timeout: 60_000 }).toBeGreaterThan(0)
  await stop()
  const names = vault => files('ls', `files/vaults/${vault}`).split('\n').filter(name => name.endsWith('.md')).sort()
  assert((await far.notes.list()).length < names('notes').length, 'the kill was not in the middle of the run')
  setDoor('pass')
  page = await launch(device)
  for (const vault of ['notes', 'work']) {
    await syncNow(vault)
    assert.deepEqual((await far[vault].list()).sort(), names(vault), `${vault}: other files on the far side`)
    assert(!names(vault).some(name => name.includes('.conflict-')), `${vault}: a conflict copy`)
    for (const name of names(vault)) assert.equal(await text(far[vault], name), files('cat', `files/vaults/${vault}/${name}`), name)
  }
  assert.equal(onDisk('typed.md'), 'edited before the kill\n')
  assert.equal(names('notes').filter(name => name.startsWith('batch-')).length, 6)
  console.log('ok: killed mid-run, then identical')

  // A run held open past the limit: the service ends by itself (ours, then the system's,
  // shortened), the process lives, no crash, no ANR.
  const heldOpen = async (least, most) => {
    await stop()
    setDoor('pass')
    page = await launch(device)
    await upToDate()
    setDoor('trickle')
    const before = pid()
    const left = Date.now()
    home()
    await expect.poll(serviceRuns, { timeout: 8_000 }).toBe(true)
    await serviceGone(most)
    assert(Date.now() - left >= least, `the service ended after ${Date.now() - left} ms: nothing held it`)
    assert(door.lists > 0, 'no listing was held')
    // Past the time the system gives a service before it calls an ANR.
    await sleep(20_000)
    assert.equal(pid(), before, 'the process died')
    noCrash()
    console.log(`ok: held run, service ended after ${Date.now() - left - 20_000} ms`)
  }
  await heldOpen(150_000, 200_000)
  assert.match(adb('logcat', '-d', '-s', 'fluffmind'), /leave: time limit/)
  adb('shell', 'device_config', 'put', 'activity_manager', 'short_fgs_timeout_duration', '10000')
  try { await heldOpen(8_000, 60_000) }
  finally { adb('shell', 'device_config', 'delete', 'activity_manager', 'short_fgs_timeout_duration') }
}
catch (error) {
  dumpLogs()
  throw error
}
finally {
  shot('leave-last')
  await device.close()
  setDoor('pass')
  server.closeAllConnections()
  server.close()
}
