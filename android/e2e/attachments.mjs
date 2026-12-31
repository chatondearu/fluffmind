// Attachments on an emulator (card android-4): a file picked through "Attach file" lands in
// `attachments/`, a cancelled choice leaves the page usable, "Open in new tab" and a PDF's
// "Open" offer "Open in…" and "Save to…". Usage: node android/e2e/attachments.mjs <apk>
// [screenshot folder] (one device on adb, a debuggable APK). It clears the app's data and
// removes `ff-doc*.pdf` from Downloads.
import assert from 'node:assert/strict'
import { createHash, randomBytes } from 'node:crypto'
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import { _android as android, expect } from '@playwright/test'

import { adb, back, dumpLogs, files, inFront, launch, onDisk, pickDownload, PKG, screen, shooter, tap } from './device.mjs'

const [apk, shots = 'android-smoke'] = process.argv.slice(2)
assert(apk, 'usage: attachments.mjs <apk> [screenshot folder]')
mkdirSync(shots, { recursive: true })
const shot = shooter(shots)

const NAME = 'ff-doc.pdf'
const pdf = Buffer.concat([Buffer.from('%PDF-1.4\n'), randomBytes(20_000), Buffer.from('\n%%EOF\n')])
const digest = createHash('md5').update(pdf).digest('hex')
const local = path.join(mkdtempSync(path.join(tmpdir(), 'ff-')), NAME)
writeFileSync(local, pdf)

/** A command's output, or nothing while it fails (a file not written yet). */
const output = (command) => {
  try {
    return adb('shell', `${command} 2>/dev/null`)
  }
  catch {
    return ''
  }
}
/** Back until the app is on screen again: a system screen may take more than one. */
const comeBack = async () => {
  for (let i = 0; i < 5 && !inFront(); i++) {
    back()
    await sleep(1500)
  }
  assert(inFront(), 'the app is on screen again')
}
const shows = text => expect.poll(screen, { timeout: 30_000 }).toContain(`text="${text}"`)

adb('install', '-r', apk)
adb('shell', 'pm', 'clear', PKG)
adb('shell', 'rm', '-f', '/sdcard/Download/ff-doc*.pdf')
adb('push', local, `/sdcard/Download/${NAME}`)

const [device] = await android.devices({ omitDriverInstall: true })
assert(device, 'no device on adb')

try {
  const page = await launch(device)
  await page.evaluate(() => fetch('/api/notes', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ id: 'index', content: 'Files\n' }) }))
  const open = to => page.goto(new URL(to, page.url()).href)
  await open('/v/notes/n/index')

  const attach = async () => {
    await page.getByRole('button', { name: 'Note actions' }).click()
    await page.getByRole('menuitem', { name: 'Attach file' }).click()
    await shows('Files')
  }

  // The sources, then each way out of them without a file.
  await attach()
  await shows('Take a photo')
  await shows('Photos')
  shot('att-1-sources')
  back()
  await expect.poll(screen, { timeout: 30_000 }).not.toContain('text="Take a photo"')

  await attach()
  await tap(/text="Files"/)
  await expect.poll(screen, { timeout: 30_000 }).toMatch(/documentsui/)
  await comeBack()

  // The camera app opens without any permission of ours, and is left without a photo.
  await attach()
  await tap(/text="Take a photo"/)
  await expect.poll(inFront, { timeout: 30_000 }).toBe(false)
  await sleep(3000)
  await comeBack()

  // After the three, the input still answers.
  await attach()
  await tap(/text="Files"/)
  await pickDownload(NAME)
  await expect.poll(() => output(`run-as ${PKG} md5sum files/vaults/notes/attachments/${NAME}`), { timeout: 60_000 }).toContain(digest)
  await expect.poll(onDisk, { timeout: 30_000 }).toContain(`attachments/${NAME}`)

  /** The app's "Open in… / Save to…", asked by the page. */
  const offered = async () => {
    await shows('Open in…')
    await shows('Save to…')
  }

  /**
   * A click whose navigation the app takes over: `locator.click()` would wait for it for ever,
   * so the mouse is moved there once the element is ready. Playwright goes on holding that
   * navigation as pending, and its next locator action would wait for it too: load a page
   * (`open`) before another one.
   */
  const press = async (target) => {
    await target.click({ trial: true })
    const { x, y, width, height } = await target.boundingBox()
    await page.mouse.click(x + width / 2, y + height / 2)
  }

  // The chip's menu: `window.open`.
  await page.getByTestId('block-more').click()
  await press(page.getByRole('menuitem', { name: 'Open', exact: true }))
  await offered()
  back()

  // The media page's "Open in new tab" (`target=_blank`), then "Save to…".
  adb('shell', 'rm', '-f', '/sdcard/Download/ff-doc*.pdf')
  await open(`/v/notes/f/attachments/${NAME}`)
  await press(page.getByRole('link', { name: 'Open in new tab' }))
  await offered()
  shot('att-2-offer')
  await tap(/text="Save to…"/)
  await tap(/text="save"/i)
  await expect.poll(() => output('md5sum /sdcard/Download/ff-doc*.pdf'), { timeout: 60_000 }).toContain(digest)
  await expect.poll(inFront, { timeout: 30_000 }).toBe(true)

  // The PDF's "Open", then "Open in…": another app is handed a copy, with the system's chooser.
  await open(`/v/notes/f/attachments/${NAME}`)
  await press(page.getByTestId('attachment-card').getByRole('link', { name: 'Open', exact: true }))
  await offered()
  await tap(/text="Open in…"/)
  await expect.poll(() => output(`run-as ${PKG} sh -c 'md5sum cache/shared/*/${NAME}'`), { timeout: 60_000 }).toContain(digest)
  await expect.poll(inFront, { timeout: 30_000 }).toBe(false)
  shot('att-3-chooser')
  await comeBack()

  // Without that grant, the copy cannot be read, not even by adb's user.
  const id = files('ls', 'cache/shared').split('\n').find(Boolean).trim()
  const denied = adb('shell', `content read --uri content://${PKG}.files/${id}/${NAME} 2>&1 || true`)
  assert.match(denied, /Permission Denial|SecurityException/, denied.slice(0, 500))

  // The page was never left (asked in the page: see `press`).
  assert.equal(await page.evaluate(() => location.pathname), `/v/notes/f/attachments/${NAME}`)
  console.log('attachments ok')
}
catch (error) {
  dumpLogs()
  throw error
}
finally {
  shot('att-last')
  await device.close()
}
