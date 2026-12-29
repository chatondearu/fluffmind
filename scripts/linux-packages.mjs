#!/usr/bin/env node
/**
 * The installable Linux packages of the desktop build (the glibc binary with the window,
 * ADR-027 § 5), next to its archive: dist/portable/fluffmind-linux-x64.{deb,rpm,AppImage},
 * each with a SHA256SUMS line.
 *
 * - .deb / .rpm: /usr/bin/fluffmind, the menu entry and icon; WebKitGTK is a declared
 *   dependency. No repository: updates are manual.
 * - AppImage: carries WebKitGTK and its library closure, minus what must come from the machine
 *   (glibc, the graphics stack, fonts: EXCLUDE). The app itself offers its menu entry
 *   (`appimage.rs`).
 *
 * Run on the oldest system supported (ubuntu-22.04): the AppImage takes its libraries from it.
 * Needs: dpkg-deb, rpmbuild (deb, rpm); patchelf, mksquashfs, glib-compile-schemas, the
 * network (appimage).
 *
 * Usage: node scripts/linux-packages.mjs --bin <fluffmind> [--only deb,rpm,appimage]
 */
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { APP_ID, DESKTOP_ENTRY } from './desktop-entry.mjs'

// The AppImage type 2 runtime the squashfs is appended to, pinned by release tag (not the
// rolling `continuous`) and digest.
const RUNTIME = {
  url: 'https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64',
  sha256: '2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d',
}

const MULTIARCH = 'x86_64-linux-gnu'
const LIBEXEC = `/usr/lib/${MULTIARCH}/webkit2gtk-4.1`
const GIO_MODULES = `/usr/lib/${MULTIARCH}/gio/modules`
// Loaded by GIO at run time: TLS (without it, no https in the window), and the proxy resolvers
// of a native install: libproxy (http_proxy, https_proxy, no_proxy) and GNOME's system proxy,
// read through dconf.
const MODULES = ['libgiognutls.so', 'libgiolibproxy.so', 'libgiognomeproxy.so', 'libdconfsettings.so']
// Paths compiled into the bundled libraries (WebKit's helpers, GIO's modules, GnuTLS's CA
// certificates), rewritten in place to the same number of bytes, relative to the working folder
// the app gives the window (`appimage::work_dir`). No variable that children would inherit.
const REWRITES = [
  [LIBEXEC, `././/lib/${MULTIARCH}/webkit2gtk-4.1`],
  [GIO_MODULES, `././/lib/${MULTIARCH}/gio/modules`],
  // libproxy's plugins, none bundled: the machine's own would load other libraries (a second
  // JavaScriptCore among them) into the app.
  [`/usr/lib/${MULTIARCH}/libproxy`, `././/lib/${MULTIARCH}/libproxy`],
  ['/etc/ssl/certs/ca-certificates.crt', `${'./'.repeat(14)}ca.pem`],
]

// Never bundled (the AppImage excludelist): the C and C++ runtimes, the graphics stack and the
// font libraries must match the machine's drivers and configuration.
const EXCLUDE = /^(?:ld-linux.*|lib(?:c|m|dl|pthread|rt|resolv|util|nsl|stdc\+\+|gcc_s|GL|EGL|GLX|GLdispatch|OpenGL|GLESv2|drm|gbm|glapi|X11|X11-xcb|xcb|xcb-dri2|xcb-dri3|wayland-client|fontconfig|freetype|harfbuzz|fribidi|expat|z|com_err|gpg-error|ICE|SM|uuid|asound|thai|gmp))\.so[.\d]*$/

// Self-checks: a rewrite keeps the length; the excludelist takes the machine's libraries and
// leaves the bundled ones.
for (const [from, to] of REWRITES)
  assert.equal(to.length, from.length, from)
for (const host of ['libc.so.6', 'libstdc++.so.6', 'libEGL.so.1', 'libwayland-client.so.0', 'ld-linux-x86-64.so.2'])
  assert.match(host, EXCLUDE, host)
