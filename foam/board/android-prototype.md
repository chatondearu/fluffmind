---
title: "feat(android): prototype app, offline notes in a debug APK"
status: done
priority: P2
updated: 2026-12-30
---

## Goal

A self-contained Android app: the Rust server and the SPA on the phone, notes on the device. First a debug APK the
maintainer installs by hand. Research and recommendation: [[../research/android-app|Android app]].

## Acceptance

- [x] `prototypes/android/`: the server as a JNI library, a WebView activity, `crates/` unchanged.
- [x] CI (`.github/workflows/android.yml`) builds the APK and uploads it as an artifact.
- [x] Open, read, edit and save a note offline, checked on an emulator in CI.
- [x] What Git and sync would take on Android is written down.
- [x] The maintainer tried it on a phone and decided the next step (2026-12-30): publish on Google Play,
      [[epic-android]].
