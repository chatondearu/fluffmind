---
title: "build(android): stable signing, version code and a signed release bundle"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] (slice 2) · decisions O15, O18–O21.

## Goal

An update installs over the previous build, and CI produces the bundle Play accepts.

## Scope

- Release build type: minified, signed with the upload key from the CI environment (O18); no key, keystore or password
  in the repository, and pull requests from forks get no secret.
- A stable debug key for test builds, held the same way, so testers keep their notes.
- App bundle (`.aab`) with the ABIs of O15; `versionCode` per O21, `versionName` = the release version.
- A minified but debuggable variant for the emulator, so R8 cannot break JNI unnoticed.
- `RELEASING.md`: the Android steps and the upload by hand (O19). The release of 2.0.0 is not blocked by this job.

## Acceptance

CI:

- [ ] The bundle builds and is signed; without the secret the job says so and builds unsigned, never fails a fork PR.
- [ ] The version code computed for successive versions strictly increases (test on a table: rc → final → patch).
- [ ] Install version N on the emulator, write a note, install N+1 over it: the note is there.
- [ ] The minified variant passes the offline smoke.

Maintainer:

- [ ] Upload key created and stored offline by the maintainer; secrets set in the repository (never in chat).
- [ ] The bundle of a test tag is accepted by the Console.

Phone:

- [ ] A newer test build installs over an older one and keeps the notes. (Prototype installs are uninstalled once;
      export their notes first.)
