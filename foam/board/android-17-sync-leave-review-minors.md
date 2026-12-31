---
title: "fix(android): review minors of the sync on open and on leave (PR 449)"
status: backlog
priority: P2
updated: 2026-12-31
---

Epic: [[epic-android]] · follows [[android-6-sync-open-leave]].

## Goal

Settle the minor findings of the review of PR 449.

## Findings

- M2: on a cold start, `onStart`'s `Native.foreground()` waits for the server's lock, then asks after the on-start
  runs began: targets may run twice.
- M3: every `onStop` starts the service and lists every target, with no minimum gap, even with no target (file picker,
  "Save to…", a link, the screen going off).
- M4: `onStart` calls `Native.foreground()` on a bare thread: a `loadLibrary` failure kills the process instead of
  showing the start-error screen.
- M5: `onDestroy` releases the latch, so the leave run may list before a save still being sent lands (swipe from the
  recents).

## Acceptance

- [ ] Each finding is fixed (with a test where it is code), or closed here with why it stays.
