---
title: "docs(android): privacy policy, data safety answers, licences and user guide"
status: in-progress
priority: P2
updated: 2027-01-02
blocked_by: [android-3-export-import, android-4-attachments, android-6-sync-open-leave, android-7-phone-ui, android-10-vaults, android-11-remote-servers]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O23, O24, O26.

## Goal

What Play requires to be said is written, true of the built app, and reachable from it.

## Scope

- Privacy policy, a page of the docs site (O23): where notes are, what leaves the phone and to whom (the user's own
  sync target and FluffMind servers: notes, attachments, the password once at sign-in, the phone's name), what is kept
  on the phone (sync secrets, server credential, the unsaved text of a remote note until saved or discarded), no analytics, no account of ours, how to delete and how to revoke a
  lost phone. Linked in the app.
- A draft of the Data safety answers, "no data collected or shared" (O24), with the reason for each, for the maintainer
  to enter. **The maintainer reads Play's definitions before submitting: it is a legal statement of the
  organisation.**
- Licences page generated at build time (O26).
- Guide page: install from Play or the APK, export before uninstalling, several vaults, remote servers (online only,
  HTTPS, keep the server up to date), sync with a desktop (one two-way source; Git stays commit-only on the computer),
  limits (no Git, no sync while closed), moving to another phone (export / import or sync: Android copies nothing of
  the app, by backup or device transfer).

## Acceptance

CI:

- [ ] Docs build; the app holds the policy link and the licences page, the page listing the crates and packages of the
      build.
- [ ] No third-party network host in the app besides what the user configured (checked from the dependency list and
      written in the PR).

Maintainer:

- [ ] Policy text read and approved by the organisation; page public.
- [ ] Play's definitions of collected and shared data read, then the Data safety form filled.

Phone:

- [ ] The link opens in the browser; the guide's steps work as written.

## Done (2027-01-02)

Written without waiting for [[android-10-vaults]] and [[android-11-remote-servers]] (maintainer, 2027-01-02).

- Policy: `apps/docs/privacy.md`, `apps/docs/fr/privacy.md` (public once merged). Publisher NEO MATIX LIMITED,
  contact contact@neomatix.ltd.
- App: Settings → About (Android only): policy link and licences (`scripts/licences.mjs`, run by
  `android/build-rust.sh`).
- Guide: `apps/docs/guide/android.md`. Data safety and listing drafts:
  [[../research/android-play-declarations|Play declarations]].
- CI (`android.yml`): generator tests, the Gradle library list, and the emulator check of the About section.
- No third-party host: see the drafts' § Hosts and dependencies checked.
- rc.4 already shows Settings → Servers and Add vault (android-7 hid neither): the policy covers both, the guide says
  servers are not checked on a phone, the listing advertises neither.
