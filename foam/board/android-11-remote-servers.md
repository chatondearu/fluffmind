---
title: "feat(android): remote servers and their vaults, online"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-5-sync-tls, android-6-sync-open-leave, android-7-phone-ui]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decision O10
([[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]]); open: O28 (unsaved edit when Android ends the app).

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
- The unsaved edit of an ended app per O28 (recommended: that note's unsent text is kept on the phone until saved or
  discarded).
- "Open in browser" links to the server's own settings leave the app.

## Acceptance

CI:

- [ ] Emulator against a second FluffMind instance with a password (loopback `http` through `adb reverse`): add, sign
      in, read, edit, a change made on the server appears, attach a file.
- [ ] Emulator: cut the server: the vault says offline, shows no note list, an open edit is marked not saved and is
      saved once the server returns; a stale save is a conflict, not an overwrite.
- [ ] Emulator: revoke the device on the server: the app says "Sign in again".
- [ ] Emulator: edit then HOME: the edit reaches the server.
- [ ] Host test: the device name comes from the platform.
- [ ] With O28 b): kill the app with an unsaved edit; the text is offered again at the next start.

Phone:

- [ ] A real server over a public certificate, on Wi-Fi and mobile data, airplane mode in the middle of an edit, a day
      in the background.
- [ ] The server's device list shows a recognisable name; revoking it signs the phone out.
