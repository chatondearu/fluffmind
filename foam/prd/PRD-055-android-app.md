# PRD-055 — FluffMind for Android on Google Play

- **Status**: approved (maintainer, 2026-12-30: merged PRs 438–440 and ordered android-1; O1–O32 decided the same day)
- **Date**: 2026-12-30
- **Tags**: #product #android
- **Plan**: [[../plans/PLAN-055-android-app|PLAN-055]] · **Board**: [[../board/epic-android|epic-android]] ·
  **ADR**: [[../decisions/ADR-037-android-library-over-jni|ADR-037]],
  [[../decisions/ADR-038-android-release-signing|ADR-038]] (both proposed) · **Amends**:
  [[PRD-045-remote-servers|PRD-045]] R3a on the phone (O28) · **Research**:
  [[../research/android-app|Android app]]

## Problem

FluffMind has no phone app. The prototype (`prototypes/android/`) proves the server and the SPA run inside one Android
app, but it is a debug APK: each CI build has a new key, so an update means uninstalling, which **deletes the notes**;
nothing gets notes out; attachments cannot be added; nothing syncs; a remote server cannot be reached; and it cannot go
on a store.

## Goals

- [ ] FluffMind published on Google Play, from an organisation account.
- [ ] Notes of the phone's own vaults live on the phone and work with no network and no account.
- [ ] Several vaults on the phone.
- [ ] The vaults of the user's FluffMind servers can be read and written from the phone, online.
- [ ] An update never loses a note.
- [ ] Notes can leave the phone (export) and arrive on it (import).
- [ ] Images and files can be attached, opened and saved.
- [ ] A vault syncs with a WebDAV folder or an S3 prefix, on app open and on leave.
- [ ] The same app is also downloadable as an APK from GitHub Releases, with the same signature.

## Non-goals

- Offline copies of a remote server's notes (maintainer, 2026-12-30: online only is enough). The text of an unsaved
  edit kept on the phone (O28) is not one.
- Git on the phone (snapshots, GitHub vaults of the phone, a shipped `git` / `ssh`). A server's Git vault is still
  reached through that server.
- Sync while the app is closed (periodic background sync).
- iOS, a Play tablet or Wear design, a share target, widgets, native screens.
- Automated upload to Play.
- Shipping in 2.0.0: **2.0.0 does not wait for Android; Android comes in 2.1.**

## Decided (not to reopen)

| Who / when | Decision |
| ---------- | -------- |
| Maintainer, 2026-12-29 | Name FluffMind (its id is replaced on 2026-12-31, below); local notes in the app's private storage; Android backup off. Its "permission `INTERNET` only" is changed by O1 |
| Maintainer, 2026-12-31 | Id `net.neomatix.fluffmind` (final): the name entered in the Play Console. The Android app only; the Linux desktop id does not change |
| Maintainer, 2026-12-30 | Store: Google Play, organisation account (no 12-tester closed test) |
| Maintainer, 2026-12-30 | First published version: local notes, export / import, stable signing, attachments, WebDAV / S3 sync on open and on leave. No Git on the phone |
| Maintainer, 2026-12-30 | 2.0.0 ships without Android; Android in 2.1 |
| Maintainer, 2026-12-30 | The prototype APK was tried on a phone and works |
| Maintainer, 2026-12-31 | Nothing of the app's data is copied by Android, **vault notes included**: no cloud backup and no device-to-device transfer. Moving to another phone is export / import, or sync |

Maintainer, 2026-12-30, the numbered choices (cards name them by number):