for (const bundled of ['libwebkit2gtk-4.1.so.0', 'libgtk-3.so.0', 'libcairo.so.2', 'libwayland-cursor.so.0', 'libxcb-render.so.0'])
  assert.doesNotMatch(bundled, EXCLUDE, bundled)

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const outDir = join(root, 'dist', 'portable')
const args = process.argv.slice(2)
const flag = name => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined)
const bin = flag('--bin') && resolve(flag('--bin'))
const only = (flag('--only') ?? 'deb,rpm,appimage').split(',')
const builders = { deb, rpm, appimage }
if (!bin || !existsSync(bin) || !only.every(kind => kind in builders))
  throw new Error('Usage: --bin <built fluffmind binary> [--only deb,rpm,appimage]')
const version = readFileSync(join(root, 'crates/fluffmind-server/Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)[1]
// `~` sorts a pre-release before its release, for dpkg and rpm alike.
const packageVersion = version.replace('-', '~')
const summary = 'Notes as plain Markdown files, in their own window'
const icon = readFileSync(join(root, 'apps/web/public/icon-512.png'))

mkdirSync(outDir, { recursive: true })
for (const kind of only) {
  const stage = mkdtempSync(join(tmpdir(), `fluffmind-${kind}-`))
  const out = join(outDir, `fluffmind-linux-x64.${kind === 'appimage' ? 'AppImage' : kind}`)
  rmSync(out, { force: true })
  await builders[kind](stage, out)
  rmSync(stage, { recursive: true, force: true })
  const data = readFileSync(out)
  appendFileSync(join(outDir, 'SHA256SUMS'), `${createHash('sha256').update(data).digest('hex')}  ${basename(out)}\n`)
  console.log(`${out} (${(data.length / 1e6).toFixed(1)} MB)`)
}

function put(path, data, mode = 0o644) {
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, data)
  chmodSync(path, mode)
}

/** The binary, menu entry and icon under `<dir>/usr`. */
function prefix(dir) {
  put(join(dir, 'usr/bin/fluffmind'), readFileSync(bin), 0o755)
  put(join(dir, `usr/share/applications/${APP_ID}.desktop`), DESKTOP_ENTRY)
  put(join(dir, 'usr/share/icons/hicolor/512x512/apps/fluffmind.png'), icon)
}

function deb(stage, out) {
  // The stage is the package's root folder: not mkdtemp's 0700.
  chmodSync(stage, 0o755)
  prefix(stage)
  put(join(stage, 'DEBIAN/control'), `Package: fluffmind
Version: ${packageVersion}
Architecture: amd64
Maintainer: chatondearu <chatondearu@users.noreply.github.com>
Section: utils
Priority: optional
Installed-Size: ${Math.ceil(statSync(bin).size / 1024)}
Depends: libc6 (>= 2.35), libgcc-s1, libgtk-3-0, libwebkit2gtk-4.1-0 (>= 2.38)
Recommends: git, openssh-client, xdg-utils
Homepage: https://github.com/chatondearu/fluffmind
Description: ${summary}
 FluffMind keeps your notes as Markdown files in folders you choose.
`)
  execFileSync('dpkg-deb', ['--root-owner-group', '--build', stage, out], { stdio: 'inherit' })
}

function rpm(stage) {
  const files = join(stage, 'files')
  prefix(files)
  // Dependencies by soname, not package name: Fedora and openSUSE name WebKitGTK differently.
  const spec = join(stage, 'fluffmind.spec')
  writeFileSync(spec, `%global debug_package %{nil}
%global __os_install_post %{nil}
Name: fluffmind
Version: ${packageVersion}
Release: 1
Summary: ${summary}
License: MIT
URL: https://github.com/chatondearu/fluffmind
AutoReqProv: no
Requires: libc.so.6(GLIBC_2.35)(64bit)
Requires: libgtk-3.so.0()(64bit)
Requires: libwebkit2gtk-4.1.so.0()(64bit)
Recommends: git
Recommends: openssh-clients
Recommends: xdg-utils

%description
FluffMind keeps your notes as Markdown files in folders you choose.

%install
mkdir -p %{buildroot}
cp -a ${files}/. %{buildroot}/

%files
/usr/bin/fluffmind
/usr/share/applications/${APP_ID}.desktop
/usr/share/icons/hicolor/512x512/apps/fluffmind.png
`)
  execFileSync('rpmbuild', ['-bb', '--define', `_topdir ${stage}/rpm`, spec], { stdio: 'inherit' })
  const built = join(stage, 'rpm/RPMS/x86_64')
  copyFileSync(join(built, readdirSync(built)[0]), join(outDir, 'fluffmind-linux-x64.rpm'))
}

function isElf(file) {
  return readFileSync(file).subarray(0, 4).toString('latin1') === '\x7FELF'
}

/** The shared objects `file` loads, as `[soname, path]`. */
function needed(file) {
  const lines = execFileSync('ldd', [file], { encoding: 'utf8' }).split('\n')
  const missing = lines.filter(l => l.includes('not found'))
  assert.equal(missing.length, 0, `${file}: ${missing.join(', ')}`)
  return lines.flatMap((l) => {
    const m = l.match(/^\s*(\S+) => (\/\S+)/)
    return m ? [[m[1], m[2]]] : []
  })
}

// A declaration, hoisted: the builders run above this line.
function walk(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(e => (e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)]))
}

