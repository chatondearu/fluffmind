---
title: "fix(desktop): Linux window close gets no answer from the page"
status: ready
priority: P0
updated: 2026-12-28
---

Must be fixed before 2.0.0 (maintainer, 2026-12-28). Found while shipping the Linux packages
([[../decisions/ADR-027-native-desktop-window|ADR-027]] § 7); follows
[[linux-native-window|linux-native-window]].

## Symptom

In the release's window smoke (Ubuntu 22.04, Xvfb, WebKitGTK 2.50), the page loads, then
`WebKitWebProcess` stays busy (state `R`) and does not answer the close within 5 s
(`desktop::CLOSE_SILENCE`): "The page did not answer the close: closing without its saves."

On a real desktop this could close the window without saving the last edits. Not reproduced on a
real desktop. The earlier smoke did not check for the answer, so the hang may be older.

## Acceptance

- [ ] Cause found and fixed.
- [ ] `scripts/window-smoke.mjs` fails again on a silent close (today a printed warning).
