# PRD-055 — FluffMind for Android on Google Play

- **Status**: review (the open decisions below wait for the maintainer)
- **Date**: 2026-12-30
- **Tags**: #product #android
- **Plan**: [[../plans/PLAN-055-android-app|PLAN-055]] · **Board**: [[../board/epic-android|epic-android]] ·
  **ADR**: [[../decisions/ADR-037-android-library-over-jni|ADR-037]] (proposed) · **Research**:
  [[../research/android-app|Android app]]

## Problem

FluffMind has no phone app. The prototype (`prototypes/android/`) proves the server and the SPA run inside one Android
app, but it is a debug APK: each CI build has a new key, so an update means uninstalling, which **deletes the notes**;
nothing gets notes out; attachments cannot be added; nothing syncs; and it cannot go on a store.

## Goals

- [ ] FluffMind published on Google Play, from an organisation account.
- [ ] Notes live on the phone and work with no network and no account.
- [ ] An update never loses a note.
- [ ] Notes can leave the phone (export) and arrive on it (import).
- [ ] Images and files can be attached, opened and saved.
- [ ] A vault syncs with a WebDAV folder or an S3 prefix, on app open and on leave.

## Non-goals

- Git on the phone (snapshots, GitHub vaults, a shipped `git` / `ssh`).
- Sync while the app is closed (periodic background sync).
- iOS, a Play tablet or Wear design, a share target, widgets, native screens.
- Shipping in 2.0.0: **2.0.0 does not wait for Android; Android comes in 2.1.**

## Decided (not to reopen)

| Who / when | Decision |
| ---------- | -------- |
| Maintainer, 2026-12-29 | Name FluffMind, id `io.github.chatondearu.fluffmind` (final); notes in the app's private storage; permission `INTERNET` only; Android backup off |
| Maintainer, 2026-12-30 | Store: Google Play, organisation account (no 12-tester closed test) |
| Maintainer, 2026-12-30 | First published version: local notes, export / import, stable signing, attachments, WebDAV / S3 sync on open and on leave. No Git on the phone |
| Maintainer, 2026-12-30 | 2.0.0 ships without Android; Android in 2.1 |
| Maintainer, 2026-12-30 | The prototype APK was tried on a phone and works |

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Phone-only user | Installs from Play, writes notes offline, exports a copy before changing phone |
| Desktop + phone user | Adds the same WebDAV or S3 target on both; opens the phone app and finds yesterday's notes; writes, leaves, finds them on the computer |
| Prototype tester (maintainer) | Exports the notes over `adb` before installing the signed app (signature changes: uninstall needed once) |

## Requirements

### Functional

- [ ] F1 Notes, search, links, boards, graph, templates, note history and Recently deleted work offline.
- [ ] F2 An update signed by Play installs over the previous one and keeps notes, settings and sync state.
- [ ] F3 Export writes the whole vault (notes, attachments, HTML pages, other files the app shows) to a place the user
      picks. Import brings such a copy back without overwriting any file.
- [ ] F4 Attach a file or an image from the phone (25 MiB cap, types as on desktop); open a PDF or file; save it out.
- [ ] F5 Add, test and remove a WebDAV or S3 target; see its status, conflicts and pause / first-run confirms.
- [ ] F6 A sync runs when the app comes to the foreground and when the user leaves it. A run cut by Android never loses
      an edit and the next run finishes it.
- [ ] F7 The app shows no control that cannot work on a phone.
- [ ] F8 The privacy policy is linked in the app.
- [ ] F9 English by default, French shipped, for native strings and SPA strings alike.

### Non-functional

- [ ] N1 Only `INTERNET` in the merged manifest, unless O1 says otherwise.
- [ ] N2 Server reachable on `127.0.0.1` only, always locked; no secret opens it (as the prototype).
- [ ] N3 Release built from a locked dependency set, signed with an upload key that is never in the repository.
- [ ] N4 16 KB page size: every native library and the package are aligned.
- [ ] N5 The target API level meets Play's requirement on the day of submission.