async function appimage(stage, out) {
  const response = await fetch(RUNTIME.url)
  assert.ok(response.ok, `runtime: HTTP ${response.status}`)
  const runtime = Buffer.from(await response.arrayBuffer())
  assert.equal(createHash('sha256').update(runtime).digest('hex'), RUNTIME.sha256, 'runtime digest')

  const dir = join(stage, 'AppDir')
  prefix(dir)
  const lib = join(dir, 'usr/lib')
  const libexec = join(lib, MULTIARCH, 'webkit2gtk-4.1')
  cpSync(LIBEXEC, libexec, { recursive: true, dereference: true })

  const modules = MODULES.map(name => join(GIO_MODULES, name))
  mkdirSync(join(lib, MULTIARCH, 'gio/modules'), { recursive: true })
  for (const name of MODULES)
    copyFileSync(join(GIO_MODULES, name), join(lib, MULTIARCH, 'gio/modules', name))

  // The closure of the binary, of WebKit's helpers and of GIO's modules, under each
  // library's soname.
  const queue = [bin, ...walk(libexec).filter(isElf), ...modules]
  const bundled = new Set()
  // Every file taken from the build machine, for its package's licence.
  const sources = [join(LIBEXEC, 'WebKitNetworkProcess'), ...modules]
  for (const file of queue) {
    for (const [soname, path] of needed(file)) {
      if (EXCLUDE.test(soname) || bundled.has(soname))
        continue
      bundled.add(soname)
      sources.push(path)
      copyFileSync(path, join(lib, soname))
      chmodSync(join(lib, soname), 0o755)
    }
  }
  assert.ok(bundled.has('libwebkit2gtk-4.1.so.0'), 'WebKitGTK bundled')

  const rewritten = new Map(REWRITES.map(([from]) => [from, 0]))
  for (const soname of bundled) {
    const path = join(lib, soname)
    const data = readFileSync(path)
    let changed = false
    for (const [from, to] of REWRITES) {
      for (let at = data.indexOf(from); at >= 0; at = data.indexOf(from, at + 1)) {
        data.write(to, at, 'latin1')
        rewritten.set(from, rewritten.get(from) + 1)
        changed = true
      }
    }
    if (changed)
      writeFileSync(path, data)
  }
  for (const [from, count] of rewritten)
    assert.ok(count > 0, `no ${from} string to rewrite in the bundled libraries`)

  licences(dir, sources)

  // RUNPATH instead of LD_LIBRARY_PATH: git, ssh and the browser the app starts keep the
  // machine's libraries.
  for (const file of [join(dir, 'usr/bin/fluffmind'), ...walk(lib)]) {
    if (!isElf(file))
      continue
    const up = relative(dirname(file), lib)
    execFileSync('patchelf', ['--set-rpath', up ? `$ORIGIN/${up}` : '$ORIGIN', file], { stdio: 'inherit' })
  }

  // GTK's file chooser and GNOME's proxy module abort without their schemas; the machine's own
  // come first.
  assert.ok(existsSync('/usr/share/glib-2.0/schemas/org.gnome.system.proxy.gschema.xml'), 'proxy schema')
  const schemas = join(dir, 'usr/share/glib-2.0/schemas')
  mkdirSync(schemas, { recursive: true })
  execFileSync('glib-compile-schemas', ['--targetdir', schemas, '/usr/share/glib-2.0/schemas'], { stdio: 'inherit' })

  put(join(dir, 'AppRun'), `#!/bin/sh
APPDIR="\${APPDIR:-$(dirname "$(readlink -f "$0")")}"
export APPDIR
export XDG_DATA_DIRS="\${XDG_DATA_DIRS:-/usr/local/share:/usr/share}:$APPDIR/usr/share"
exec "$APPDIR/usr/bin/fluffmind" "$@"
`, 0o755)
  put(join(dir, `${APP_ID}.desktop`), DESKTOP_ENTRY)
  put(join(dir, 'fluffmind.png'), icon)
  symlinkSync('fluffmind.png', join(dir, '.DirIcon'))

  const squashfs = join(stage, 'fs.squashfs')
  execFileSync('mksquashfs', [dir, squashfs, '-root-owned', '-noappend', '-comp', 'zstd', '-quiet'], { stdio: 'inherit' })
  writeFileSync(out, Buffer.concat([runtime, readFileSync(squashfs)]))
  chmodSync(out, 0o755)
  console.log(`bundled ${bundled.size} libraries; ${[...rewritten.values()].join(' + ')} paths rewritten`)
}

