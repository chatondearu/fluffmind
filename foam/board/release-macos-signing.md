---
title: "ci(release): sign and notarise the macOS binaries"
status: backlog
priority: P2
updated: 2026-12-08
---

Follow-up of the first v2 release (`RELEASING.md`, size **S** once an Apple Developer account exists).

## Goal

A downloaded macOS `fluffmind` runs without the `xattr -d com.apple.quarantine fluffmind` step that README § Laptop documents for 2.0.0-beta.1.

## Acceptance

- [ ] The release workflow signs `darwin-arm64` and `darwin-x64` with a Developer ID Application certificate (hardened runtime) and notarises them (`xcrun notarytool`) before packing; secrets in repository secrets, never in the repo.
- [ ] `spctl --assess --type execute` passes on a browser-downloaded archive.
- [ ] README § Laptop, `apps/docs/guide/getting-started.md` and the release notes footer drop the Gatekeeper step.
- [ ] Optional, same card or a new one: Windows Authenticode signing (SmartScreen warning).
