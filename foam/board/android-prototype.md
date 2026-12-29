---
title: "feat(android): prototype app, offline notes in a debug APK"
status: in-review
priority: P2
updated: 2026-12-29
---

## Goal

A self-contained Android app: the Rust server and the SPA on the phone, notes on the device. First a debug APK the
maintainer installs by hand. Research and recommendation: [[../research/android-app|Android app]].

## Acceptance

- [ ] `prototypes/android/`: the server as a JNI library, a WebView activity, `crates/` unchanged.
- [ ] CI (`.github/workflows/android.yml`) builds the APK and uploads it as an artifact.
- [ ] Open, read, edit and save a note offline, checked on an emulator in CI.
- [ ] What Git and sync would take on Android is written down.
- [ ] The maintainer tried it on a phone (keyboard included) and decided on § 6 of the research note.
