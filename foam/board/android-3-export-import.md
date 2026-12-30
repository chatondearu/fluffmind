---
title: "feat(server,android): export and import a vault"
status: in-review
priority: P2
updated: 2026-12-30
blocked_by: [android-1-product-project, android-12-loopback-cookie]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O6–O8.

## Goal

A user takes every note out of the app and brings them back, losing and overwriting nothing.

## Scope

- Server: export one vault as a `.zip` named after it (no history, no trash, no dot entry or temp file, no symlink
  followed; no credential is in a vault folder); import one into the current vault, under the vault lock and guards:
  paths that escape the vault are refused, a different file at a taken path is kept beside it under a new name, sizes
  and entry counts are capped (zip bomb) (O6–O8).
- Routes with a class and route-table rows; not relayed to remote vaults, and no button on a remote vault.
- Settings → Vault: Export and Import naming the vault, with the result of an import listed (added, identical, renamed,
  refused).
- Android: the download goes to "Save to…" (system document picker), the import reads the picked file. No new
  permission.

## Acceptance

CI:

- [x] Host tests: export then import into an empty vault gives byte-identical files; into a changed vault nothing is
      overwritten; `..`, absolute, symlink and oversized entries are refused; a `read` member cannot import; with two
      vaults, each export holds only its own files.
- [ ] Emulator: export, uninstall, reinstall, import: the notes and an attachment are back.
- [ ] A browser check of the two buttons against the binary.

Phone:

- [ ] Export to Downloads and to a cloud provider of the picker; open the zip elsewhere; import it back.
