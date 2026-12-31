---
title: "fix(android): review minors of HTTPS and sync on the phone (PR 446)"
status: backlog
priority: P2
updated: 2026-12-31
---

Epic: [[epic-android]] · follows [[android-5-sync-tls]] · blocks [[android-9-play-release]] (maintainer, 2026-12-31).

## Goal

Settle the findings of the review of PR 446 before the app is published on Google Play.

## Blocking for Play (unproven)

- `android:allowBackup="false"` may not stop the device-to-device copy of Android 12 and later, which would take
  `fluffmind.db` (sync passwords and the age key in plain) to another device. Check it, and add `dataExtractionRules`
  if needed.

## Non-blocking

- Proven: the far-side `read()` of `android/e2e/sync.mjs` treats any error as absent, so "nothing is uploaded before
  the confirm" and "not in clear" can pass vacuously.
- Proven: no TLS test with a wrong host name.
- Proven: the version-bump step of `android/README.md` pins whatever CI just downloaded. It should say to cross-check
  the hashes.
- Unproven: the `minified` test build is debuggable, so AGP may skip R8 optimisation and the build would not equal
  `release`. Check the build log.

## Acceptance

- [ ] Device-to-device transfer: shown not to copy `fluffmind.db`, or excluded by `dataExtractionRules`; write which.
- [ ] Each non-blocking finding is fixed (with a test where it is code), or closed here with why it stays.