## Google Play requirements

Found by web search on 2026-12-30. **Re-check each before submission.**

| Requirement | Source | Where |
| ----------- | ------ | ----- |
| New apps and updates target API 36 since 2026-08-31. Android 17 (API 37) exists; a newer requirement was not confirmed either way | support.google.com/googleplay/android-developer/answer/11926878 | android-1 |
| 16 KB page size support for native code; updates without it refused from 2027-02-01 (NDK r28+ and AGP 8.5.1+ help) | developer.android.com/guide/practices/page-sizes | android-1 |
| Privacy policy on a public web page and linked in the app | no page recorded with the search | android-8 |
| Data safety form | no page recorded with the search | android-8 |
| App bundle signed with an upload key, Play App Signing | developer.android.com/studio/publish/app-signing | android-2 |
| Package name registration / Android developer verification (on the Console checklist) | Play Console | android-0 |

Not searched, from the author's own knowledge, **verify in android-9**: listing assets (512 px icon, 1024×500 feature
graphic, at least two phone screenshots, short and full description), content rating, target audience, ads
declaration, "app access" statement, public developer contact.

Platform behaviour, also **not verified here**, that the cards test: an app targeting API 36 gets predictive back, so
`onBackPressed` is no longer called; Android 15+ may refuse network access to an app that left the foreground; a
WebView has no PDF viewer.

## Open decisions

None is taken. Each has a recommendation. "Blocks" names the card that cannot start without the answer.

