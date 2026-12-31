---
title: "chore(android): store listing, internal test, production and APK release (2.1)"
status: ready
priority: P2
updated: 2026-12-30
blocked_by: [android-0-play-console, android-2-signing-bundle, android-3-export-import, android-4-attachments, android-5-sync-tls, android-6-sync-open-leave, android-7-phone-ui, android-8-privacy-docs, android-10-vaults, android-11-remote-servers, android-16-sync-tls-review-minors]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O19, O20, O25, O32.

## Goal

FluffMind is public on Google Play, and its APK is on the GitHub Release.

## Scope

- Listing texts (EN, FR) and images, screenshots taken from the built app; free, all countries, not aimed at children
  (O25).
- Re-check every Play requirement of PRD-055 and the unverified ones, and write the date and result there.
- Internal testing track first, then production, uploaded by hand (O19).
- The APK of the same version, signed by the maintainer, on the GitHub Release (O20).
- Release notes and `CHANGELOG.md` for 2.1.

## Acceptance

CI:

- [ ] The release jobs of the 2.1 tag yield the bundle signed with the upload key, after approval; its version matches
      the tag and its signer the committed fingerprint.

Maintainer:

- [ ] Listing, content rating, target audience, ads, app access ("no account needed; the
      sign-in is to the user's own server", O32), foreground service declaration if asked, and
      data safety completed.
- [ ] Bundle uploaded to internal testing; the pre-launch report has no crash and no policy warning left unanswered.
- [ ] Promoted to production and approved.
- [ ] APK built, signed, fingerprint checked and attached to the release.

Phone (installed from Play):

- [ ] Fresh install, write, second vault, attach, export, sync, sign in to a server, leave, reopen.
- [ ] An update from the internal track keeps the notes, vaults and server sign-in.
- [ ] Typing with two different keyboards, suggestions on: no lost or doubled text.
- [ ] A 5 000-note vault: cold start and search timed; numbers written in PRD-055.
- [ ] A day in the background: the app reopens and works.
