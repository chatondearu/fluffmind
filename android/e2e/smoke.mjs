// The APK on an emulator, offline: write a note, end the app, read it back, edit it, and check
// the file each time; then the back gesture, a move onto a taken name, the server's lines in
// logcat and the start-error screen. Usage: node android/e2e/smoke.mjs <apk> [screenshot folder]
// (one device on adb, a debuggable APK). The typing goes through the WebView's DevTools, not an
// Android keyboard.
import assert from 'node:assert/strict'
import { execFile, execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { promisify } from 'node:util'

import { _android as android, expect } from '@playwright/test'

const PKG = 'io.github.chatondearu.fluffmind'
const [apk, shots = 'android-smoke'] = process.argv.slice(2)
assert(apk, 'usage: smoke.mjs <apk> [screenshot folder]')
mkdirSync(shots, { recursive: true })

const adb = (...args) => execFileSync('adb', args, { encoding: 'utf8' })
const files = (...command) => adb('shell', 'run-as', PKG, ...command)
/** The note as stored in the app's private folder. */
const onDisk = (name = 'index.md') => files('cat', `files/vaults/notes/${name}`)
/** Whether the app is the one on screen. */
const inFront = () => adb('shell', 'dumpsys', 'activity', 'activities')
  .split('\n').some(line => /ResumedActivity/.test(line) && line.includes(PKG))
const back = () => adb('shell', 'input', 'keyevent', 'KEYCODE_BACK')
const start = () => adb('shell', 'am', 'start', '-W', '-n', `${PKG}/.MainActivity`)
const stop = async () => {
  adb('shell', 'am', 'force-stop', PKG)
  await sleep(1000)
}
/** The native screen (the start error), as uiautomator sees it. */
const screen = () => {
  adb('shell', 'uiautomator', 'dump', '/sdcard/ui.xml')
  return adb('shell', 'cat', '/sdcard/ui.xml')
}
/** Taps the middle of the first node on screen that `pattern` names, once there is one. */
const tap = async (pattern) => {
  let node
  await expect.poll(() => (node = screen().split('<node').find(n => pattern.test(n))), { timeout: 60_000 }).toBeTruthy()
  const [, x1, y1, x2, y2] = node.match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/)
  adb('shell', 'input', 'tap', String((+x1 + +x2) >> 1), String((+y1 + +y2) >> 1))
}

adb('install', '-r', apk)
adb('shell', 'cmd', 'connectivity', 'airplane-mode', 'enable')
assert.equal(adb('shell', 'cmd', 'connectivity', 'airplane-mode').trim(), 'enabled')

const [device] = await android.devices({ omitDriverInstall: true })
assert(device, 'no device on adb')

async function launch() {
  const started = Date.now()
  start()
  // This process's WebView by its socket: asked by package, Playwright may still answer the one
  // of the process stopped just before.
  const socketName = `webview_devtools_remote_${adb('shell', 'pidof', PKG).trim()}`
  const page = await (await device.webView({ socketName })).page()
  page.setDefaultTimeout(60_000)
  await expect(page).toHaveURL(/\/v\/notes/, { timeout: 60_000 })
  await expect(page.getByRole('main')).toBeVisible({ timeout: 60_000 })
  console.log(`app shown after ${Date.now() - started} ms`)
  return page
}
/** The whole screen: the page and the system bars around it. */
const shot = name => writeFileSync(path.join(shots, `${name}.png`), execFileSync('adb', ['exec-out', 'screencap', '-p'], { maxBuffer: 2 ** 26 }))

