---
title: "build(release): per-OS installers that install the app and the fluffmind command"
status: backlog
priority: P2
updated: 2026-12-15
---

Owner D3 (2026-12-15, [[../prd/PRD-052-agents-through-fluffmind|PRD-052]]): **later**, outside
[[epic-agent-vault-access]]. Related: [[release-macos-signing]], [[homebrew-tap]],
[[agents-6-desktop-cli-path]] (the minimal one-click step this replaces).

## Goal

One download per OS installs the desktop app and puts `fluffmind` on `PATH` with no extra step.

## Scope (to refine when picked)

- macOS: a `.dmg` (or `.pkg`) with `Fluffmind.app`; the CLI link made on first launch; depends on
  signing and notarisation ([[release-macos-signing]]) for a browser download.
- Windows: an MSI or a winget manifest that installs per user and adds the folder to `PATH`.
- Linux: keep the archive + Nix; a `.deb` / Flatpak only on demand.
- `release-portable.yml` and `scripts/package-portable.mjs` reworked for these outputs; the smokes
  (`portable-smoke.mjs`, `window-smoke.mjs`) run on the installed layout.

## Acceptance

- [ ] On a clean macOS and Windows, one installer gives the app and `fluffmind --version` in a new
      terminal.
