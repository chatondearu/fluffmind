---
title: "feat(android): sync on open and on leave"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-5-sync-tls]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] (slice 6) · decisions O1, O2.

## Goal

Opening the app brings the other devices' changes; leaving it sends the phone's.

## Scope

- Foreground: run every enabled target of the open vaults (the engine's limits and backoff apply); the open note
  reloads as it does on desktop.
- Leaving: save the editor first (`__fluffmindClose`), then run, kept alive as O1 says; the service, if any, stops as
  soon as the runs end and has a hard time limit.
- A run that needs a confirm, or failed, is visible at the next open.
- An edit made just before the app is closed from the recents is not lost.

## Acceptance

CI:

- [ ] Emulator: a change on the server appears after bringing the app forward; a note written then HOME reaches the
      server.
- [ ] Emulator: the process is killed in the middle of a run; the next run ends with both sides identical, no loss and
      no conflict copy for unchanged files.
- [ ] Editor save then sync order: the edit typed less than the autosave pause before HOME is what gets uploaded.
- [ ] The merged manifest holds exactly the permissions O1 allows.

Phone:

- [ ] Leave the app and check the server: on Wi-Fi, on mobile data, with battery saver on, and offline then online.
- [ ] A large first run survives leaving the app, or resumes at the next open. Durations written in PRD-055.
