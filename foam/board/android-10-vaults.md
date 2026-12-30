---
title: "feat(web,server,android): several vaults on the phone"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-3-export-import, android-7-phone-ui]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decision O9; open: O27 (what Remove does).

## Goal

A user keeps several separate vaults on the phone.

## Scope

- Add vault asks for a name only: no path, no Git source; the folder is under the app's `vaults/`.
- The server, on Android, refuses a vault folder outside `vaults/`; two vaults never share a folder.
- Switch with the existing switcher and palette; settings, sync targets, pins, history, trash, export and import stay
  per vault.
- Remove per O27 (recommended: the list entry goes, the files stay and the confirm says so).

## Acceptance

CI:

- [ ] Host tests: a vault folder outside `vaults/` is refused on the Android platform; names that give the same id do
      not replace a vault.
- [ ] Browser check with the flag: add a vault by name, write a note, switch, the other vault does not show it; remove
      and add again behaves as O27 says.
- [ ] Emulator: two vaults survive an app restart.

Phone:

- [ ] Add, switch and remove vaults on a small screen; export each.
