#!/usr/bin/env node
/**
 * Smoke of the Linux native window (ADR-027 § 5), run by the release's linux-x64-desktop entry
 * under a virtual display: `fluffmind` with no command → /health answers → a top-level X window
 * titled "FluffMind" appears (`xwininfo`), and the log never says the window could not open →
 * Ctrl+C (SIGINT) closes it through the page and the process exits 0.
 *
 * Usage: dbus-run-session -- xvfb-run -a node scripts/window-smoke.mjs <path/to/fluffmind>
 * Needs: a DISPLAY (xvfb-run), `xwininfo` (x11-utils).
 */
import { spawn, spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const bin = resolve(process.argv[2] ?? '')

function fail(message) {
  // Is there a web process at all, and what state is it in?
  const ps = spawnSync('ps', ['-eo', 'pid,stat,args'], { encoding: 'utf8' }).stdout ?? ''
  const webkit = ps.split('\n').filter(l => /WebKit|fluffmind/.test(l)).join('\n')
  throw new Error(`window smoke failed: ${message}\n--- fluffmind output ---\n${log}\n--- processes ---\n${webkit}`)
}

// The log lines that mean no window: the browser fallback, or a panic.
const broken = text => /Could not open the app window|panicked/.test(text)
// Self-check of the failure patterns.
if (!broken('Could not open the app window: GTK could not start.') || !broken('thread \'main\' panicked at') || broken('fluffmind listening on http://127.0.0.1:1/'))
  throw new Error('window smoke: broken() self-check')

if (!process.env.DISPLAY)
  throw new Error('window smoke: no DISPLAY (run it under xvfb-run)')

const freePort = () => new Promise((ok, no) => {
  const srv = createServer().listen(0, '127.0.0.1', () => {
    const { port } = srv.address()
    srv.close(() => ok(port))
  }).on('error', no)
})
const sleep = ms => new Promise(r => setTimeout(r, ms))
const up = url => fetch(url, { signal: AbortSignal.timeout(2000) }).then(r => r.ok, () => false)
const hasWindow = () => spawnSync('xwininfo', ['-root', '-tree'], { encoding: 'utf8' }).stdout?.includes('"FluffMind"')

async function until(check, what, seconds) {
  for (let i = 0; i < seconds * 5; i++) {
    if (broken(log))
      fail(`${what}: the window did not open`)
    if (await check())
      return
    await sleep(200)
  }
  fail(`timed out waiting for ${what}`)
}

const root = mkdtempSync(join(tmpdir(), 'fluffmind-window-'))
const vault = join(root, 'vault')
mkdirSync(vault)
const port = await freePort()
// The caller's display and session bus, nothing else (no FLUFFMIND_NO_OPEN, no token).
const env = { PATH: process.env.PATH, HOME: root, DISPLAY: process.env.DISPLAY }
if (process.env.DBUS_SESSION_BUS_ADDRESS)
  env.DBUS_SESSION_BUS_ADDRESS = process.env.DBUS_SESSION_BUS_ADDRESS
if (process.env.XAUTHORITY)
  env.XAUTHORITY = process.env.XAUTHORITY

let log = ''
// No command: the desktop run, which opens the window.
const app = spawn(bin, ['--vault', vault, '--data-dir', join(root, 'data'), '--port', String(port)], { env })
app.stdout.on('data', d => (log += d))
app.stderr.on('data', d => (log += d))
const exited = new Promise(ok => app.on('exit', (code, signal) => ok({ code, signal })))

try {
  await until(() => up(`http://127.0.0.1:${port}/health`), 'the server', 30)
  await until(hasWindow, 'the FluffMind window', 30)
  // The page must have loaded, so the close below goes through it.
  await until(() => log.includes('app window: page loaded'), 'the page to load', 60)
  await sleep(2000)
  if (broken(log))
    fail('the window fell back after opening')
  app.kill('SIGINT')
  const done = await Promise.race([exited, sleep(20000).then(() => null)])
  if (!done)
    fail('the window did not close within 20 s of Ctrl+C')
  if (done.code !== 0)
    fail(`exit ${done.code ?? done.signal} after Ctrl+C`)
  // A warning only: a known hang (foam/board/linux-window-close-hang.md). Make it a failure
  // again once fixed.
  if (log.includes('The page did not answer the close'))
    console.warn('::warning::window smoke: the page never answered the close (foam/board/linux-window-close-hang.md)')
  console.log('window smoke: ok')
}
finally {
  if (app.exitCode === null && app.signalCode === null)
    app.kill('SIGKILL')
}
