# PLAN-055 — FluffMind for Android on Google Play

- **Status**: in progress (PRD-055 approved on 2026-12-30)
- **PRD**: [[../prd/PRD-055-android-app|PRD-055]]
- **Board**: [[../board/epic-android|epic-android]]
- **Date**: 2026-12-30

## Summary

Turn the prototype into the published app: a product project, signed releases (Play bundle and GitHub APK), export /
import, attachments, WebDAV / S3 sync, several vaults, remote servers, phone-only UI, privacy documents, then the Play
release. Ships in 2.1.

PRD-055 O1–O32 are decided and the maintainer approved the PRD on 2026-12-30: cards are `ready`, held by their
`blocked_by`.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../decisions/ADR-021-rust-core-single-binary\|ADR-021]] | One server; no second implementation of vault rules in Kotlin |
| [[../decisions/ADR-037-android-library-over-jni\|ADR-037]] (proposed) | Server as a library in the app process, WebView on loopback, always locked, small JNI surface, two permissions |
| [[../decisions/ADR-038-android-release-signing\|ADR-038]] (proposed) | CI holds only the upload key; build without secrets, sign in the approved job; APK signed by the maintainer |
| [[../decisions/ADR-025-remote-servers-local-proxy\|ADR-025]] | The local server is the only client of a remote; HTTPS; no cached note (on the phone, only unsaved text is kept: ADR-037 § 12); device credential never sent to the page |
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
the same "After" may run in parallel. Card numbers are names, not the order.

| # | Card | What it delivers | After | Decisions |
| - | ---- | ---------------- | ----- | ------------------------ |
| 0 | [[../board/android-0-play-console\|android-0]] | Organisation account, verification, app entry (maintainer) | — | O17 |
| 1 | [[../board/android-1-product-project\|android-1]] | Product project: API 36, 16 KB, back gesture, logs, locked build, CI | — | O14, O16, O22 |
| 2 | [[../board/android-2-signing-bundle\|android-2]] | Keys, version code, signed bundle, signed APK | 1 | O15, O18–O21, O29–O31 |
| 12 | [[../board/android-12-loopback-cookie\|android-12]] | The session cookie reaches no other loopback port (phone and locked desktop) | 1 | maintainer, 2026-12-30 |
| 3 | [[../board/android-3-export-import\|android-3]] | Export and import | 1, 12 | O6–O8 |
| 4 | [[../board/android-4-attachments\|android-4]] | Picker, camera, open, save | 1, 3 | O12, O13 |
| 5 | [[../board/android-5-sync-tls\|android-5]] | HTTPS from the server, WebDAV / S3 usable | 1 | O3–O5 |
| 6 | [[../board/android-6-sync-open-leave\|android-6]] | Sync on open and on leave, the short service | 5 | O1, O2 |
| 7 | [[../board/android-7-phone-ui\|android-7]] | The platform flag; only controls that work | 1 | O11 |
| 8 | [[../board/android-10-vaults\|android-10]] | Several vaults | 3, 7 | O9, O27 |
| 9 | [[../board/android-11-remote-servers\|android-11]] | Remote servers | 5, 6, 7 | O10, O28 |
| 10 | [[../board/android-8-privacy-docs\|android-8]] | Privacy policy, data safety, licences, user guide | 3–7, 10, 11 | O23, O24, O26 |
| 16 | [[../board/android-16-sync-tls-review-minors\|android-16]] | Review minors of PR 446; device-to-device transfer checked | 5 | maintainer, 2026-12-31 |
| 11 | [[../board/android-9-play-release\|android-9]] | Listing, internal testing, phone pass, production, 2.1 | 0, 2–8, 10, 11, 16 | O25, O32 |

android-0 starts first: account and verification delays are outside our control. android-2 and android-3 come before
anyone keeps real notes in the app.

## Start order

Once PRD-055 is approved. A card can start when the cards in its "After" column are merged.

**No maintainer step needed to start or merge**, in this order:

1. android-1 (nothing before it).
2. android-12, android-5, android-7 (in parallel, after 1), then android-3 (after 12).
3. android-4 (after 3), android-6 (after 5).
4. android-10 (after 3 and 7), android-11 (after 5, 6 and 7).

android-2's code and CI acceptance (release build, version code, signing job and APK script tried with throwaway keys)
can start after android-1, beside step 2; the card is not `done` before the maintainer's keys.

