---
title: "feat(android): HTTPS from the server, WebDAV and S3 targets on the phone"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] (slice 5) · decisions O3–O5.

## Goal

A WebDAV or S3 target can be added, tested and run on the phone.

## Scope

- Initialise `rustls-platform-verifier` with the app context at start, with its Android component in Gradle, kept by
  R8.
- Turn the sync scheduler on; module defaults per O3; user-installed CAs per O4; encryption per O5.
- A target's secrets stay in the app's private database; backup stays off.

## Acceptance

CI:

- [ ] Emulator against a WebDAV container and an S3 container of the runner (loopback `http` through `adb reverse`):
      add, Test connection, first run with its confirm, push, pull, one conflict copy, an encrypted target.
- [ ] TLS: an HTTPS request from the server succeeds against a certificate the device trusts and fails against one it
      does not (test CA on the emulator), on the minified variant.

Phone:

- [ ] Sync with a real WebDAV server and a real S3 provider over public certificates.
- [ ] With O4 b): a server behind a user-installed CA works.
- [ ] A desktop and the phone on one target see each other's notes.
