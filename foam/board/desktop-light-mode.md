---
title: "feat(server): desktop light mode — `fluffmind` alone opens the app"
status: in-review
priority: P1
updated: 2026-12-08
---

PR: https://github.com/chatondearu/fluffmind/pull/204

Owner decision 2026-12-08, after testing the v2.0.0-beta.2 release binary: it feels like "the
server version, not a standalone app". Option 1 chosen, **desktop light mode**: the same single
binary, no Electron/Tauri shell (the non-goal of
[[../architecture/refactor-direction-2026-12|refactor direction]] § 4 stays true), no `.app`
bundle and no signing. Distribution goes through a Homebrew tap and a nix package (other cards).

## Goal

Double-click or run `fluffmind` with no arguments on a laptop and it behaves like an app: it
serves on loopback, opens the default browser on it, and the SPA can be installed as an app.

## Acceptance

- [ ] `fluffmind` with no command = `serve` on `127.0.0.1:8788` (default vault as today), then
      opens the default browser once listening (macOS `open`, Linux `xdg-open`, Windows
      ShellExecute). A missing opener only logs.
- [ ] Never opens on a non-loopback bind, inside a container (the image sets
      `FLUFFMIND_NO_OPEN=1`), without a graphical session (Linux), with `--no-open` or
      `FLUFFMIND_NO_OPEN`. `fluffmind serve` keeps its behaviour (opens only with `--open`).
- [ ] Single instance: when a fluffmind already answers `/health` on the port, the run opens
      the browser on it and exits 0 instead of "address in use".
- [ ] The SPA is installable (web manifest: name, short name, icons, `start_url`,
      `display: standalone`, theme colours from the tokens); no service worker.
- [ ] A short startup banner: URL, vault paths, "Ctrl+C to stop".
- [ ] Tests for the open decision and the reuse path; README § Laptop and CHANGELOG updated.
