// The APK on an emulator, offline: write a note, end the app, read it back, edit it, and check
// the file each time. Usage: node prototypes/android/e2e/smoke.mjs <apk> [screenshot folder]
// (one device on adb, a debuggable APK). The typing goes through the WebView's DevTools, not an
// Android keyboard.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import { _android as android, expect } from '@playwright/test'

const PKG = 'io.github.chatondearu.fluffmind'
const [apk, shots = 'android-smoke'] = process.argv.slice(2)
assert(apk, 'usage: smoke.mjs <apk> [screenshot folder]')
mkdirSync(shots, { recursive: true })

const adb = (...args) => execFileSync('adb', args, { encoding: 'utf8' })
const files = (...command) => adb('shell', 'run-as', PKG, ...command)
/** The note as stored in the app's private folder. */
const onDisk = () => files('cat', 'files/vaults/notes/index.md')

adb('install', '-r', apk)
adb('shell', 'cmd', 'connectivity', 'airplane-mode', 'enable')
assert.equal(adb('shell', 'cmd', 'connectivity', 'airplane-mode').trim(), 'enabled')

const [device] = await android.devices({ omitDriverInstall: true })
assert(device, 'no device on adb')

async function launch() {
  const started = Date.now()
  adb('shell', 'am', 'start', '-W', '-n', `${PKG}/.MainActivity`)
  const page = await (await device.webView({ pkg: PKG })).page()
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

  adb('shell', 'am', 'force-stop', PKG)
  await sleep(1000)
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
  console.log(`ok, WebView ${await page.evaluate(() => navigator.userAgent)}\n${onDisk()}`)
}
catch (error) {
  // The device's own view: a crash or a start error never reaches the page.
  console.error(adb('logcat', '-d', '-t', '400', 'AndroidRuntime:E', 'chromium:I', 'DEBUG:I', 'libc:F', '*:S'))
  throw error
}
finally {
  shot('last')
  await device.close()
}
