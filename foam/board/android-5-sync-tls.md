---
title: "feat(android): HTTPS from the server, WebDAV and S3 targets on the phone"
status: in-review
priority: P2
updated: 2026-12-31
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O3–O5.

## Goal

A WebDAV or S3 target can be added, tested and run on the phone, and the server can speak HTTPS.

## Scope

- Initialise `rustls-platform-verifier` with the app context at start, with its Android component in Gradle, kept by
  R8.
- Trust the system's authorities and those the user installed (O4): the app's network security configuration, checked
  to reach the Rust verifier. Used by sync and remote servers alike.
- Turn the sync scheduler on. A fresh install writes `webdav` and `s3` into the instance allowlist once (O3, ADR-031
  § 1.2 as amended); a later switch-off stays off; vault switches start off.
- Encrypted (`age`) targets work as on desktop (O5).
- A target's secrets stay in the app's private database; backup stays off.

## Acceptance

CI (passed on PR 446, 2026-12-31, commit `175ee7f9`):

- [x] Emulator against a WebDAV container and an S3 container of the runner (loopback `http` through `adb reverse`):
      add, Test connection, first run with its confirm, push, pull, one conflict copy, an encrypted target.
- [x] TLS, on the minified variant: an HTTPS request from the server succeeds against a certificate signed by a test CA
      installed as a user CA on the emulator, and fails against one signed by a CA that is not installed.
- [x] Host test: the module defaults are written once and not again after a switch-off.

Phone:

- [ ] Sync with a real WebDAV server and a real S3 provider over public certificates.
- [ ] A server behind a user-installed CA works.
- [ ] A desktop and the phone on one target see each other's notes.
