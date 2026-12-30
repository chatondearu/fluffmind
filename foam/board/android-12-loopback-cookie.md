---
title: "fix(security): the session cookie must not reach other loopback ports (phone and locked desktop)"
status: in-review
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

## Built (ADR-037 §§ 13–18)

- SPA: another loopback port is never bound to an image (`packages/editor-blocks/src/loopback.ts`).
- Binary: the page is `credentialless` and frames only itself; WebKit (Safari, macOS and Linux windows) also loads
  web images over **https only** (maintainer, 2026-12-30): `http://` web images no longer show there.
- Android: the activity refuses requests to another loopback port.
- Mermaid drops `crossorigin` from labels (a `use-credentials` image there sent the cookie on Chromium).

Open: a Mermaid diagram naming such an address still sends a request (without the cookie on Chromium and Firefox,
refused on WebKit, refused by the Android activity); a redirect met by the Android WebView relies on the header (the
emulator smoke shows it reaches the port without the session); a link the user clicks in a desktop browser is a
navigation and carries the cookie.

## Acceptance

CI:

- [ ] A note with an image on another loopback port: opening it sends that listener no request (browser check against
      the binary, locked instance).
- [ ] The same on the Android emulator.
- [ ] An HTML page and a board holding such an address send nothing either.
- [ ] An image from another host still loads.

Phone:

- [ ] Nothing extra: the emulator check covers the WebView.