| # | Question | Options | Recommendation | Blocks |
| - | -------- | ------- | -------------- | ------ |
| O1 | How does the sync on leave stay alive? Options b and c add permissions to "`INTERNET` only" | a) best effort, no service; b) a short foreground service (`shortService`, adds `FOREGROUND_SERVICE`, shows a notification while it runs); c) WorkManager (AndroidX, adds several permissions, can retry later) | **b**: a likely gets its network cut; c reopens more of the permission decision. Verify on a phone | android-6 |
| O2 | While the app is in the foreground, what else triggers a sync? | a) the engine's rules too (every 5 min, 2 min after a write); b) open, leave and Sync now only | **a**: no new code, fewer conflicts | android-6 |
| O3 | WebDAV and S3 modules on a fresh install | a) both already allowed for the instance, the user switches them on per vault; b) off, as on desktop | **a**: two switches on a phone is one too many | android-5 |
| O4 | A server with a private or self-signed certificate (home NAS) | a) system CAs only; b) also CAs the user installed on the phone | **b**: common for self-hosted WebDAV; say so in the guide | android-5 |
| O5 | Encrypted (`age`) targets on the phone | a) included; b) hidden in the first version | **a**: already in the engine and the UI, and a desktop may already encrypt its target | android-5 |
| O6 | Export format | a) one `.zip` of the vault folder, without history and trash; b) copy the files into a folder the user picks; c) a) plus history | **a** | android-3 |
| O7 | Import | a) into the current vault, a different file at a taken path kept beside it under a new name; b) always into a new vault; c) refuse a non-empty vault | **a** (b needs several vaults, O9) | android-3 |
| O8 | Where export / import live | a) HTTP routes in `fluffmind-server` + buttons in Settings, the app handles the download and file picker (desktop and servers get it too); b) native Kotlin screens reading the files; c) JNI calls plus a JavaScript bridge | **a**: one implementation, behind the vault guards, tested by `cargo test` | android-3 |
| O9 | Vaults on the phone | a) one (`notes`), no "Add vault"; b) several, each in private storage | **a** for the first version | android-7 |
| O10 | Remote servers (PRD-045) on the phone | a) hidden; b) offered (needs the TLS work anyway) | **a**: not in the decided scope, a second set of things to test | android-7 |
| O11 | Other controls that cannot work: Git, GitHub, agents, public links, lock / devices, CLI and service | a) hidden through a platform flag in `/api/session`; b) left showing "unavailable" | **a** | android-7 |
| O12 | Attachment sources | a) the system file and photo picker; b) a) plus "Take a photo" through the camera app (no permission) | **b** | android-4 |
| O13 | Opening a PDF or file | a) "Open in…" another app and "Save to…"; b) "Save to…" only; c) a PDF viewer bundled in the SPA | **a** | android-4 |
| O14 | Where the product code goes | a) `android/` with its JNI crate as its own Cargo workspace (as today); b) `android/` with the crate in `crates/`, in the root workspace; c) stay in `prototypes/` | **a**: host `cargo` commands and the image stay as they are | android-1 |
| O15 | ABIs in the bundle | a) `arm64-v8a`; b) + `x86_64` (Chromebooks, emulators); c) + `armeabi-v7a` (old phones) | **b**: `x86_64` is already built for CI; 32-bit ARM is untested | android-2 |
| O16 | Minimum Android | a) 11 (API 30, as the prototype); b) lower, with AndroidX | **a** | android-1 |
| O17 | Play app signing key | a) Google generates it; b) the maintainer makes it and uploads it, so an APK outside Play can carry the same signature | **a** if O20 is a), else **b** | android-0 |
| O18 | Who signs the release bundle | a) CI, upload keystore in repository secrets the maintainer sets, behind a protected environment; b) the maintainer, on their machine | **a** | android-2 |
| O19 | Upload to Play | a) by hand in the Console; b) CI with a service account | **a** for 2.1, b later | android-2 |
| O20 | An APK outside Play (GitHub Release) | a) no, Play only; b) yes, signed with the same key | **a** for 2.1 | android-2 |
| O21 | `versionCode` | a) derived from the version (`MAJOR*1000000 + MINOR*10000 + PATCH*100 + n`, `n` = pre-release number, 99 for the final); b) the CI run number; c) a number committed by hand | **a**: reproducible, increases with every release | android-2 |
| O22 | Crash reports and logs | a) Play's own vitals, server logs to logcat, nothing sent by the app; b) a) plus "Copy logs" on the error screen; c) a crash SDK | **b** | android-1 |
| O23 | Privacy policy URL | a) a page of the docs site (GitHub Pages); b) a domain of the organisation | **a** unless the organisation has a domain it wants shown | android-8 |
| O24 | Data safety answer about sync: notes go to a server the user picks | a) "no data collected or shared" (the developer receives nothing; user-chosen transfer); b) declare the user content as collected | **a**, **after reading Play's definitions**: this is a legal statement by the organisation | android-8 |
| O25 | Listing: languages, price, countries, audience | a) English + French, free, all countries, not aimed at children; b) other | **a** | android-9 |
| O26 | Open-source licence notices in the app | a) a licences page generated at build time; b) a link to the repository | **a**: the bundled licences ask for their text to travel with the code | android-8 |

## Related project memory

- [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] — one Rust server, SPA embedded: the app embeds it.
- [[../decisions/ADR-027-native-desktop-window|ADR-027]] — a system WebView on the loopback server: same shape.
- [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] — modules, the sync engine, one two-way source per vault.
- [[../decisions/ADR-036-version-store|ADR-036]] — history and trash need no Git.

With no Git on the phone, a desktop that shares the vault syncs it with the same WebDAV or S3 target and keeps Git as
commit-only there (one two-way source per vault).

## Success metrics

- Published on Play in 2.1.
- One update installed over the published version keeps every note (phone check).
- A desktop and a phone on one target converge after open / leave, with a conflict copy and no loss when both edited.
- On a real phone, measured and written here: cold start, sync on leave duration, a 5 000-note vault.

## Implementation pointer

[[../plans/PLAN-055-android-app|PLAN-055]]
