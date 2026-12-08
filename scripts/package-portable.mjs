#!/usr/bin/env node
/**
 * Packs one release build of `fluffmind` (the SPA embedded) for one OS (PLAN-043 R8):
 * dist/portable/fluffmind-<target>.tar.gz (.zip on Windows) holding the binary alone, plus
 * a SHA256SUMS line. No Node runtime, no launcher: the binary is the whole app.
 *
 * Usage: node scripts/package-portable.mjs --target <darwin-arm64|darwin-x64|linux-x64|win-x64> --bin <path>
 */
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const TARGETS = ['darwin-arm64', 'darwin-x64', 'linux-x64', 'win-x64']
const outDir = join(resolve(dirname(fileURLToPath(import.meta.url)), '..'), 'dist', 'portable')

const args = process.argv.slice(2)
const flag = name => args[args.indexOf(name) + 1]
const target = flag('--target')
const bin = flag('--bin') && resolve(flag('--bin'))
if (!TARGETS.includes(target) || !bin || !existsSync(bin))
  throw new Error(`Usage: --target <${TARGETS.join('|')}> --bin <built fluffmind binary>`)

const windows = target === 'win-x64'
const stage = mkdtempSync(join(tmpdir(), 'fluffmind-pack-'))
const name = windows ? 'fluffmind.exe' : 'fluffmind'
copyFileSync(bin, join(stage, name))
if (!windows)
  chmodSync(join(stage, name), 0o755)

mkdirSync(outDir, { recursive: true })
const archive = join(outDir, `fluffmind-${target}.${windows ? 'zip' : 'tar.gz'}`)
rmSync(archive, { force: true })
if (windows)
  execFileSync('powershell', ['-NoProfile', '-Command', `Compress-Archive -Path '${join(stage, name)}' -DestinationPath '${archive}'`], { stdio: 'inherit' })
else
  execFileSync('tar', ['-czf', archive, '-C', stage, name], { stdio: 'inherit' })
rmSync(stage, { recursive: true, force: true })

const sum = createHash('sha256').update(readFileSync(archive)).digest('hex')
appendFileSync(join(outDir, 'SHA256SUMS'), `${sum}  ${basename(archive)}\n`)
console.log(`${archive} (${(readFileSync(archive).length / 1e6).toFixed(1)} MB)`)
