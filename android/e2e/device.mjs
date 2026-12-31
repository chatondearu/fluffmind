// What the emulator scripts share: `adb` (one device), the app's process and its WebView.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import { expect } from '@playwright/test'

export const PKG = 'net.neomatix.fluffmind'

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

/** Whether the app is the one on screen. */
export const inFront = () => adb('shell', 'dumpsys', 'activity', 'activities')
  .split('\n').some(line => /ResumedActivity/.test(line) && line.includes(PKG))
export const back = () => adb('shell', 'input', 'keyevent', 'KEYCODE_BACK')
/** A native screen (a dialog, a system picker), as uiautomator sees it. */
export const screen = () => {
  adb('shell', 'uiautomator', 'dump', '/sdcard/ui.xml')
  return adb('shell', 'cat', '/sdcard/ui.xml')
}
/** Taps the middle of the first node on screen that `pattern` names, once there is one. */
export const tap = async (pattern) => {
  let node
  await expect.poll(() => (node = screen().split('<node').find(n => pattern.test(n))), { timeout: 60_000 }).toBeTruthy()
  const [, x1, y1, x2, y2] = node.match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/)
  adb('shell', 'input', 'tap', String((+x1 + +x2) >> 1), String((+y1 + +y2) >> 1))
}
/** In the system's file picker: the file `name` of the Downloads folder. */
export async function pickDownload (name, beforePick = () => {}) {
  const file = new RegExp(`text="${name.replaceAll('.', '\\.')}"`)
  // The picker may open on the recent files, without this one: then go to Downloads.
  await expect.poll(screen, { timeout: 30_000 }).toMatch(/documentsui/)
  if (!file.test(screen())) {
    await tap(/content-desc="Show roots"/i)
    await tap(/text="Downloads"/i)
  }
  beforePick()
  await tap(file)
}

/** A new folder of the WebDAV server `dav` (`{ url, user, password }`), as another device sees it. */
export async function webdavFolder (dav, folder) {
  const base = `${dav.url}${folder}/`
  const headers = { authorization: `Basic ${Buffer.from(`${dav.user}:${dav.password}`).toString('base64')}` }
  assert.equal((await fetch(base, { method: 'MKCOL', headers })).status, 201, 'MKCOL')
  return {
    write: async (name, body) => assert((await fetch(base + name, { method: 'PUT', headers, body })).ok, `PUT ${name}`),
    /** `null` when the server says there is no such file; any other failure throws. */
    read: async (name) => {
      const answer = await fetch(base + name, { headers })
      if (answer.status === 404) return null
      assert(answer.ok, `GET ${name}: ${answer.status}`)
      return Buffer.from(await answer.arrayBuffer())
    },
    /** The names of the files directly in the folder. */
    list: async () => {
      const answer = await fetch(base, { method: 'PROPFIND', headers: { ...headers, depth: '1' } })
      assert.equal(answer.status, 207, 'PROPFIND')
      return [...(await answer.text()).matchAll(/<(?:\w+:)?href>([^<]*[^/<])<\//g)]
        .map(([, href]) => decodeURIComponent(href.split('/').at(-1)))
    },
  }
}

/** A prefix of the S3 store `s3` (`{ endpoint, bucket, key, secret }`), as another device sees it. */
export function s3Folder (s3, prefix) {
  const aws = (args, input) => execFileSync('aws', ['--endpoint-url', s3.endpoint, ...args], {
    input,
    stdio: ['pipe', 'pipe', 'pipe'],
    env: { ...process.env, AWS_ACCESS_KEY_ID: s3.key, AWS_SECRET_ACCESS_KEY: s3.secret, AWS_DEFAULT_REGION: 'us-east-1' },
  })
  const at = name => `s3://${s3.bucket}/${prefix}/${name}`
  return {
    write: async (name, body) => void aws(['s3', 'cp', '-', at(name)], body),
    /** `null` when the listing has no such object; any failure throws. */
    read: async (name) => {
      const key = `${prefix}/${name}`
      const keys = JSON.parse(aws(['s3api', 'list-objects-v2', '--bucket', s3.bucket, '--prefix', key,
        '--query', 'Contents[].Key', '--output', 'json']))
      return keys?.includes(key) ? aws(['s3', 'cp', at(name), '-']) : null
    },
  }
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
