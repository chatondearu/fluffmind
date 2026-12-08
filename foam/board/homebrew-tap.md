---
title: "ci(release): install fluffmind with a Homebrew tap"
status: in-review
priority: P1
updated: 2026-12-08
---

Owner decision 2026-12-08: macOS Gatekeeper blocks the unsigned binary a browser downloads, and
the Apple Developer Program (99 USD/year, `release-macos-signing.md`) is declined. A Homebrew
**formula** downloads with curl, so the archive carries no quarantine attribute and runs
unsigned. Nix packaging is a separate card. PR: https://github.com/chatondearu/fluffmind/pull/203

## Goal

`brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind && brew install fluffmind`
installs the released binary on macOS (arm64, x64) and Linux (x64).

## Acceptance

- [ ] `Formula/fluffmind.rb` in this repository (no separate tap repository) installs the
      prebuilt archives of the latest tag; its sha256 values are checked against the
      downloaded assets, not only against `SHA256SUMS`.
- [ ] `test do` runs `fluffmind --version`; `brew style` / `brew audit --strict` pass where brew
      is available.
- [ ] `scripts/bump-formula.sh <version>` rewrites the version and sha256 values from that
      release; `RELEASING.md` lists it in the release steps (a PR, never a push to `main`).
- [ ] README § Quick start documents the tap, why (unsigned binary), and the
      `xattr -dr com.apple.quarantine` fallback for a manual download.

## Deferred

- A `release-portable.yml` job that opens the bump PR after publish (needs "Allow GitHub
  Actions to create pull requests" in the repository settings). Until then, `RELEASING.md`
  step 5 runs the script by hand.
- Linux arm64: no release asset yet (`release-arm64-artifacts.md`).
