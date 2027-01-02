---
title: "epic: FluffMind for Android on Google Play (2.1)"
status: in-progress
priority: P2
updated: 2026-12-30
---

PRD: [[../prd/PRD-055-android-app|PRD-055]] · Plan: [[../plans/PLAN-055-android-app|PLAN-055]] · ADR:
[[../decisions/ADR-037-android-library-over-jni|ADR-037]], [[../decisions/ADR-038-android-release-signing|ADR-038]] ·
Research: [[../research/android-app|Android app]]

## Goal

The Android app, with its own vaults and access to the user's servers, published on Google Play and as an APK in 2.1.
2.0.0 does not wait for it.

## Gate

O1–O32 are decided and the maintainer approved PRD-055 on 2026-12-30: cards are `ready`, held by their `blocked_by`
(start order and maintainer steps: PLAN-055 § Start order).

## Slices, in order

| # | Card | Blocked by (card numbers) | CI can show | Needs a phone or the maintainer |
| - | ---- | ------------------------- | ----------- | ------------------------------- |
| 0 | [[android-0-play-console]] | — | nothing | all of it (maintainer) |
| 1 | [[android-1-product-project]] | — | build, API level, 16 KB, emulator smoke | arm64 runs |
| 2 | [[android-2-signing-bundle]] | 1 | bundle, version code, update over a previous build, fingerprint check | keys, secrets, the APK |
| 12 | [[android-12-loopback-cookie]] | 1 | nothing sent to another loopback port | — |
| 3 | [[android-3-export-import]] | 1, 12 | round trip | real file providers |
| 4 | [[android-4-attachments]] | 1, 3 | routes, emulator pickers | camera, viewer apps |
| 5 | [[android-5-sync-tls]] | 1 | engine against a container on the emulator | real HTTPS servers, private CA |
| 6 | [[android-6-sync-open-leave]] | 5 | triggers, cut run | freezing, network cuts, battery |
| 7 | [[android-7-phone-ui]] | 1 | SPA tests, screenshots | feel on a small screen |
| 8 | [[android-10-vaults]] | 3, 7 | add, switch, remove | switching on a small screen |
| 9 | [[android-11-remote-servers]] | 5, 6, 7 | a second instance as the server | real server, mobile data |
| 10 | [[android-8-privacy-docs]] | 3–7, 10, 11 | docs build, licences page | legal statements |
| 16 | [[android-16-sync-tls-review-minors]] | 5 | far-side asserts, wrong host name | device-to-device transfer |
| 17 | [[android-17-sync-leave-review-minors]] | 6 | the findings' tests | swipe from the recents |
| 18 | [[android-18-signing-review-minors]] | 2 | script tests, ADR-038 | the real `pepk.jar` |
| — | [[android-20-remove-vault-secrets]] | — | routes, tables emptied | the confirm on a small screen |
| 11 | [[android-9-play-release]] | 0, 2–8, 10, 11, 16 | release jobs | Console, phone pass |

## Acceptance

- [ ] Every slice `done`.
- [ ] The app is public on Google Play and its APK is on the GitHub Release.
- [ ] ADR-037 and ADR-038 `accepted`, PRD-055 `shipped`.

## Deferred work

Not in 2.1, no card yet: share target, sync while closed, Git on the phone, automated Play upload. Offline copies of a
server's notes are out of scope, not deferred.
