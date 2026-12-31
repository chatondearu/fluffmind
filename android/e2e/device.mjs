// What the emulator scripts share: `adb` (one device), the app's process and its WebView.
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import { expect } from '@playwright/test'

export const PKG = 'io.github.chatondearu.fluffmind'

export const adb = (...args) => execFileSync('adb', args, { encoding: 'utf8' })
export const files = (...command) => adb('shell', 'run-as', PKG, ...command)
/** The note as stored in the app's private folder. */
export const onDisk = (name = 'index.md') => files('cat', `files/vaults/notes/${name}`)
export const stop = async () => {
  adb('shell', 'am', 'force-stop', PKG)
  await sleep(1000)
}
export const start = () => adb('shell', 'am', 'start', '-W', '-n', `${PKG}/.MainActivity`)

export function airplaneMode () {
  adb('shell', 'cmd', 'connectivity', 'airplane-mode', 'enable')
  const state = adb('shell', 'cmd', 'connectivity', 'airplane-mode').trim()
  if (state !== 'enabled') throw new Error(`airplane mode: ${state}`)
}

/** Starts the app and answers its page, once the vault is shown. */
export async function launch (device) {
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

/** The whole screen, as `<shots>/<name>.png`. */
export const shooter = shots => name =>
  writeFileSync(path.join(shots, `${name}.png`), execFileSync('adb', ['exec-out', 'screencap', '-p'], { maxBuffer: 2 ** 26 }))

/** The device's own view of a failure: a crash or a start error never reaches the page. */
export function dumpLogs () {
  // Cut here: logcat's `-t` counts the silenced tags' lines too.
  const log = adb('logcat', '-d', 'AndroidRuntime:E', 'chromium:I', 'DEBUG:I', 'libc:F', 'fluffmind:V', '*:S')
  console.error(log.split('\n').slice(-400).join('\n'))
  // Whether the app's process died or was started again.
  const lives = adb('logcat', '-d', '-s', 'ActivityManager:I').split('\n').filter(line => line.includes(PKG))
  console.error(lives.slice(-40).join('\n'))
}
