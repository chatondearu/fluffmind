---
title: "feat(server): the desktop window asks before an OS quit (Dock, logout, shutdown)"
status: backlog
priority: P2
updated: 2026-12-09
---

Deferred from [[native-window|native-window]] ([[../decisions/ADR-027-native-desktop-window|ADR-027]]
§ Consequences). Today a macOS terminate (Dock → Quit, logout, shutdown) starts the page's saves
blind and gives them 1 s (`LoopDestroyed`); a Windows logoff or shutdown saves nothing.

## Goal

An OS quit goes through the window's normal close (`desktop::CloseFlow`): the page saves, and an
editor with unsaved edits asks "Close anyway / Stay" when the OS allows it.

## Acceptance

- [ ] macOS: an `applicationShouldTerminate:` method on tao's application delegate (objc2)
      answers "later", runs the close, then replies; a logout is not held past the save limit.
- [ ] Windows: `WM_QUERYENDSESSION` runs the close's saves within the time Windows gives
      (no question), then lets the session end.
- [ ] A test of the decision with injected parts, as `desktop::CloseFlow`.
