---
title: "fix(desktop): Linux window close gets no answer from the page"
status: done
priority: P0
updated: 2026-12-28
---

Found while shipping the Linux packages
([[../decisions/ADR-027-native-desktop-window|ADR-027]] § 7); follows
[[linux-native-window|linux-native-window]].

## Symptom

In the release's window smoke (Ubuntu 22.04, Xvfb), the page loaded, then the close ended with
"The page did not answer the close: closing without its saves." On a desktop, the window could
close without saving the last edits.

## Cause and fix

tao never arms a timer for `ControlFlow::WaitUntil` on Linux, so the close poll ran only when
another GTK event arrived. A thread now wakes the event loop, and the page's silence only counts
while a question is unanswered (PR 431).

## Acceptance

- [x] Cause found and fixed.
- [x] `scripts/window-smoke.mjs` fails again on a silent close.
