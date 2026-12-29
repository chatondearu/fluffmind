---
title: "epic: FluffMind for Android on Google Play (2.1)"
status: backlog
priority: P2
updated: 2026-12-30
---

PRD: [[../prd/PRD-055-android-app|PRD-055]] · Plan: [[../plans/PLAN-055-android-app|PLAN-055]] · ADR:
[[../decisions/ADR-037-android-library-over-jni|ADR-037]] · Research: [[../research/android-app|Android app]]

## Goal

The self-contained Android app, published on Google Play in 2.1. 2.0.0 does not wait for it.

## Gate

The maintainer answers PRD-055 § Open decisions (O1–O26) and approves the PRD; cards then move to `ready`.

## Slices, in order

| # | Card | Blocked by | CI can show | Needs a phone or the maintainer |
| - | ---- | ---------- | ----------- | ------------------------------- |
| 0 | [[android-0-play-console]] | — | nothing | all of it (maintainer) |
| 1 | [[android-1-product-project]] | — | build, API level, 16 KB, emulator smoke | arm64 runs |
| 2 | [[android-2-signing-bundle]] | 1 | signed bundle, version code, update over a previous build | keys and secrets |
| 3 | [[android-3-export-import]] | 1 | round trip | real file providers |
| 4 | [[android-4-attachments]] | 1, 3 | routes, emulator pickers | camera, viewer apps |
| 5 | [[android-5-sync-tls]] | 1 | engine against a container on the emulator | real HTTPS servers, private CA |
| 6 | [[android-6-sync-open-leave]] | 5 | triggers, cut run | freezing, network cuts, battery |
| 7 | [[android-7-phone-ui]] | 1 | SPA tests, screenshots | feel on a small screen |
| 8 | [[android-8-privacy-docs]] | 3–7 | docs build, licences page | legal statements |
| 9 | [[android-9-play-release]] | 0, 2–8 | release job | Console, phone pass |

## Acceptance

- [ ] Every slice `done`.
- [ ] The app is public on Google Play.
- [ ] ADR-037 `accepted`, PRD-055 `shipped`.

## Deferred work

Not in 2.1, no card yet: share target, sync while closed, Git on the phone, an APK outside Play, automated Play upload.
