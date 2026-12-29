---
title: "chore(android): store listing, internal test and production release (2.1)"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-0-play-console, android-2-signing-bundle, android-3-export-import, android-4-attachments, android-6-sync-open-leave, android-7-phone-ui, android-8-privacy-docs]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] (slice 9) · decision O25.

## Goal

FluffMind is public on Google Play.

## Scope

- Listing texts (EN, FR) and images, screenshots taken from the built app.
- Re-check every Play requirement of PRD-055 and the unverified ones, and write the date and result there.
- Internal testing track first, then production.
- Release notes and `CHANGELOG.md` for 2.1.

## Acceptance

CI:

- [ ] The release job of the 2.1 tag yields the signed bundle; its version matches the tag.

Maintainer:

- [ ] Listing, content rating, target audience, ads, app access and data safety completed.
- [ ] Bundle uploaded to internal testing; the pre-launch report has no crash and no policy warning left unanswered.
- [ ] Promoted to production and approved.

Phone (installed from Play):

- [ ] Fresh install, write, attach, export, sync, leave, reopen.
- [ ] An update from the internal track keeps the notes.
- [ ] Typing with two different keyboards, suggestions on: no lost or doubled text.
- [ ] A 5 000-note vault: cold start and search timed; numbers written in PRD-055.
- [ ] A day in the background: the app reopens and works.
