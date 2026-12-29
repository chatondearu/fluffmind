---
title: "docs(android): privacy policy, data safety answers, licences and user guide"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-3-export-import, android-4-attachments, android-6-sync-open-leave, android-7-phone-ui]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] (slice 8) · decisions O23, O24, O26.

## Goal

What Play requires to be said is written, true of the built app, and reachable from it.

## Scope

- Privacy policy (O23): where notes are, what leaves the phone and to whom (the user's own sync server), no analytics,
  no account, how to delete. Linked in the app.
- A draft of the Data safety answers (O24) with the reason for each, for the maintainer to enter.
- Licences page (O26).
- Guide page: install, export before uninstalling, sync with a desktop (one two-way source; Git stays commit-only on
  the computer), limits (no Git, no sync while closed).

## Acceptance

CI:

- [ ] Docs build; the app holds the policy link and the licences page.
- [ ] No third-party network host in the app besides what the user configured (checked from the dependency list and
      written in the PR).

Maintainer:

- [ ] Policy text read and approved by the organisation; page public.
- [ ] Data safety form filled (re-check Play's definitions first).

Phone:

- [ ] The link opens in the browser; the guide's steps work as written.
