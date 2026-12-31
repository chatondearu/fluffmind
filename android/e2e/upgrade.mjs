// An update keeps the notes: version N, a note, N+1 over it. Usage:
// node android/e2e/upgrade.mjs <N.apk> <N+1.apk> <N+1 signed with another key> [screenshot folder]
// (one device on adb; the first two debuggable and signed with one key). It uninstalls the app.
import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'

import { _android as android, expect } from '@playwright/test'

import { adb, dumpLogs, launch, onDisk, PKG, shooter, stop } from './device.mjs'

const [first, next, stranger, shots = 'android-smoke'] = process.argv.slice(2)
assert(first && next && stranger, 'usage: upgrade.mjs <N.apk> <N+1.apk> <other key.apk> [screenshot folder]')
mkdirSync(shots, { recursive: true })

const versionCode = () => Number(adb('shell', 'dumpsys', 'package', PKG).match(/versionCode=(\d+)/)[1])
const installed = () => adb('shell', 'pm', 'list', 'packages', PKG).includes(PKG)

if (installed()) adb('uninstall', PKG)
adb('install', first)

const [device] = await android.devices({ omitDriverInstall: true })
assert(device, 'no device on adb')
const shot = shooter(shots)

try {
  let page = await launch(device)
  const before = versionCode()
  const status = await page.evaluate(async () => (await fetch('/api/notes', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ id: 'kept', content: 'Written by version N\n' }),
  })).status)
  assert(status < 300, `the note was not written: ${status}`)
  assert.equal(onDisk('kept.md'), 'Written by version N\n')
  await stop()

  assert.throws(() => adb('install', '-r', stranger), /INSTALL_FAILED_UPDATE_INCOMPATIBLE/, 'another key installed over')
  adb('install', '-r', next)
  assert.equal(versionCode(), before + 1, 'the next version is installed')

  page = await launch(device)
  assert.equal(onDisk('kept.md'), 'Written by version N\n')
  await page.goto(new URL('/v/notes/n/kept', page.url()).href)
  await expect(page.getByTestId('block-text').filter({ hasText: 'Written by version N' })).toBeVisible({ timeout: 30_000 })
  shot('7-upgraded')
  console.log(`ok, ${before} -> ${before + 1}, the note is there`)
}
catch (error) {
  dumpLogs()
  throw error
}
finally {
  await device.close()
}
