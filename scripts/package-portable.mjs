#!/usr/bin/env node
/**
 * Packs one release build of `fluffmind` (the SPA embedded) for one OS (PLAN-043 R8):
 * dist/portable/fluffmind-<target>.tar.gz (.zip on Windows) holding the binary, plus a
 * SHA256SUMS line. No Node runtime, no launcher: the binary is the whole app. On macOS the
 * archive also holds Fluffmind.app (ADR-027): the same binary, hard-linked (no extra size in
 * the archive), which opens its window when started from Finder. Needs `sips` and `iconutil`
 * (macOS) for the icon.
 *
 * Usage: node scripts/package-portable.mjs --target <darwin-arm64|darwin-x64|linux-x64|win-x64> --bin <path>
 */
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, chmodSync, copyFileSync, existsSync, linkSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const TARGETS = ['darwin-arm64', 'darwin-x64', 'linux-x64', 'win-x64']
// Self-check of the Info.plist versions (bundleVersions).
assert.deepEqual(bundleVersions('2.0.0-beta.3'), ['2.0.0', '203'])
assert.deepEqual(bundleVersions('2.1.0-rc.1'), ['2.1.0', '301'])
assert.deepEqual(bundleVersions('2.0.0'), ['2.0.0', '1000'])
assert.throws(() => bundleVersions('2.0.0-dev'))
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const outDir = join(root, 'dist', 'portable')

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

const entries = [name]
if (target.startsWith('darwin-')) {
  macApp(join(stage, 'Fluffmind.app'))
  entries.push('Fluffmind.app')
}

mkdirSync(outDir, { recursive: true })
const archive = join(outDir, `fluffmind-${target}.${windows ? 'zip' : 'tar.gz'}`)
rmSync(archive, { force: true })
if (windows)
  execFileSync('powershell', ['-NoProfile', '-Command', `Compress-Archive -Path '${join(stage, name)}' -DestinationPath '${archive}'`], { stdio: 'inherit' })
else
  execFileSync('tar', ['-czf', archive, '-C', stage, ...entries], { stdio: 'inherit' })
rmSync(stage, { recursive: true, force: true })

const sum = createHash('sha256').update(readFileSync(archive)).digest('hex')
appendFileSync(join(outDir, 'SHA256SUMS'), `${sum}  ${basename(archive)}\n`)
console.log(`${archive} (${(readFileSync(archive).length / 1e6).toFixed(1)} MB)`)

/**
 * macOS wants numbers: CFBundleShortVersionString is the release's `x.y.z`, CFBundleVersion a
 * build number that grows through its pre-releases to the release: alpha.N = 100+N, beta.N =
 * 200+N, rc.N = 300+N, the release 1000. Another label fails the pack (add it here first).
 */
function bundleVersions(version) {
  const [, core, label, n] = version.match(/^(\d+\.\d+\.\d+)(?:-(alpha|beta|rc)\.(\d+))?$/) ?? []
  if (!core)
    throw new Error(`No Info.plist version for ${version}: see bundleVersions`)
  return [core, label ? String({ alpha: 100, beta: 200, rc: 300 }[label] + Number(n)) : '1000']
}

/** Fluffmind.app around the staged binary: Info.plist (version from Cargo), icon from the PWA's. */
function macApp(app) {
  const contents = join(app, 'Contents')
  mkdirSync(join(contents, 'MacOS'), { recursive: true })
  mkdirSync(join(contents, 'Resources'), { recursive: true })
  linkSync(join(stage, name), join(contents, 'MacOS', 'fluffmind'))
  const [shortVersion, build] = bundleVersions(readFileSync(join(root, 'crates/fluffmind-server/Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)[1])
  writeFileSync(join(contents, 'Info.plist'), `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>io.github.chatondearu.fluffmind</string>
  <key>CFBundleName</key>
  <string>FluffMind</string>
  <key>CFBundleDisplayName</key>
  <string>FluffMind</string>
  <key>CFBundleExecutable</key>
  <string>fluffmind</string>
  <key>CFBundleIconFile</key>
  <string>fluffmind</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleShortVersionString</key>
  <string>${shortVersion}</string>
  <key>CFBundleVersion</key>
  <string>${build}</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
`)
  // iconutil wants an .iconset folder of fixed names; 512 px is the largest source.
  const iconset = join(stage, 'fluffmind.iconset')
  mkdirSync(iconset)
  const source = join(root, 'apps/web/public/icon-512.png')
  for (const [file, px] of [['16x16', 16], ['16x16@2x', 32], ['32x32', 32], ['32x32@2x', 64], ['128x128', 128], ['128x128@2x', 256], ['256x256', 256], ['256x256@2x', 512], ['512x512', 512]])
    execFileSync('sips', ['-z', String(px), String(px), source, '--out', join(iconset, `icon_${file}.png`)], { stdio: 'ignore' })
  execFileSync('iconutil', ['-c', 'icns', iconset, '-o', join(contents, 'Resources', 'fluffmind.icns')], { stdio: 'inherit' })
}
