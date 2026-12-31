// Nothing of the app's data leaves the phone by Android's backup or device-to-device transfer
// (card android-16). The system's local transport stands for the other side, told to act as a
// transfer or as a cloud: the app is backed up, uninstalled, and what the backup holds is restored
// into the app built without its rules (`no-rules.apk`), so nothing is filtered on the way in.
// First the same with that app alone: the copy must show, or the check sees nothing.
// Usage: node android/e2e/backup.mjs <apk> <no-rules.apk>
// (one device on adb, both debuggable and signed with one key). It uninstalls the app.
import assert from 'node:assert/strict'

import { _android as android, expect } from '@playwright/test'

import { adb, dumpLogs, files, launch, PKG } from './device.mjs'

const [apk, noRules] = process.argv.slice(2)
assert(apk && noRules, 'usage: backup.mjs <apk> <no-rules.apk>')

const TRANSPORT = 'com.android.localtransport/.LocalTransport'
const PARAMETERS = 'backup_local_transport_parameters'
const bmgr = (...args) => adb('shell', 'bmgr', ...args)
/** How the local transport presents itself to the system, which picks the rules by it. */
const actAs = parameters => adb('shell', 'settings', 'put', 'secure', PARAMETERS, parameters)

const uninstall = () => {
  try { adb('uninstall', PKG) }
  catch { /* not installed */ }
}
/** Every file of the app's data folder, its caches aside. */
const data = () => files('find', '.', '-type', 'f').split('\n')
  .filter(name => name && !/^\.\/(code_)?cache\//.test(name)).sort()
const backup = () => {
  const out = bmgr('backupnow', PKG)
  console.log(out.trim())
  return out.match(new RegExp(`Package ${PKG} with result: (.*)`))?.[1].trim()
}

const [device] = await android.devices({ omitDriverInstall: true })
assert(device, 'no device on adb')

// The local transport declines a full backup of zero bytes (the manifest is not counted): what
// the system answers when the rules leave no file.
const NOTHING_TO_COPY = 'Transport rejected package because it wasn\'t able to process it at the time'

/**
 * Installs `from`, writes a note, backs it up with the result `expected`, and answers what a fresh
 * install gets back.
 */
async function copied (from, expected) {
  uninstall()
  bmgr('wipe', TRANSPORT, PKG)
  adb('install', from)
  const page = await launch(device)
  const status = await page.evaluate(async () => (await fetch('/api/notes', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ id: 'kept', content: 'stays on this phone\n' }),
  })).status)
  assert(status < 300, `the note was not written: ${status}`)
  assert(data().includes('./files/fluffmind/fluffmind.db'), 'no database to copy')
  // Left, not stopped: a stopped app is not backed up.
  adb('shell', 'input', 'keyevent', 'KEYCODE_HOME')
  await expect.poll(backup, { timeout: 60_000, intervals: [5000] }).toBe(expected)
  uninstall()
  adb('install', noRules)
  const sets = bmgr('list', 'sets')
  const token = sets.match(/^\s*([0-9a-f]+)\s*:/m)?.[1]
  assert(token, `no restore set: ${sets}`)
  const restored = bmgr('restore', token, PKG)
  console.log(restored.trim())
  // With nothing kept by the transport there may be no restore to succeed.
  if (expected === 'Success') assert.match(restored, /restoreFinished: 0\b/)
  return data()
}

const enabled = /currently enabled/.test(bmgr('enabled'))
const selected = bmgr('list', 'transports').match(/^\s*\* (\S+)/m)?.[1]
try {
  bmgr('enable', 'true')
  bmgr('transport', TRANSPORT)

  actAs('is_device_transfer=true')
  const control = await copied(noRules, 'Success')
  for (const name of ['./files/fluffmind/fluffmind.db', './files/vaults/notes/kept.md']) {
    assert(control.includes(name), `without the rules, ${name} should be copied: ${control}`)
  }
  console.log(`ok: without the rules, a transfer copies ${control.length} files despite allowBackup="false"`)

  assert.deepEqual(await copied(apk, NOTHING_TO_COPY), [], 'a transfer copied data')
  console.log('ok: with the rules, a transfer finds nothing to copy')

  // As a cloud backup: `allowBackup="false"` alone refuses it.
  actAs('is_encrypted=true')
  uninstall()
  adb('install', apk)
  await launch(device)
  adb('shell', 'input', 'keyevent', 'KEYCODE_HOME')
  await expect.poll(backup, { timeout: 60_000, intervals: [5000] }).toBe('Backup is not allowed')
  console.log('ok: no cloud backup')
}
catch (error) {
  dumpLogs()
  console.error(adb('logcat', '-d', '-s', 'BackupManagerService:V', 'PFTBT:V', 'BackupRestoreController:V', 'LocalTransport:V', 'FullBackup:V'))
  throw error
}
finally {
  bmgr('wipe', TRANSPORT, PKG)
  adb('shell', 'settings', 'delete', 'secure', PARAMETERS)
  if (selected) bmgr('transport', selected)
  bmgr('enable', String(enabled))
  await device.close()
}
