---
title: "feat(desktop): native window on Linux (desktop archive + Nix package)"
status: in-review
priority: P1
updated: 2026-12-13
---

Owner decisions 2026-12-13 (ships in 2.0.0-beta.7): on Linux, like macOS and Windows,
`fluffmind` with no command opens its own native window. Recorded as the amendment of
[[../decisions/ADR-027-native-desktop-window|ADR-027]] § 5. Follows
[[native-window|native-window]].

## Goal

A Linux user picks a desktop archive (or the Nix package on NixOS) and gets the window; the
static archive, the image and the Homebrew formula keep the browser.

## Acceptance

- [x] Release archive `fluffmind-linux-x64-desktop.tar.gz`: glibc build with feature `window`
      on `ubuntu-22.04` (glibc 2.35 floor), `bin/fluffmind`,
      `share/applications/io.github.chatondearu.fluffmind.desktop`, a window smoke under Xvfb,
      the PWA icon under `share/icons/hicolor/512x512/apps/`, `share/doc/fluffmind/INSTALL`
      naming `libwebkit2gtk-4.1-0` / `webkit2gtk4.1`; smoked (`serve`), packed, in the merged
      `SHA256SUMS`, and checked by the release job before the draft is created.
- [x] `packages.x86_64-linux.fluffmind-desktop` in `flake.nix` (`nix/fluffmind-desktop.nix`):
      the release archive, `autoPatchelfHook` + `wrapGAppsHook3`, WebKitGTK 4.1 from nixpkgs;
      version and hash in `nix/fluffmind-desktop.json`, bumped by `scripts/bump-formula.sh`
      (RELEASING.md step 5).
- [x] Same refusals as today (no display, container, `--no-open`, `--browser`); GTK failing to
      start (tao panics) falls back to the browser, logged (`window::build_loop`).
- [x] ADR-027 § 5 and Consequences amended, AGENTS.md, RELEASING.md, README, getting-started
      guide, CHANGELOG.
- [ ] After the beta.7 release: the bump PR, then `nix build .#fluffmind-desktop` and a real
      window on a Linux desktop (owner check).

## Notes

- Review fix (I1): the GApplication id was `fluffmind`, which GLib refuses (an id needs a dot),
  so the window could never open; now `io.github.chatondearu.fluffmind`, and the desktop file
  carries that name. I2: `scripts/window-smoke.mjs` opens a real window under Xvfb in the
  release entry; a `workflow_dispatch` run with `target=linux-x64-desktop` builds and smokes it
  without publishing (the image and release jobs need a tag push).
- `ubuntu-22.04` runners will be retired by GitHub (as 20.04 was): when that is announced, move
  the entry to the oldest Ubuntu runner left and raise the documented glibc floor with it (or
  build in a 22.04 container on a newer runner to keep the floor).

- A missing WebKitGTK stops the binary at load (dynamic linking): no fallback can run then;
  documented in the INSTALL file, README and guide.
- `nix develop .#window` builds the feature on NixOS (pkg-config + WebKitGTK headers).
