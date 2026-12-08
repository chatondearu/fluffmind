---
title: "feat(server): the desktop window saves on a Dock quit and a logout too"
status: backlog
priority: P2
updated: 2026-12-09
---

Deferred from [[native-window|native-window]] ([[../decisions/ADR-027-native-desktop-window|ADR-027]]
§ Consequences).

## Goal

Quitting from the Dock's menu or logging out of macOS lets the page save first, as the
window's button, Cmd-W and Cmd-Q already do.

## Acceptance

- [ ] macOS `applicationShouldTerminate:` answers "later" while the page's close hook saves
      (`__fluffmindClose`), then terminates; a logout is not held more than the 10 s save limit.
- [ ] A test of the decision with injected parts, as `desktop::close_step`.
