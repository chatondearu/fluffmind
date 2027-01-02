---
title: "feat(web,server,android): several vaults on the phone"
status: ready
priority: P2
updated: 2026-12-30
blocked_by: [android-3-export-import, android-7-phone-ui]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O9, O27.

## Goal

A user keeps several separate vaults on the phone.

## Scope

- Add vault asks for a name only: no path, no Git source; the folder is under the app's `vaults/`.
- The server, on Android, refuses a vault folder outside `vaults/`; two vaults never share a folder.
- Switch with the existing switcher and palette; settings, sync targets, pins, history, trash, export and import stay
  per vault.
- Remove takes the vault off the list only: the files stay, the confirm says so, and adding the same name brings them
  back (O27).

## Acceptance

CI:

- [ ] Host tests: a vault folder outside `vaults/` is refused on the Android platform; names that give the same id do
      not replace a vault.
- [ ] Browser check with the flag: add a vault by name, write a note, switch, the other vault does not show it; remove
      says the files stay, and adding the same name brings the note back.
- [ ] Emulator: two vaults survive an app restart.

Phone:

- [ ] Add, switch and remove vaults on a small screen; export each.

## Already in rc.4

The switcher shows **Add vault…** on the phone, with the desktop form: a name and a free **Folder path** (empty = next to
the first vault). Not checked on a phone. With no vault left, the form asks for a path the user cannot know: fix here,
and drop the guide's "Keep at least one vault".

## Documentation to update with this card (from [[android-8-privacy-docs]])

- `apps/docs/guide/android.md` § More than one vault: Add vault asks for a name only.
- Listing drafts ([[../research/android-play-declarations|Play declarations]]): mention several vaults.
- Privacy policy (EN, FR): "Removing a vault" stays true (O27); check it.
