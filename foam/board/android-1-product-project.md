---
title: "feat(android): product project, API 36, 16 KB pages, back gesture, logs"
status: in-review
priority: P2
updated: 2026-12-30
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O14, O16, O22.

## Goal

The prototype becomes the product's Android project, meeting the platform requirements, checked on every change that
can break it.

## Scope

- Move to `android/`, its JNI crate keeping its own Cargo workspace (O14); `versionName` is the server's version, no
  `-prototype`.
- Minimum Android 11, API 30 (O16). Compile and target API 36 (re-check the level Play asks then); raise the Android
  Gradle Plugin as that needs. Checked 2026-12-30: Play asks 36; API 37 is announced for August 2027 (a Google Android
  blog, not confirmed on a Play Console help page): re-check before submission ([[android-9-play-release]]).
- Back gesture through the platform callback (`onBackPressed` is not called for an app targeting 36), API 30 included.
- NDK r28 or later, pinned; 16 KB alignment kept.
- Rust built `--locked`; the Android crate's lock is refreshed by the release steps in `RELEASING.md`.
- Server logs reach logcat; the start-error screen has "Copy logs" (O22), with no secret in them. The app sends no
  report.
- No-replace rename on Android (`fsio.rs`, today Linux and macOS only).
- CI: the workflow also runs when the server, the SPA or their lock files change; the emulator smoke runs on API 36.

## Acceptance

CI:

- [x] Debug and release variants build; the merged manifest holds `INTERNET` as its only permission
      (`FOREGROUND_SERVICE` comes with [[android-6-sync-open-leave]]).
- [x] Every `.so` has 16 KB-aligned segments and the package passes `zipalign -c -P 16`; a misaligned one fails the job.
- [x] Offline smoke on an API 36 emulator, plus: back goes to the previous page, and from the first page leaves the app.
- [x] A move onto a taken name is refused on Android (emulator, or a host test of the same code path).
- [x] `cargo test` of the library passes `--locked`.

Phone:

- [ ] The arm64 build starts, edits and keeps a note; back gesture and keyboard insets behave; "Copy logs" pastes
      readable logs after a forced start error.