| # | Subject | Decision |
| - | ------- | -------- |
| O1 | Sync on leave | A short foreground service (`shortService`). Permissions are `INTERNET` and `FOREGROUND_SERVICE` |
| O2 | Sync triggers in the foreground | The engine's rules too (every 5 min, 2 min after a write), besides open, leave and Sync now. Open and leave also retry a target that failed (no network, for instance), inside its backoff; signed out or refused still stops it (maintainer, 2026-12-31) |
| O3 | WebDAV and S3 modules on a fresh install | Both already allowed for the instance; the user switches them on per vault (amends ADR-031 § 1.2 on Android) |
| O4 | Private certificates | System CAs and CAs the user installed on the phone |
| O5 | Encrypted (`age`) targets | Included |
| O6 | Export format | One `.zip` of the vault folder, without history and trash |
| O7 | Import | Into the current vault; a different file at a taken path is kept beside it under a new name |
| O8 | Where export / import live | HTTP routes in `fluffmind-server` and buttons in Settings; the app handles download and file picker |
| O6a | What "the vault folder" holds in an export (maintainer, 2026-12-30) | Every file inside the content roots (the whole folder without any), unknown types included; no dot entry, symlink or OS junk. Import refuses entries outside the roots. A team `read` member gets those files too: accepted |
| O7a | Export and import caps (maintainer, 2026-12-30) | 100 MiB a file, 2 GiB unpacked, 2 GiB zipped, 20000 entries. Export refuses over the same caps, so an export always imports back |
| O9 | Vaults on the phone | **Several**, each in private storage |
| O10 | Remote servers (PRD-045) | **Offered**: access to the servers' vaults matters to the maintainer. Online only is enough |
| O11 | Controls that cannot work (Git, GitHub, agents, public links, lock / devices, CLI and service) | Hidden through a platform flag in `/api/session` |
| O12 | Attachment sources | System file and photo picker, plus "Take a photo" through the camera app (no permission) |
| O13 | Opening a PDF or file | "Open in…" another app and "Save to…" |
| O14 | Product code | `android/`, its JNI crate as its own Cargo workspace |
| O15 | ABIs | `arm64-v8a` and `x86_64` |
| O16 | Minimum Android | 11 (API 30) |
| O17 | Play app signing key | The maintainer makes it and gives it to Play App Signing |
| O18 | Who signs | CI signs the Play bundle with a separate **upload** key, in a protected environment with the maintainer's approval. The APK is built and signed only on the maintainer's machine. The app signing key never enters CI. Design: [[../decisions/ADR-038-android-release-signing\|ADR-038]] |
| O19 | Upload to Play | By hand in the Console |
| O20 | APK outside Play | Yes, on GitHub Releases, same signature |
| O21 | `versionCode` | `MAJOR*1000000 + MINOR*10000 + PATCH*100 + n` (`n` = pre-release number, 99 for the final) |
| O22 | Crash reports and logs | Play's vitals, server logs in logcat, "Copy logs" on the error screen; nothing sent by the app |
| O23 | Privacy policy URL | A page of the docs site (GitHub Pages) |
| O24 | Data safety answer about sync and servers | "No data collected or shared" (the developer receives nothing; the user picks the destination). The maintainer reads Play's definitions before submitting: it is a legal statement of the organisation |
| O25 | Listing | English and French, free, all countries, not aimed at children |
| O26 | Licence notices | A licences page generated at build time |
| O27 | Removing a vault on the phone | It leaves the list only: the files stay and the app says so; adding the same name brings them back (desktop's behaviour) |
| O28 | An unsaved edit of a remote note when Android ends the app | The **unsaved text** is kept on the phone until it is saved or discarded. Amends PRD-045's "no local copy" for the phone; not an offline copy of the server's notes |
| O29 | Where the encrypted app signing key lives | A **new** private repository of the organisation, for release keys only; the maintainer creates it |
| O30 | How CI gets the upload key | Keystore and password as secrets of the protected environment; CI has no access to the private repository |
| O31 | Test builds that keep their notes | No stable debug key: CI debug APKs keep a new key each run; lasting tests use Play internal testing or an APK the maintainer signs |
| O32 | Play's "app access" statement | No account is needed; the sign-in is to the user's own server |

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Phone-only user | Installs from Play, writes notes offline, keeps work and personal vaults apart, exports a copy before changing phone |
| Server user | Adds their FluffMind server with its password, reads and writes its vaults while online |
| Desktop + phone user | Adds the same WebDAV or S3 target on both; opens the phone app and finds yesterday's notes; writes, leaves, finds them on the computer |
| User without Play | Installs the APK from GitHub Releases; a later Play or GitHub version installs over it |
| Prototype tester (maintainer) | Exports the notes over `adb` before installing the signed app (signature changes: uninstall needed once) |

## Requirements

### Functional

- [ ] F1 In the phone's vaults, notes, search, links, boards, graph, templates, note history and Recently deleted work
      offline.
- [ ] F2 An update signed with the app signing key (from Play or GitHub) installs over the previous one and keeps
      notes, settings, sync state and server sign-ins.
- [ ] F3 Export writes one local vault (notes, attachments, HTML pages, other files the app shows) to a place the user
      picks. Import brings such a copy into the current vault without overwriting any file.
- [ ] F4 Attach a file, an image or a new photo (25 MiB cap, types as on desktop); open a PDF or file in another app;
      save it out.
- [ ] F5 Add, test and remove a WebDAV or S3 target per vault; see its status, conflicts and pause / first-run confirms.
- [ ] F6 A sync of every vault's enabled targets runs when the app comes to the foreground and when the user leaves it.
      A run cut by Android never loses a local edit and a later run finishes it.
- [ ] F7 The app shows no control that cannot work on a phone.
- [ ] F8 The privacy policy is linked in the app.
- [ ] F9 English by default, French shipped, for native strings and SPA strings alike.
- [ ] F10 Add a vault by name (the app chooses its folder in private storage), switch between vaults, remove one (O27).
- [ ] F11 Add, sign in to, rename and remove a remote server; its vaults appear in the switcher and work as they do in
      the desktop app (PRD-045: reading, writing, live updates, attachments where the server allows them). The server
      lists the phone by a name a person recognises.
- [ ] F12 With no connection, a remote vault says so and never looks empty or deleted (next section); local vaults are
      unaffected.
- [ ] F13 The start-error screen copies the logs; they hold no secret.

### A remote vault on the phone

As the desktop app behaves (PRD-045, ADR-025 § 7); the phone adds that Android may end the app at any time.

**The one thing of a remote note kept on the phone (O28)** is the text of an edit that the server has not saved, so
that Android ending the app loses nothing. It goes once saved or discarded. It is not an offline copy: no other note,
no note list and nothing to browse or open while the server is unreachable.

| Situation | What the phone shows |
| --------- | -------------------- |
| Server unreachable | The vault stays in the switcher, under its server, marked offline, from the last stored vault list. Opening it shows "server unavailable" with Retry: no note list, no note text |
| Signed out (device revoked, password changed, expired) | The same place, with "Sign in again" |
| Server's API version differs | Marked incompatible, with the update hint |
| A note is open and the connection drops | The text stays on screen; a save that fails is marked "Offline — not saved" and retried once the server answers |
| Create, rename, move, delete while offline | Refused with a message; nothing changes |
| Android ends the app with an unsaved edit | The unsaved text is still on the phone and offered again; saving it follows the usual rules (a note changed meanwhile is a conflict, never an overwrite) (O28) |

A remote vault has no export, import or sync target on the phone: those belong to the server.

### Non-functional

- [ ] N1 The merged manifest holds `INTERNET` and `FOREGROUND_SERVICE`, nothing else.
- [ ] N2 The phone's server is reachable on `127.0.0.1` only, always locked; no secret opens it (as the prototype).
- [ ] N3 Release built from a locked dependency set, signed as ADR-038; no key in this repository.
- [ ] N4 16 KB page size: every native library and the package are aligned.
- [ ] N5 The target API level meets Play's requirement on the day of submission.
- [ ] N6 A remote server is reached over HTTPS (or a literal loopback address), as ADR-025 § 6. Its device credential
      and sync secrets stay in the app's private database, and unsaved remote text (O28) in private storage; Android
      backup and device-to-device transfer stay off.

## Google Play requirements

Found by web search on 2026-12-30. **Re-check each before submission.**

| Requirement | Source | Where |
| ----------- | ------ | ----- |
| New apps and updates target API 36 since 2026-08-31. Re-checked 2026-12-30: still 36. A Google Android blog says **API 37 will be required from August 2027** (not confirmed on a Play Console help page): re-check before submission | support.google.com/googleplay/android-developer/answer/11926878 | android-1, android-9 |
| 16 KB page size support for native code; updates without it refused from 2027-02-01 (NDK r28+ and AGP 8.5.1+ help) | developer.android.com/guide/practices/page-sizes | android-1 |
| Privacy policy on a public web page and linked in the app (written 2027-01-02: `apps/docs/privacy.md`, Settings → About; organisation approval pending) | no page recorded with the search | android-8 |
| Data safety form (draft: [[../research/android-play-declarations|Play declarations]]; Play's definitions not verified) | no page recorded with the search | android-8 |
| App bundle signed with an upload key, Play App Signing | developer.android.com/studio/publish/app-signing | android-2 |
| Package name registration / Android developer verification (on the Console checklist) | Play Console | android-0 |

Not searched, from the author's own knowledge, **verify in android-9**: listing assets (512 px icon, 1024×500 feature
graphic, at least two phone screenshots, short and full description), content rating, target audience, ads
declaration, "app access" statement, public developer contact, foreground service declaration.

Platform behaviour, also **not verified here**, that the cards test: an app targeting API 36 gets predictive back, so
`onBackPressed` is no longer called; Android 15+ may refuse network access to an app that left the foreground; a
`shortService` exists from API 34, is limited to a few minutes and may not be started from the background; on Android
13+ its notification is not shown without the notification permission, which the app does not ask for; a certificate
authority the user installed counts only if the app's network security configuration says so; a WebView has no PDF
viewer.

## Open decisions

None: O1–O32 are decided (§ Decided).

## Related project memory

- [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] — one Rust server, SPA embedded: the app embeds it.
- [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] — remote servers through the local server.
- [[../decisions/ADR-027-native-desktop-window|ADR-027]] — a system WebView on the loopback server: same shape.
- [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] — modules, the sync engine, one two-way source per vault.
- [[../decisions/ADR-036-version-store|ADR-036]] — history and trash need no Git.

With no Git on the phone, a desktop that shares a phone vault syncs it with the same WebDAV or S3 target and keeps Git
as commit-only there (one two-way source per vault).

## Success metrics

- Published on Play in 2.1, and the APK on the GitHub Release.
- One update installed over the published version keeps every note (phone check).
- A desktop and a phone on one target converge after open / leave, with a conflict copy and no loss when both edited.
- A note of a remote server is read and edited from the phone.
- On a real phone, measured and written here: cold start, sync on leave duration, a 5 000-note vault.

## Implementation pointer

[[../plans/PLAN-055-android-app|PLAN-055]]
