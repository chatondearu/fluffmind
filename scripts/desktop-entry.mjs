/** The desktop entry of the Linux packages: the desktop archive, the .deb, .rpm and AppImage. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

// The window's GApplication id (window.rs): on Wayland its app id, which the desktop matches to
// `<APP_ID>.desktop`; on X11 the window class is the program name, hence StartupWMClass.
// `Exec` names the binary on PATH (~/.local/bin, /usr/bin; the Nix package makes it absolute).
export const APP_ID = 'io.github.chatondearu.fluffmind'
export const DESKTOP_ENTRY = `[Desktop Entry]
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

// Self-check of the desktop entry: the binary on PATH, the icon and window class it installs.
assert.match(DESKTOP_ENTRY, /^\[Desktop Entry\]\n/)
for (const line of ['Type=Application', 'Exec=fluffmind', 'Icon=fluffmind', 'StartupWMClass=fluffmind', 'Terminal=false'])
  assert.ok(DESKTOP_ENTRY.split('\n').includes(line), line)
// The desktop file is named after the id the window really uses.
assert.ok(readFileSync(new URL('../crates/fluffmind-server/src/window.rs', import.meta.url), 'utf8').includes(`with_app_id("${APP_ID}")`), 'window.rs app id')