/** The dpkg package that installed `file`, under `/usr` or not (merged /usr). */
function owner(file) {
  const real = realpathSync(file)
  for (const path of new Set([file, real, real.replace(/^\/usr/, ''), `/usr${file}`])) {
    try {
      return execFileSync('dpkg-query', ['-S', path], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).split(': ')[0].split(',')[0]
    }
    catch {}
  }
  throw new Error(`no package owns ${file}: its licence cannot be shipped`)
}

/**
 * What redistributing the bundled libraries (LGPL among them) asks: each package's copyright
 * file, the licence texts they name, and where its source is.
 */
function licences(dir, files) {
  const doc = join(dir, 'usr/share/doc')
  const rows = []
  for (const name of [...new Set(files.map(owner))].sort()) {
    const short = name.split(':')[0]
    put(join(doc, short, 'copyright'), readFileSync(`/usr/share/doc/${short}/copyright`))
    const [source, sourceVersion] = execFileSync('dpkg-query', ['-W', '-f=${source:Package} ${source:Version}', name], { encoding: 'utf8' }).split(' ')
    rows.push(`${short}: https://launchpad.net/ubuntu/+source/${source}/${sourceVersion}`)
  }
  cpSync('/usr/share/common-licenses', join(doc, 'common-licenses'), { recursive: true, dereference: true })
  put(join(doc, 'SOURCES'), `This AppImage carries unmodified libraries of Ubuntu 22.04, but for the file paths written
into WebKitGTK, GLib, GnuTLS and libproxy (scripts/linux-packages.mjs in
https://github.com/chatondearu/fluffmind). Each package's licence is in <package>/copyright
here; its source:

${rows.join('\n')}
`)
}
