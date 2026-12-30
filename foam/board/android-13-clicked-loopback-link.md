---
title: "fix(security): a clicked loopback link in a desktop browser still sends the session cookie"
status: ready
priority: P2
updated: 2026-12-30
---

Priority: Medium (maintainer, 2026-12-30, review of PR 442). It does **not** block the Play publication or
[[android-3-export-import]].

Follow-up of [[android-12-loopback-cookie]] · [[../decisions/ADR-037-android-library-over-jni|ADR-037]] §§ 13–16.

## Problem

Cookies ignore the port. A link in a note, a board or an HTML page to `http://127.0.0.1:<other port>/…` that the user
clicks in a desktop browser is a top-level navigation: the browser sends `fm_session` with it, and the program
listening there can then call this instance. The embedder policy of android-12 covers what a page loads, not where it
navigates.

## Scope

- Desktop browsers. Not the phone: the Android activity handles links itself.
- Check the native window too: its links off the app open in the system browser, which holds its own cookies.
- How to close it is not decided: ask the maintainer with options.

## Acceptance

- [ ] A test clicks a link to another loopback port on a locked instance: that listener receives no cookie.