**Waits for a maintainer step:**

| What | Waits for |
| ---- | --------- |
| android-0 | Maintainer only; **can start now**, no card before it |
| Real app signing key (android-2) | The checks of ADR-038 § Consequences (the private repository of O29 exists: `chatondearu/release-keys`, empty but for its README on 2026-12-30) |
| PEPK enrolment, package registration (android-0, android-2) | The app entry in the Play Console and the app signing key |
| Signed bundle from CI (android-2) | The upload key, the protected environment and its secrets (O30) |
| android-8 `done` | The maintainer approves the policy and reads Play's definitions; its draft can be written after its "After" cards |
| android-9 | The Play Console (android-0), the keys (android-2) and every other card |
| Phone checks of any card | A real device, by the maintainer |

## Technical approach

- **Project**: the prototype moves to `android/`; its JNI crate stays a thin adapter in its own workspace. Anything
  reusable (export, import, sync triggers, platform flag, vault folder rule, device name, the Android no-replace
  rename) is written in `fluffmind-server`, where `cargo test` covers it on Linux.
- **JNI surface** grows from `start` to a few calls: initialise TLS with the app context, the device's name, "came to
  the foreground", "left" (which answers when the leave work is done, for the service). Everything else stays HTTP.
- **Platform flag**: `/api/session` says it runs in the Android app; the SPA hides from that one flag.
- **Vaults**: the existing `[[vaults]]` editing routes; on Android the server only accepts folders under `vaults/`.
- **Remote servers**: PRD-045 as built. The loopback solo instance already allows them; the work is TLS, the device's
  name, the app's lifecycle and the phone layout.
- **Release**: on a `v*` tag, an unprivileged job builds the bundle and an approved job signs it (ADR-038); a script
  builds the APK on the maintainer's machine. Neither blocks a release before 2.1 (added only once 2.0.0 is out, or
  made non-required).

## Verification levels

Each card splits its acceptance:

- **CI**: host `cargo test` / `vitest`, the built package inspected, an x86-64 emulator.
- **Phone**: a real arm64 device. CI cannot show: the arm64 library running, keyboards, process freezing and network
  cuts, vendor battery rules, system pickers of real apps, an update installed by Play.
- **Maintainer**: Console, keys, secrets, legal statements. No agent creates or handles a key.

## Tasks

- [ ] android-0 account and app entry
- [ ] android-1 product project
- [ ] android-2 signing, bundle and APK
- [ ] android-3 export / import
- [ ] android-4 attachments
- [ ] android-5 TLS and sync
- [ ] android-6 sync on open and leave
- [ ] android-7 phone UI
- [ ] android-10 several vaults
- [ ] android-11 remote servers
- [ ] android-8 privacy and docs
- [ ] android-16 review minors of PR 446
- [ ] android-9 Play release

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| Android cuts the work on leave (freeze, network), longer with several vaults | The short service with its limit; an interrupted run is re-planned; measured on the phone before release |
| A remote edit not yet sent is lost when Android ends the app | Its unsaved text is kept on the phone until saved or discarded (O28) |
| Notes lost: uninstall, or a changed signature | Export before real use; one signature everywhere; the store text and guide say uninstall deletes notes |
| A remote server older or newer than the app (Play updates the app by itself) | The API handshake marks it incompatible; the guide says to update the server |
| Play rules move | Every requirement is re-checked in android-9 before submission |
| A release build differs from the tested debug build (R8 strips JNI or TLS classes) | CI runs the emulator smoke on a minified but debuggable build type |
| Keyboard suggestions misbehave in `contenteditable` on other keyboards | Phone pass with two keyboards in android-9 |
| Upload key lost or leaked | Play App Signing lets it be reset |
| App signing key lost | sops with an offline backup recipient (ADR-038) |

## Test plan

Seams: the server's HTTP routes and public functions (host); the JNI library's `start` and lifecycle calls (host test,
as the prototype's); the installed app through WebView DevTools and `adb` (emulator); a second FluffMind instance and
WebDAV / S3 containers as the far side; a person on a phone.

## Verification

- [ ] Lint / test / build per project conventions, parity clean
- [ ] ADR-037 and ADR-038 accepted, or changed to what was built
- [ ] PRD measures written; PRD `shipped`
