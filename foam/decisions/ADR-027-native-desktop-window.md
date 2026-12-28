# ADR-027 — Desktop mode opens a native window (system WebView in the same binary)

- **Status**: accepted (owner, 2026-12-09: "the app must open in its own window, like we already did for the neomind console app")
- **Date**: 2026-12-09
- **Tags**: #architecture #desktop #packaging
- **Board**: [[../board/native-window|native-window]]
- **Amends**: [[../architecture/refactor-direction-2026-12|refactor direction]] § 4 non-goal "No Electron/Tauri shell": a system WebView window inside the binary is allowed; Electron and the Tauri framework stay out
- **Builds on**: [[ADR-021-rust-core-single-binary|ADR-021]] (one binary), the desktop light mode of [[../board/desktop-light-mode|desktop-light-mode]] (#204)

## Context

Desktop light mode (#204) made `fluffmind` with no command serve on loopback and open the
default browser. After using it, the owner wants a real app window, as neomind's console already
has: a browser tab gets lost among others, carries the browser's chrome and closes without
stopping the server. The vision non-goal ruled out "an Electron/Tauri shell" to keep one small
binary and no JavaScript runtime.

## Decision

1. **Optional cargo feature `window`** on `fluffmind-server`: `wry` 0.53 (the system WebView:
   WKWebView on macOS, WebView2 on Windows, WebKitGTK on Linux) and `tao` 0.34 for the window and
   event loop, plus `muda` on macOS for the menu bar (Quit, and the Edit menu WKWebView needs for
   copy/paste/undo). The versions and the code follow neomind's console window. No Electron, no
   Tauri framework, no bundled browser engine: the binary links the OS WebView.
2. **When it opens.** The no-command run's opening decision (`desktop::Launch::show`) picks the
   window when the build has it and `--browser` was not given; every existing refusal stays
   (`--no-open`, `FLUFFMIND_NO_OPEN`, off loopback, in a container, no display). `serve --open`
   keeps the browser. A window that cannot open (no WebView2 runtime) falls back to the browser.
3. **Lifetime.** The window runs on the main thread (macOS requires it) and the server on the
   tokio workers. Closing the window (its button, Cmd-W, the menu's Quit / Cmd-Q) ends the
   process, after the page has saved: a WebView close has no `beforeunload`, so the window asks
   the page through one hook, `window.__fluffmindClose` (`apps/web/app/utils/window-close.ts`,
   no general IPC bridge): `start()` makes every open editor save now and wait for its saves in
   flight; if any editor still holds edits its file does not (a failed save, a 409, a board
   whose YAML does not parse), the app's own dialog asks "Close anyway" or "Stay"
   (`WindowCloseDialog`; dismissed or unmounted unanswered: stay). The window polls `state()`
   every 100 ms (`desktop::CloseFlow`, `close_step`): `stay` keeps it open; saves past 10 s no
   longer hold it; the question to the user has no limit; a page without the hook (the lock
   page) closes at once; a page that has not answered for 5 s (its script hung) closes without
   its saves (logged). Then the window hides, the server drains (bounded at 2 s) and the process
   ends. When a fluffmind already answers `/health` on the port, the run opens a window on it
   and exits when the window closes (after the same save): the other server keeps running.
   Ctrl+C or SIGTERM in the terminal goes through the same close (the drain waits for it); past
   the save limit plus 5 s the process ends anyway, a question to the user then unanswered.
4. **The window shows the app only.** Only the app origin loads, in any frame
   (`desktop::route`); every other navigation is dropped, wherever it comes from (a frame, a
   script). A click on a link in the top frame that leaves the app, or points at the app's own
   `/api/…` files (an attachment, a PDF: the window has no back button), goes through
   `window.open` (an injected script, `desktop::LINKS_JS`), and new-window requests and downloads
   open in the default browser (or mail app) when they are `http(s)` / `mailto:` addresses; any
   other scheme is dropped. No devtools in release builds (wry's `devtools` feature is off;
   debug builds enable them). The WebView keeps its data in `<data dir>/webview` (WebView2 would
   otherwise write `<exe>.WebView2` next to the executable). The window remembers nothing
   (size, position).
5. **Where it ships.** macOS (arm64, x64) and Windows release builds enable `window`. The Linux
   x64 build stays static musl and the Docker image builds without it: WebKitGTK is a dynamic
   library. CI's `rust` job clippies the feature on Linux (with WebKitGTK installed) so its code
   stays checked; the macOS and Windows builds of it run in `release-portable.yml`.
   **Amended 2026-12-13 (owner, ships in 2.0.0-beta.7):** Linux gets the window too, as a
   **second** archive, `fluffmind-linux-x64-desktop.tar.gz`: a glibc, dynamically linked build
   with `window` (wry/tao on WebKitGTK 4.1), built on `ubuntu-22.04` (glibc 2.35 is its floor),
   laid out as a prefix (`bin/fluffmind`, `share/applications/io.github.chatondearu.fluffmind.desktop`,
   the PWA icon under `share/icons/hicolor/512x512/apps/`, `share/doc/fluffmind/INSTALL` naming
   the runtime dependency `libwebkit2gtk-4.1-0` / `webkit2gtk4.1`, 2.38+), so
   `tar -xzf … --no-overwrite-dir -C ~/.local` installs it. The window's GApplication id is
   `io.github.chatondearu.fluffmind` (the macOS bundle id; GLib refuses an id without a dot),
   which Wayland uses to match the desktop file. Before a tag publishes, the release entry runs
   a real window under Xvfb (`scripts/window-smoke.mjs`: opens, then closes on Ctrl+C).
   The static musl `fluffmind-linux-x64` archive, the image and the Homebrew formula stay
   without the window. NixOS gets it from the flake: `packages.x86_64-linux.fluffmind-desktop`
   (`nix/fluffmind-desktop.nix`) fetches that archive and patches it against nixpkgs' WebKitGTK
   (`autoPatchelfHook`, `wrapGAppsHook3`); its version and hash (`nix/fluffmind-desktop.json`)
   are bumped with the formula after each release (`scripts/bump-formula.sh`). On Linux every
   refusal of § 2 stays (no `DISPLAY` / `WAYLAND_DISPLAY`, a container, `--no-open`,
   `--browser`); GTK failing to start at run time (tao panics there) is caught and the browser
   opens instead, logged.
7. **Installable Linux packages** (amended 2026-12-28, maintainer, ships in 2.0.0; tried first
   as 2.0.0-rc.2). Installing on Linux must be as easy as an `.exe` or `.apk`: the release also
   ships `fluffmind-linux-x64.deb`, `.rpm` and `.AppImage`, built from the desktop build's
   binary (`scripts/linux-packages.mjs`). The archives, NixOS and Arch are unchanged.
   - `.deb` / `.rpm`: `/usr/bin/fluffmind`, menu entry, icon; WebKitGTK 4.1 a declared
     dependency (by soname in the `.rpm`: Fedora and openSUSE name the package differently).
     No package repository: updates are manual. Not signed.
   - AppImage: **bundles WebKitGTK** and its library closure from Ubuntu 22.04, without glibc,
     libstdc++, the graphics stack (GL, EGL, GLESv2, GBM, DRM, X11, Wayland client), the font
     libraries and ALSA, which the machine provides (`EXCLUDE` in the script; about 106
     libraries bundled, an 84 MB file). It also carries GIO's TLS module (`glib-networking`,
     loaded at run time) and each bundled package's copyright file, the common licence texts and
     `usr/share/doc/SOURCES` (where each source is). Three paths are compiled into those
     libraries (WebKit's helpers, GIO's modules, GnuTLS's CA certificates): the bundled copies
     are rewritten to relative paths of the same length, and before opening the window the app
     enters a folder holding `lib` (into the mounted AppImage) and `ca.pem` (this system's
     bundle: Debian, Fedora or openSUSE path) as links (`appimage::work_dir`, in the user's
     runtime folder). Libraries are found by RUNPATH, not `LD_LIBRARY_PATH`, so `git`, `ssh`
     and the browser keep the machine's.
     Consequences: a much larger file than the other builds; WebKit security fixes reach it only
     with a new release (the `.deb` / `.rpm` get the distribution's); the rewrite and the bundled
     set can break on a WebKitGTK or distribution change, which the release smoke (Ubuntu 22.04,
     Debian 13, Fedora, with one https connection through the bundled TLS stack) catches only
     in part.
   - AppImage menu entry: on a vault home the app offers "Add to the menu" (`appimage.rs`,
     `/api/system/menu-entry`); nothing is written without the yes, a no is kept in the data dir
     (`menu-entry-declined`), and an entry the code did not write is never replaced. Run from an
     AppImage, the agent service and the `fluffmind` command point at the `.AppImage` file.

6. **`Fluffmind.app`.** The macOS archives also hold `Fluffmind.app`: `Info.plist` (bundle id
   `io.github.chatondearu.fluffmind`; `CFBundleShortVersionString` the Cargo version's `x.y.z`,
   `CFBundleVersion` one build number growing with every version: major·1000000 + minor·10000 +
   patch·100 + stage, stage alpha.N = N, beta.N = 20+N, rc.N = 40+N, the release 99; macOS wants
   numbers; self-checked in `package-portable.mjs`), an icon made from the PWA icon at
   pack time (`sips`, `iconutil`), and the same binary hard-linked as its executable. The bare
   `fluffmind` keeps its name and place in the archive (the Homebrew formula and nix-beam install
   it).

## Consequences

- The macOS binary grows by about 0.8 MiB (19.1 → 19.9 MB on arm64, 2.0.0-beta.3 + RS2); no new runtime dependency on
  macOS or Windows 10/11 (WebView2 ships with them).
- A download or attachment opened from the window goes to the browser, which has no session: a
  locked instance asks it to sign in once. Accepted for now.
- Quit from the Dock's menu, a logout or a shutdown goes through macOS's terminate, which tao
  0.34 reports only as it ends (`applicationWillTerminate` → `LoopDestroyed`; no
  `applicationShouldTerminate`): the window then starts the page's saves blind, gives them 1 s,
  drains and exits. No question is asked there, so a failed save or a board with broken YAML is
  lost, as when a browser tab is killed. Routing terminate through the normal close needs an
  `applicationShouldTerminate:` delegate method next to tao's (card
  [[../board/native-window-terminate|native-window-terminate]]).
- Windows: a logoff or shutdown (`WM_QUERYENDSESSION` / `WM_ENDSESSION`) is not intercepted by
  tao 0.34: the process ends without the page's saves (the last 1.5 s of edits, the autosave
  debounce). Same card.
- The window is not signed or notarized, like the binary ([[../board/release-macos-signing|release-macos-signing]]).
- ~~Linux users keep the browser unless they build with `--features window` and WebKitGTK.~~
  Amended 2026-12-13: Linux users choose the archive. `fluffmind-linux-x64-desktop` opens the
  window but needs WebKitGTK 4.1 and glibc ≥ 2.35 installed: it is dynamically linked, so a
  missing library stops it at load ("cannot open shared object file") before any fallback can
  run; `fluffmind-linux-x64` (static) keeps the browser and needs nothing. One more release
  matrix entry (about the time of the macOS ones) and one more bump in the formula PR. The Nix
  package repackages the release binary rather than building from source (no Cargo/pnpm build
  in Nix to maintain); it cannot build before the first release that has the archive.

## Alternatives considered

- **Tauri** — a framework with its own build tool, config and IPC layer for what is one window
  on a URL; rejected (the non-goal stands for it).
- **Electron** — bundles Chromium and Node, ~100 MB; rejected.
- **The browser's "install as app" (PWA)** — kept as is, but needs the user to find the install
  button and still needs the server started by hand.
