#!/usr/bin/env node
/**
 * Packs one release build of `fluffmind` (the SPA embedded) for one OS (PLAN-043 R8):
 * dist/portable/fluffmind-<target>.tar.gz (.zip on Windows) holding the binary, plus a
 * SHA256SUMS line. No Node runtime, no launcher: the binary is the whole app. On macOS the
 * archive also holds Fluffmind.app (ADR-027): the same binary, hard-linked (no extra size in
 * the archive), which opens its window when started from Finder. Needs `sips` and `iconutil`
 * (macOS) for the icon. linux-x64-desktop (the glibc build with the window, ADR-027 § 5) is laid
 * out like a prefix: bin/fluffmind, a .desktop entry and the icon under share/, so
 * `tar -xzf … -C ~/.local` installs it.
 *
 * Usage: node scripts/package-portable.mjs --target <darwin-arm64|darwin-x64|linux-x64|linux-x64-desktop|win-x64> --bin <path>
 */
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, chmodSync, copyFileSync, existsSync, linkSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

// The window's GApplication id (window.rs): on Wayland its app id, which the desktop matches to
// `<APP_ID>.desktop`; on X11 the window class is the program name, hence StartupWMClass.
// `Exec` names the binary on PATH (~/.local/bin; the Nix package makes it absolute).
const APP_ID = 'io.github.chatondearu.fluffmind'
const DESKTOP_ENTRY = `[Desktop Entry]
Type=Application
Name=FluffMind
GenericName=Notes
Comment=Your notes, as plain Markdown files
Exec=fluffmind
Icon=fluffmind
StartupWMClass=fluffmind
Terminal=false
Categories=Office;Utility;
`
const DESKTOP_INSTALL = `FluffMind for Linux, desktop build (a native window, WebKitGTK).

Needs WebKitGTK 4.1 (2.38 or later) and glibc 2.35 or later:
  Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-0
  Fedora:        sudo dnf install webkit2gtk4.1
  Arch:          sudo pacman -S webkit2gtk-4.1
Without it the binary does not start ("libwebkit2gtk-4.1.so.0: cannot open shared object
file"): use the fluffmind-linux-x64 archive (static, opens the browser) instead.

Install for this user (--no-overwrite-dir keeps the modes of folders you already have):
  tar -xzf fluffmind-linux-x64-desktop.tar.gz --no-overwrite-dir -C ~/.local
then start FluffMind from the app menu, or run \`fluffmind\`. The menu entry runs
\`fluffmind\` from PATH: ~/.local/bin must be on it (most distributions add it at login).
NixOS, from 2.0.0-beta.7: nix profile install github:chatondearu/fluffmind#fluffmind-desktop
`
const TARGETS = ['darwin-arm64', 'darwin-x64', 'linux-x64', 'linux-x64-desktop', 'win-x64']
// Self-check of the desktop entry: the binary on PATH, the icon and window class it installs.
assert.match(DESKTOP_ENTRY, /^\[Desktop Entry\]\n/)
for (const line of ['Type=Application', 'Exec=fluffmind', 'Icon=fluffmind', 'StartupWMClass=fluffmind', 'Terminal=false'])
  assert.ok(DESKTOP_ENTRY.split('\n').includes(line), line)
// The desktop file is named after the id the window really uses.
assert.ok(readFileSync(new URL('../crates/fluffmind-server/src/window.rs', import.meta.url), 'utf8').includes(`with_app_id("${APP_ID}")`), 'window.rs app id')
// Self-check of the Info.plist versions (bundleVersions).
assert.deepEqual(bundleVersions('2.0.0-beta.3'), ['2.0.0', '2000023'])
assert.deepEqual(bundleVersions('2.0.0'), ['2.0.0', '2000099'])
// Monotonic across releases and their pre-releases.
const order = ['2.0.0-alpha.1', '2.0.0-beta.3', '2.0.0-beta.4', '2.0.0-beta.5', '2.0.0-rc.1', '2.0.0', '2.0.1', '2.1.0-beta.1', '2.1.0', '3.0.0-alpha.0']
assert.deepEqual(order.map(v => Number(bundleVersions(v)[1])), order.map(v => Number(bundleVersions(v)[1])).sort((a, b) => a - b))
assert.equal(new Set(order.map(v => bundleVersions(v)[1])).size, order.length)
for (const bad of ['2.0.0-dev', '2.0.0-beta.20', '2.100.0'])
  assert.throws(() => bundleVersions(bad), bad)
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const outDir = join(root, 'dist', 'portable')

const args = process.argv.slice(2)
const flag = name => args[args.indexOf(name) + 1]
const target = flag('--target')
const bin = flag('--bin') && resolve(flag('--bin'))
if (!TARGETS.includes(target) || !bin || !existsSync(bin))
  throw new Error(`Usage: --target <${TARGETS.join('|')}> --bin <built fluffmind binary>`)

const windows = target === 'win-x64'
const desktop = target === 'linux-x64-desktop'
const stage = mkdtempSync(join(tmpdir(), 'fluffmind-pack-'))
const name = windows ? 'fluffmind.exe' : desktop ? 'bin/fluffmind' : 'fluffmind'
mkdirSync(dirname(join(stage, name)), { recursive: true })
copyFileSync(bin, join(stage, name))
if (!windows)
  chmodSync(join(stage, name), 0o755)

const entries = [desktop ? 'bin' : name]
if (desktop) {
  const put = (path, data) => {
    mkdirSync(dirname(join(stage, path)), { recursive: true })
    writeFileSync(join(stage, path), data)
  }
  put(`share/applications/${APP_ID}.desktop`, DESKTOP_ENTRY)
  put('share/icons/hicolor/512x512/apps/fluffmind.png', readFileSync(join(root, 'apps/web/public/icon-512.png')))
  put('share/doc/fluffmind/INSTALL', DESKTOP_INSTALL)
  entries.push('share')
}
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
 * macOS wants numbers: CFBundleShortVersionString is the release's `x.y.z`; CFBundleVersion one
 * build number that grows with every version, pre-releases included:
 * major*1000000 + minor*10000 + patch*100 + stage, stage = alpha.N → N, beta.N → 20+N,
 * rc.N → 40+N, the release 99 (N from 0 to 19; minor and patch below 100). Anything else fails
 * the pack (extend the mapping here first).
 */
function bundleVersions(version) {
  const [, major, minor, patch, label, n] = version.match(/^(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)\.(\d+))?$/) ?? []
  const stage = label ? { alpha: 0, beta: 20, rc: 40 }[label] + Number(n) : 99
  if (!major || Number(minor) > 99 || Number(patch) > 99 || (label && Number(n) > 19))
    throw new Error(`No Info.plist version for ${version}: see bundleVersions`)
  const build = Number(major) * 1e6 + Number(minor) * 1e4 + Number(patch) * 100 + stage
  return [`${major}.${minor}.${patch}`, String(build)]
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
