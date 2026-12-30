---
title: "fix(security): the session cookie must not reach other loopback ports (phone and locked desktop)"
status: ready
priority: P1
updated: 2026-12-30
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] ·
[[../decisions/ADR-037-android-library-over-jni|ADR-037]] § 3. Maintainer, 2026-12-30 (review of PR 441): **done before
[[android-3-export-import]]**.

## Problem

Cookies ignore the port, and `SameSite=Strict` too: every port of `127.0.0.1` is the same site. A note holding an
image on `http://127.0.0.1:<other port>/…` makes the WebView or browser send `fm_session` to whatever listens there,
and that program can then call this instance with it. On the phone any app can listen on a port; on a locked desktop,
any local program or another user of the machine.

## Scope

- The app's page loads nothing from another loopback port (images and every other subresource, frames, and every way of
  writing the address: `127.0.0.0/8`, `[::1]`, `localhost`), on **the phone and a locked desktop** (browser and native
  window).
- Images from the web keep working.
- A rule in the binary (served with the page) covers both; if the phone needs more, the activity adds it.
- Out of scope unless the above cannot close it: changing how the session is carried.

## Acceptance

CI:

- [ ] A note with an image on another loopback port: opening it sends that listener no request (browser check against
      the binary, locked instance).
- [ ] The same on the Android emulator.
- [ ] An HTML page and a board holding such an address send nothing either.
- [ ] An image from another host still loads.

Phone:

- [ ] Nothing extra: the emulator check covers the WebView.
