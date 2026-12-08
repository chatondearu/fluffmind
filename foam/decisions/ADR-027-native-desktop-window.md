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
   flight, then asks an editor that cannot save (a board whose YAML does not parse) whether to
   leave, in the app's own dialog; the window polls `state()` every 100 ms
   (`desktop::close_step`). `stay` keeps the window open; saves past 10 s no longer hold it; the
   question to the user has no limit; a page without the hook (the lock page) closes at once.
   Then the window hides, the server drains as on Ctrl+C (bounded at 2 s) and the process ends.
   When a fluffmind already answers `/health` on the port, the run opens a window on it and
   exits when the window closes (after the same save): the other server keeps running. Ctrl+C
   in the terminal ends the process with the window.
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
6. **`Fluffmind.app`.** The macOS archives also hold `Fluffmind.app`: `Info.plist` (bundle id
   `io.github.chatondearu.fluffmind`; `CFBundleShortVersionString` the Cargo version's `x.y.z`,
   `CFBundleVersion` a build number: alpha.N = 100+N, beta.N = 200+N, rc.N = 300+N, the release
   1000, since macOS wants numbers), an icon made from the PWA icon at
   pack time (`sips`, `iconutil`), and the same binary hard-linked as its executable. The bare
   `fluffmind` keeps its name and place in the archive (the Homebrew formula and nix-beam install
   it).

## Consequences

- The macOS binary grows by about 0.8 MiB (19.1 → 19.9 MB on arm64, 2.0.0-beta.3 + RS2); no new runtime dependency on
  macOS or Windows 10/11 (WebView2 ships with them).
- A download or attachment opened from the window goes to the browser, which has no session: a
  locked instance asks it to sign in once. Accepted for now.
- Quit from the Dock's menu or a logout goes through macOS's terminate, which the window does
  not intercept: edits of the last 1.5 s (the autosave debounce) can be lost there, as when a
  browser tab is killed. The window's button, Cmd-W and Cmd-Q save first.
- The window is not signed or notarized, like the binary ([[../board/release-macos-signing|release-macos-signing]]).
- Linux users keep the browser unless they build with `--features window` and WebKitGTK.

## Alternatives considered

- **Tauri** — a framework with its own build tool, config and IPC layer for what is one window
  on a URL; rejected (the non-goal stands for it).
- **Electron** — bundles Chromium and Node, ~100 MB; rejected.
- **The browser's "install as app" (PWA)** — kept as is, but needs the user to find the install
  button and still needs the server started by hand.
