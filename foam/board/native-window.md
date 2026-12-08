---
title: "feat(server): desktop mode opens a native window (feature `window`)"
status: in-review
priority: P1
updated: 2026-12-09
---

Owner decision 2026-12-09: "the app must open in its own window, like we already did for the
neomind console app". Recorded in [[../decisions/ADR-027-native-desktop-window|ADR-027]], which
amends the "No Electron/Tauri shell" non-goal of
[[../architecture/refactor-direction-2026-12|refactor direction]] § 4. Follows
[[desktop-light-mode|desktop light mode]] (#204).

## Goal

`fluffmind` with no command (or `Fluffmind.app`) opens the app in its own window on macOS and
Windows, on the system WebView, from the same binary.

## Acceptance

- [x] Optional cargo feature `window` (wry 0.53, tao 0.34, muda on macOS), as neomind's console.
- [x] No-command run: a window titled "FluffMind" (1280×800, remembers nothing) on the loopback
      URL instead of the browser; `--browser` keeps the browser; `--no-open` /
      `FLUFFMIND_NO_OPEN` and the loopback/container/display refusals unchanged; without the
      feature, unchanged (browser).
- [x] Closing the window ends the process; with a fluffmind already running, a window on it and
      exit on close (the other server keeps running).
- [x] Navigation kept to the app origin; http(s)/mailto links, new windows and downloads open in
      the default browser; other schemes dropped; no devtools in release builds.
- [x] Release: `window` on darwin-arm64, darwin-x64, win-x64; linux-x64 musl and the image
      without it (documented). `Fluffmind.app` (Info.plist, version from Cargo, icon from the PWA
      icon) in the darwin archives next to the unchanged bare `fluffmind`.
- [x] Unit tests: the open decision (feature on/off, `--browser`, `--no-open`, refusals), the
      origin routing; the reuse path with an injected opener (`tests/desktop.rs`).
- [x] CI: clippy of the feature on Linux (WebKitGTK); macOS/Windows built by `release-portable.yml`.
- [x] README § Laptop, CHANGELOG [Unreleased].

### Deferred

- The Homebrew formula installs `Fluffmind.app` (follow-up after a release; `Formula/` untouched).
- Windows: the exe keeps its console window (CLI output); a GUI-subsystem launcher is not done.
- Window size and position are not remembered.
- Downloads open in the browser, which has no session on a locked instance.
