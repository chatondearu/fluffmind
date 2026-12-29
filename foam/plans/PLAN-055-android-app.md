# PLAN-055 — FluffMind for Android on Google Play

- **Status**: draft (starts once PRD-055 is approved)
- **PRD**: [[../prd/PRD-055-android-app|PRD-055]]
- **Board**: [[../board/epic-android|epic-android]]
- **Date**: 2026-12-30

## Summary

Turn the prototype into the published app: a product project, a signed release bundle, export / import, attachments,
WebDAV / S3 sync, phone-only UI, privacy documents, then the Play release. Ships in 2.1.

Where this plan names a choice still open (O1–O26 in the PRD), it describes the recommended option; an answer that
differs changes that card first.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../decisions/ADR-021-rust-core-single-binary\|ADR-021]] | One server; no second implementation of vault rules in Kotlin |
| [[../decisions/ADR-037-android-library-over-jni\|ADR-037]] (proposed) | Server as a library in the app process, WebView on loopback, always locked, small JNI surface |
| [[../decisions/ADR-031-modules-and-sync-engine\|ADR-031]] | Sync goes through the engine and its guards; one two-way source; module routes 404 when off |
| [[../decisions/ADR-026-vault-attachments\|ADR-026]] / [[../decisions/ADR-029-attachments-next-to-notes\|ADR-029]] | Attachment writes go through the existing routes (sniffed, capped, never overwriting) |
| [[../decisions/ADR-036-version-store\|ADR-036]] | A delete still goes through the trash |

Repository rules that apply to every slice: a new route gets a class in `server.rs::need` and rows in the route-table
tests; every UI string goes through i18n (EN, FR); UI follows `DESIGN.md` and runs `cda-design-loop`; `pnpm run parity`
stays clean.

## Scope

In: the PRD's requirements. Out: its non-goals.

## Slices

One PR per row (android-0 and part of android-9 are maintainer steps without a PR). Order is the merge order; rows with
the same "After" may run in parallel.

| # | Card | What it delivers | After | Open decisions |
| - | ---- | ---------------- | ----- | -------------- |
| 0 | [[../board/android-0-play-console\|android-0]] | Organisation account, verification, app entry (maintainer) | — | O17 |
| 1 | [[../board/android-1-product-project\|android-1]] | Product project: API 36, 16 KB, back gesture, logs, locked build, CI | — | O14, O16, O22 |
| 2 | [[../board/android-2-signing-bundle\|android-2]] | Stable keys, version code, signed release bundle | 1 | O15, O18–O21 |
| 3 | [[../board/android-3-export-import\|android-3]] | Export and import | 1 | O6–O8 |
| 4 | [[../board/android-4-attachments\|android-4]] | Picker, open, save | 1 (3 for the download handling) | O12, O13 |
| 5 | [[../board/android-5-sync-tls\|android-5]] | HTTPS from the server, WebDAV / S3 usable | 1 | O3–O5 |
| 6 | [[../board/android-6-sync-open-leave\|android-6]] | Sync on open and on leave | 5 | O1, O2 |
| 7 | [[../board/android-7-phone-ui\|android-7]] | Only controls that work | 1 | O9–O11 |
| 8 | [[../board/android-8-privacy-docs\|android-8]] | Privacy policy, data safety, licences, user guide | 3–7 | O23, O24, O26 |
| 9 | [[../board/android-9-play-release\|android-9]] | Listing, internal testing, phone pass, production, 2.1 | 0, 2–8 | O25 |

android-0 starts first: account and verification delays are outside our control. android-2 and android-3 come before
anyone keeps real notes in the app.

## Technical approach

- **Project**: the prototype moves (O14); its JNI crate stays a thin adapter. Anything reusable (export, import, sync
  triggers, platform flag, the Android no-replace rename) is written in `fluffmind-server`, where `cargo test` covers it
  on Linux.
- **JNI surface** grows from `start` to a few calls: initialise TLS with the app context, "came to the foreground",
  "left". Everything else stays HTTP.
- **Platform flag**: `/api/session` says it runs in the Android app; the SPA hides from that one flag.
- **Release**: the Android job joins the release workflow on a `v*` tag, after the version check, and never blocks a
  release before 2.1 (it is added only when android-2 is merged and 2.0.0 is out, or is made non-required).

## Verification levels

Each card splits its acceptance in three:

- **CI**: host `cargo test` / `vitest`, the built package inspected, an x86-64 emulator.
- **Phone**: a real arm64 device. CI cannot show: the arm64 library running, keyboards, process freezing and network
  cuts, vendor battery rules, system pickers of real apps, an update installed by Play.
- **Maintainer**: Console, keys, secrets, legal statements. No agent creates or handles a key.

## Tasks

- [ ] android-0 account and app entry
- [ ] android-1 product project
- [ ] android-2 signing and bundle
- [ ] android-3 export / import
- [ ] android-4 attachments
- [ ] android-5 TLS and sync
- [ ] android-6 sync on open and leave
- [ ] android-7 phone UI
- [ ] android-8 privacy and docs
- [ ] android-9 Play release

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| Android cuts the leave sync (freeze, network) | O1; an interrupted run is re-planned; measured on the phone before release |
| Notes lost: uninstall, or a changed signature | Export before real use; one signature from Play onwards; the store text and guide say uninstall deletes notes |
| Play rules move | Every requirement is re-checked in android-9 before submission |
| A release build differs from the tested debug build (R8 strips JNI or TLS classes) | CI runs the emulator smoke on a minified but debuggable build type |
| Keyboard suggestions misbehave in `contenteditable` on other keyboards | Phone pass with two keyboards in android-9 |
| Private upload key lost | Play App Signing lets the upload key be reset |

## Test plan

Seams: the server's HTTP routes and public functions (host); the JNI library's `start` and lifecycle calls (host test,
as the prototype's); the installed app through WebView DevTools and `adb` (emulator); a person on a phone.

## Verification

- [ ] Lint / test / build per project conventions, parity clean
- [ ] ADR-037 accepted, or changed to what was built
- [ ] PRD measures written; PRD `shipped`
