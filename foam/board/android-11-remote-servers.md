---
title: "feat(android): remote servers and their vaults, online"
status: ready
priority: P2
updated: 2026-12-30
blocked_by: [android-5-sync-tls, android-6-sync-open-leave, android-7-phone-ui]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O10, O28
([[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]],
[[../decisions/ADR-037-android-library-over-jni|ADR-037]] § 12).

## Goal

The phone reads and writes the vaults of the user's FluffMind servers.

## Scope

- Settings → Servers works on the phone (PRD-045 as built): add, sign in, rename, remove; HTTPS with the trust of
  [[android-5-sync-tls]].
- The server lists the phone by its model, not the `hostname` command's answer.
- Offline, signed out, incompatible and unsaved edits as PRD-055 § A remote vault on the phone; online only, no note
  cached.
- Coming back to the foreground checks the servers again, reopens the live updates and retries an unsaved edit.
- Saves in flight when the user leaves are covered by the leave service.
- The **unsaved text** of a remote note or board is kept in private storage until saved or discarded, with what a
  later save needs to stay conditional, so it survives Android ending the app (O28). Phone only: desktop is unchanged.
  It is not an offline copy: nothing else of the note is kept, and nothing is browsable offline.
- "Open in browser" links to the server's own settings leave the app.
- "Remove server" while unsaved text of that server is kept on the phone warns first; once confirmed, the text is
  deleted with the server (maintainer, 2026-12-30, option a). Cancel keeps both.

## Acceptance

CI:

- [ ] Emulator against a second FluffMind instance with a password (loopback `http` through `adb reverse`): add, sign
      in, read, edit, a change made on the server appears, attach a file.
- [ ] Emulator: cut the server: the vault says offline, shows no note list, an open edit is marked not saved and is
      saved once the server returns; a stale save is a conflict, not an overwrite.
- [ ] Emulator: revoke the device on the server: the app says "Sign in again".
- [ ] Emulator: edit then HOME: the edit reaches the server.
- [ ] Host test: the device name comes from the platform.
- [ ] Emulator: kill the app with an unsaved edit; the text is offered again at the next start.
- [ ] Once saved or discarded, the kept text is gone from the app's storage; a note with no unsaved edit leaves none.
- [ ] A kept text whose note changed on the server is a conflict, not an overwrite.
- [ ] Removing a server with a kept text warns; cancel keeps the server and the text, confirm removes both.

Phone:

- [ ] A real server over a public certificate, on Wi-Fi and mobile data, airplane mode in the middle of an edit, a day
      in the background.
- [ ] The server's device list shows a recognisable name; revoking it signs the phone out.

## Already in rc.4

**Settings → Servers** is shown (add, sign in, rename, remove; android-7 hid none of it). The device is listed as
"FluffMind app on <host name>"; an unsaved edit is kept in the page only. Not checked on a phone.

## Documentation to update with this card (from [[android-8-privacy-docs]])

- Privacy policy (EN, FR): the unsaved text of a remote note is then **stored** until saved or discarded (drop "or the
  app is closed"); the device name is the phone's model, not the host name. Date the change.
- `apps/docs/guide/android.md` § A FluffMind server's vaults: remove "not checked on a phone" and both differences.
- Listing and data safety drafts ([[../research/android-play-declarations|Play declarations]]): mention servers.
