---
title: "feat(server,android): export and import a vault"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] (slice 3) · decisions O6–O8.

## Goal

A user takes every note out of the app and brings them back, losing and overwriting nothing.

## Scope

- Server: export the vault as one `.zip` (dot entries and temp files left out, no symlink followed); import one, under
  the vault lock and guards: paths that escape the vault are refused, a different file at a taken path is kept beside it
  under a new name, sizes and entry counts are capped (zip bomb).
- Routes with a class and route-table rows; not relayed to remote vaults.
- Settings → Vault: Export and Import, with the result of an import listed (added, identical, renamed, refused).
- Android: the download goes to "Save to…" (system document picker), the import reads the picked file. No new
  permission.

## Acceptance

CI:

- [ ] Host tests: export then import into an empty vault gives byte-identical files; into a changed vault nothing is
      overwritten; `..`, absolute, symlink and oversized entries are refused; a `read` member cannot import.
- [ ] Emulator: export, uninstall, reinstall, import: the notes and an attachment are back.
- [ ] A browser check of the two buttons against the binary.

Phone:

- [ ] Export to Downloads and to a cloud provider of the picker; open the zip elsewhere; import it back.
