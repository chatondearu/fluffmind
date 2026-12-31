---
title: "fix(android): review minors of HTTPS and sync on the phone (PR 446)"
status: in-progress
priority: P2
updated: 2026-12-31
---

Epic: [[epic-android]] · follows [[android-5-sync-tls]] · blocks [[android-9-play-release]] (maintainer, 2026-12-31).

## Goal

Settle the findings of the review of PR 446 before the app is published on Google Play.

## Blocking for Play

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

## Resolution

- **Transfer: excluded by `dataExtractionRules`** (`res/xml/data_extraction_rules.xml`: every domain, cloud backup and
  device transfer). CI checks the rules in each built APK, and `android/e2e/backup.mjs` on the emulator: through
  Android's local transport acting as a device transfer, the app built without the rules is copied (database and note,
  despite `allowBackup="false"`), the app with them has nothing to copy and gives no file back; acting as a cloud, the
  backup is refused.
- **Vault notes are excluded too** (maintainer, 2026-12-31): moving to another phone is export / import, or sync.
- Phone check left: a real phone-to-phone transfer (Google's setup, and a maker's own tool such as Smart Switch, which
  CI cannot run) brings no notes, targets or keys to the new phone.
- Far-side reads answer "absent" for a 404 or an empty listing alone (`android/e2e/device.test.mjs`); an encrypted
  target is checked for a clear copy also when the `.age` file is missing.
- Wrong host name: a certificate of the installed CA for another host is refused (`sync.mjs`).
- README: the new hashes are compared with a second download before they are pinned.
- `minified` is no longer a debuggable build type (its manifest alone sets the flag, so R8 runs as for `release`); CI
  compares the dex files of the two APKs.

## Acceptance

- [ ] Device-to-device transfer: shown not to copy `fluffmind.db`, or excluded by `dataExtractionRules`; write which.
- [ ] Each non-blocking finding is fixed (with a test where it is code), or closed here with why it stays.
