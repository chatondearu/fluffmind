---
title: "ci(parity-ui): PIN-locked app instance, then shell.footer done on the app"
status: in-review
priority: P2
updated: 2026-12-08
blocked_by: [ui-redesign-8-lock-onboarding]
---

PR: https://github.com/chatondearu/fluffmind/pull/193 (folded into UI-8)

Deferred from [[ui-redesign-3-app-shell|UI-3]] (epic [[epic-ui-redesign]] § Deferred work).

## Why deferred

UI-3 ships the sidebar footer (Settings, Light/Dark theme, Lock when a PIN or password is set, Git snapshot status with its dot). Its parity test `shell.footer` opens a **PIN-locked solo** instance, types the PIN on the lock page, and expects the redesigned lock card ("Unlock FluffMind", six digit fields that submit by themselves) after **Lock**. The run has no PIN instance (`global-setup.ts` starts solo/none and team/users only) and the binary's lock page is UI-8's to redesign (`lock.pin`), so the item moved to UI-8 in `status.json` and the epic.

## Acceptance

- [x] `parity-ui` starts a solo instance locked with a PIN (`fluffmind set-pin` reads one stdin line) on its own copy of the test vault, project `app-pin` (shape `solo` / `pin`), stopped by the same teardown. — Folded into UI-8, with `app-password` (`set-password`) next to it; `lock.lockout` gets a PIN instance of its own (`@mutates`: its lockout would stop the other PIN tests).
- [x] `shell.footer` and the `lock.*` items that need the PIN shape run there; `shell.footer` is `done: true` and passes on the `app` target.
- [x] `palette.commands` gets a third part (`part: 'pin'`, `{ mode: 'solo', lock: 'pin' }`) that runs there: "Lock now" is listed when a lock is set (deferred from [[ui-redesign-4-command-palette|UI-4]], whose solo part runs on the unlocked instance and checks it is absent).
