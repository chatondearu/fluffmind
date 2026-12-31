---
title: "feat(android): sync on open and on leave, with a short foreground service"
status: in-progress
priority: P2
updated: 2026-12-31
blocked_by: [android-5-sync-tls]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O1, O2.

## Goal

Opening the app brings the other devices' changes; leaving it sends the phone's.

## Scope

- Foreground: run every enabled target of every vault (the engine's limits apply; open and leave retry a failed target
  inside its backoff, a signed out or refused one stays stopped: maintainer, 2026-12-31); the open note reloads as
  it does on desktop. While in the foreground the engine's own triggers stay (every 5 min, 2 min after a write, O2).
- Leaving: save the editor first (`__fluffmindClose`), then run, inside a `shortService` foreground service (O1, adds
  `FOREGROUND_SERVICE`). It is started while the system still allows it, stops as soon as the work ends and always
  before the system's time limit; before API 34 the same limit is ours. No notification permission is asked.
- The service also covers saves still being sent (a remote vault, [[android-11-remote-servers]]).
- A run that needs a confirm, or failed, is visible at the next open.
- An edit made just before the app is closed from the recents is not lost (local vaults).

## Acceptance

CI:

- [ ] Emulator: a change on the far side appears after bringing the app forward; a note written then HOME reaches it,
      with two vaults each on its own target.
- [ ] Emulator: the process is killed in the middle of a run; the next run ends with both sides identical, no loss and
      no conflict copy for unchanged files.
- [ ] Editor save then sync order: the edit typed less than the autosave pause before HOME is what gets uploaded.
- [ ] Emulator: the service is gone once the runs end, and a run held open past the limit ends the service with no
      crash or ANR.
- [ ] The merged manifest holds exactly `INTERNET` and `FOREGROUND_SERVICE`.

Phone:

- [ ] Leave the app and check the server: on Wi-Fi, on mobile data, with battery saver on, and offline then online.
- [ ] A large first run survives leaving the app, or resumes at the next open. Durations written in PRD-055.
- [ ] What the user sees of the service (notification or task manager) on Android 13+ is written in the guide.

## Notes

- Built: `Handle::sync_all` (`Native.foreground` / `leave`), `SyncService` (170 s on every version, the system's
  `onTimeout` as a backstop), `__fluffmindClose.save()` / `saved()`; emulator script `android/e2e/leave.mjs`.
- Open and leave retry a failed target inside its backoff (PR 449 review): the backoff's clock also stands still while
  the phone sleeps. Such a run that fails leaves the backoff and the next scheduled time as they were.
- The guide's section (`apps/docs/guide/sync.md` § On Android) describes the service from Android's documented
  behaviour: the phone check confirms it or corrects it.
- Phone, besides the criteria above: an edit made just before swiping the app from the recents is kept.