try {
  let page = await launch()
  shot('1-empty')
  await page.getByTestId('empty-state').getByRole('button').click()
  await page.getByRole('button', { name: 'Add a block' }).click()
  await page.keyboard.type('Written offline')
  await expect.poll(onDisk, { timeout: 30_000 }).toContain('Written offline')
  shot('2-written')

  // Another app on the phone reaches the port, never the notes: adb's own user stands for it.
  const port = new URL(page.url()).port
  adb('forward', 'tcp:18788', `tcp:${port}`)
  const stranger = await fetch('http://127.0.0.1:18788/api/notes')
  assert.equal(stranger.status, 401, 'the notes are closed to other apps')

  // What the phone says about Git: snapshots off, the rest unaffected.
  const git = await page.evaluate(async () => (await (await fetch('/api/session')).json()).git)
  assert.equal(git, false, 'no git on Android')

  await stop()
  page = await launch()
  await expect(page.getByTestId('block-text').filter({ hasText: 'Written offline' })).toBeVisible({ timeout: 30_000 })
  await page.getByTestId('block-text').filter({ hasText: 'Written offline' }).click()
  await page.keyboard.press('End')
  await page.keyboard.type(', then edited')
  // The edit reaches the file with the app left (by `onPause`'s save or the autosave: this
  // does not tell them apart).
  adb('shell', 'input', 'keyevent', 'KEYCODE_HOME')
  await expect.poll(onDisk, { timeout: 30_000 }).toContain('Written offline, then edited')

  page = await launch()
  shot('3-edited')

  // A dark mode switch keeps the page and what it has not saved yet. The vault folder is made
  // read-only so that the text stays unsaved, not merely waiting for the autosave.
  const isDark = () => page.evaluate(() => matchMedia('(prefers-color-scheme: dark)').matches)
  // Playwright emulates a light scheme unless told not to: read the WebView's own.
  await page.emulateMedia({ colorScheme: null })
  adb('shell', 'cmd', 'uimode', 'night', 'no')
  await expect.poll(isDark).toBe(false)
  await page.evaluate(() => { window.sameDocument = true })
  const block = page.getByTestId('block-text').filter({ hasText: 'Written offline, then edited' })
  files('chmod', '500', 'files/vaults/notes')
  await block.click()
  await page.keyboard.press('End')
  await page.keyboard.type(' and kept')
  await sleep(4000) // past the autosave pause
  assert(!onDisk().includes('and kept'), 'the text is unsaved before the switch')
  adb('shell', 'cmd', 'uimode', 'night', 'yes')
  await expect.poll(isDark, { timeout: 30_000 }).toBe(true)
  assert.equal(await page.evaluate(() => window.sameDocument), true, 'the page was not loaded again')
  await expect(block).toContainText('and kept')
  shot('3-dark')
  files('chmod', '700', 'files/vaults/notes')
  await block.click()
  await page.keyboard.press('End')
  await page.keyboard.type('.')
  await expect.poll(onDisk, { timeout: 30_000 }).toContain('Written offline, then edited and kept.')
  adb('shell', 'cmd', 'uimode', 'night', 'no')
  await expect.poll(isDark, { timeout: 30_000 }).toBe(false)

  // A move onto a taken name is refused, and both notes stay.
  const moved = await page.evaluate(async () => {
    const send = (method, url, body) => fetch(url, { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
    for (const id of ['mine', 'taken']) await send('POST', '/api/notes', { id, content: `${id}\n` })
    const answer = await send('PATCH', '/api/notes/mine', { newId: 'taken' })
    return { status: answer.status, reason: (await answer.json()).reason }
  })
  assert.deepEqual(moved, { status: 409, reason: 'exists' })
  assert.equal(onDisk('mine.md'), 'mine\n')
  assert.equal(onDisk('taken.md'), 'taken\n')

  // Card android-12: another app listening on the phone (this script, through `adb reverse`)
  // gets nothing from the page, whether a note names it or a request is made directly.
  const got = []
  const cookies = {}
  const other = createServer((request, response) => {
    got.push(request.url)
    cookies[request.url] = Boolean(request.headers.cookie)
    response.writeHead(200, { 'access-control-allow-origin': request.headers.origin ?? '*', 'access-control-allow-credentials': 'true' })
    response.end()
  })
  await new Promise(resolve => other.listen(18789, '127.0.0.1', resolve))
  adb('reverse', 'tcp:18789', 'tcp:18789')
  // The listener is reachable from the phone: adb's own user stands for another app.
  // Not waited on with `adb()`: it would block this process, and the listener with it.
  // The `sleep` keeps `nc`'s input open: `adb reverse` drops a half-closed connection.
  const reply = await promisify(execFile)('adb', ['shell', '(echo -e "GET /reachable HTTP/1.0\\r\\n\\r"; sleep 3) | nc -w 10 127.0.0.1 18789'], { timeout: 30_000 })
  assert.match(reply.stdout, /^HTTP\/1\.1 200/, `the listener is out of reach: ${reply.stdout}${reply.stderr}`)
  assert.deepEqual(got, ['/reachable'])
  await page.evaluate(async () => {
    const send = body => fetch('/api/notes', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
    await send({ id: 'loop', content: '![a](http://127.0.0.1:18789/note.png)\n' })
  })
  await page.goto(new URL('/v/notes/n/loop', page.url()).href)
  await expect(page.getByTestId('broken-embed')).toBeVisible({ timeout: 30_000 })
  // Past the page's own checks, the activity's rule.
  await page.evaluate(() => new Promise((resolve) => {
    const img = new Image()
    img.onload = img.onerror = resolve
    img.src = 'http://127.0.0.1:18789/direct.png'
  }))
  await sleep(1000)
  assert.deepEqual(got, ['/reachable'], 'another port of the phone got a request')
  // A redirect is followed without asking the activity: it may reach the port, without the
  // session. The debugger plays the web host (cleartext to another host is refused, and the
  // phone is offline).
  await page.route('https://web.invalid/**', route => route.fulfill({
    status: 302,
    headers: {
      'location': `http://127.0.0.1:18789/${new URL(route.request().url()).pathname.slice(1)}`,
      'access-control-allow-origin': route.request().headers().origin ?? '*',
      'access-control-allow-credentials': 'true',
    },
  }))
  const load = (src, crossOrigin) => page.evaluate(([src, crossOrigin]) => new Promise((resolve) => {
    const img = new Image()
    if (crossOrigin) img.crossOrigin = crossOrigin
    img.onload = img.onerror = resolve
    img.src = src
  }), [src, crossOrigin])
  await load('https://web.invalid/redirected.png')
  await load('https://web.invalid/control.png', 'use-credentials')
  await sleep(1000)
  console.log(`redirects to another port, cookie sent: ${JSON.stringify(cookies)}`)
  // The control shows the redirect arrives and can carry the session.
  assert.equal(cookies['/control.png'], true, 'the control sent no cookie')
  assert.equal(cookies['/redirected.png'], false, 'a redirect carried the session to another port')
  await page.unroute('https://web.invalid/**')
  adb('reverse', '--remove', 'tcp:18789')
  other.close()

  // Card android-7: screenshots of the vault home, a note and each Settings section, which
  // show nothing that cannot work on a phone.
  const open = async (to) => {
    await page.goto(new URL(to, page.url()).href)
    await expect(page.getByRole('main')).toBeVisible()
    await sleep(1500)
  }
  await open('/v/notes')
  shot('ui-home')
  await open('/v/notes/n/index')
  shot('ui-note')
  await page.getByRole('button', { name: 'Open sidebar' }).click()
  await expect(page.getByRole('button', { name: 'Lock', exact: true })).toHaveCount(0)
  await sleep(500)
  shot('ui-drawer')
  const sections = page.getByRole('navigation', { name: 'Settings sections' }).getByRole('link')
  for (const [name, to] of [
    ['appearance', '/settings/appearance'],
    ['vault', '/settings/vault?vault=notes'],
    ['vault-sync', '/settings/vault?vault=notes&tab=sync'],
    ['vault-modules', '/settings/vault?vault=notes&tab=modules'],
    ['modules', '/settings/modules'],
    ['servers', '/settings/servers'],
  ]) {
    await open(to)
    await expect(sections).toHaveText(['Appearance', 'Vault', 'Modules', 'Servers'])
    shot(`ui-settings-${name}`)
  }

  // Back goes to the previous page. A force stop leaves no page to go back to.
  await stop()
  page = await launch()
  await page.getByRole('button', { name: 'Open sidebar' }).click()
  // Read once the page has settled (the vault home may redirect to a note).
  const first = page.url()
  // The drawer's row: the note's rail has a "Graph" link too.
  await page.getByTestId('sb-actions').getByRole('link', { name: 'Graph' }).click()
  await expect(page).toHaveURL(/\/graph$/)
  back()
  await expect(page).toHaveURL(first)
  assert(inFront(), 'the app is still on screen after going back one page')
  // …and from the first page it leaves the app.
  back()
  await expect.poll(inFront, { timeout: 30_000 }).toBe(false)

  assert.match(adb('logcat', '-d', '-s', 'fluffmind'), /fluffmind: serving on 127\.0\.0\.1:\d+/, 'server lines in logcat')
  console.log(`ok, WebView ${await page.evaluate(() => navigator.userAgent)}\n${onDisk()}`)

  // A start that fails says why, with the button that copies the logs.
  await stop()
  files('cp', 'files/fluffmind/fluffmind.toml', 'files/fluffmind.toml.kept')
  adb('shell', `run-as ${PKG} sh -c 'echo "[broken" > files/fluffmind/fluffmind.toml'`)
  start()
  await expect.poll(screen, { timeout: 60_000 }).toMatch(/copy logs/i)
  shot('4-start-error')
  const [, x1, y1, x2, y2] = screen().match(/text="Copy logs"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/i)
  adb('shell', 'input', 'tap', String((+x1 + +x2) >> 1), String((+y1 + +y2) >> 1))
  await sleep(2000)
  assert(inFront(), 'the app survives copying its logs')
  assert.match(adb('logcat', '-d', '-s', 'fluffmind'), /could not start/, 'the start error in logcat')
  await stop()
  files('cp', 'files/fluffmind.toml.kept', 'files/fluffmind/fluffmind.toml')

  // Card android-3: export through "Save to…", uninstall, reinstall, import the picked file.
  page = await launch()
  await page.evaluate(async () => {
    const png = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='), c => c.charCodeAt(0))
    await fetch('/api/attachments?name=pic.png', { method: 'POST', headers: { 'content-type': 'application/octet-stream' }, body: png })
  })
  const carried = ['index.md', 'mine.md', 'taken.md', 'attachments/pic.png']
  const sums = () => carried.map(name => files('md5sum', `files/vaults/notes/${name}`))
  const before = sums()
  const settings = async () => page.goto(new URL('/settings/vault?vault=notes', page.url()).href)
  await settings()
  adb('shell', 'rm', '-f', '/sdcard/Download/notes*.zip')
  await page.getByRole('button', { name: 'Export', exact: true }).click()
  await tap(/text="save"/i)
  await expect.poll(() => adb('shell', 'ls', '/sdcard/Download'), { timeout: 60_000 }).toContain('notes.zip')
  await expect.poll(inFront, { timeout: 30_000 }).toBe(true)
  // The file is created empty, then written.
  await expect.poll(() => Number(adb('shell', 'stat', '-c', '%s', '/sdcard/Download/notes.zip')), { timeout: 30_000 }).toBeGreaterThan(22)
  await sleep(2000)

  await stop()
  adb('uninstall', PKG)
  adb('install', apk)
  page = await launch()
  await settings()
  await page.getByRole('button', { name: 'Import…' }).click()
  // The picker may open on the recent files, without this one: then go to Downloads.
  await expect.poll(screen, { timeout: 30_000 }).toMatch(/documentsui/)
  if (!screen().includes('text="notes.zip"')) {
    await tap(/content-desc="Show roots"/i)
    await tap(/text="Downloads"/i)
  }
  shot('5-picker')
  await tap(/text="notes\.zip"/)
  await expect(page.getByTestId('import-added')).toBeVisible({ timeout: 60_000 })
  assert.deepEqual(sums(), before, 'notes and the attachment are back, byte for byte')
  shot('6-imported')
}
catch (error) {
  // The device's own view: a crash or a start error never reaches the page.
  // Cut here: logcat's `-t` counts the silenced tags' lines too.
  const log = adb('logcat', '-d', 'AndroidRuntime:E', 'chromium:I', 'DEBUG:I', 'libc:F', 'fluffmind:V', '*:S')
  console.error(log.split('\n').slice(-400).join('\n'))
  // Whether the app's process died or was started again.
  const lives = adb('logcat', '-d', '-s', 'ActivityManager:I').split('\n').filter(line => line.includes(PKG))
  console.error(lives.slice(-40).join('\n'))
  throw error
}
finally {
  shot('last')
  await device.close()
}
