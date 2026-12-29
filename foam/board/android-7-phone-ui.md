---
title: "feat(web,android): show only what works on a phone"
status: backlog
priority: P2
updated: 2026-12-30
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] (slice 7) · decisions O9–O11.

## Goal

No screen of the app offers something that cannot work there.

## Scope

- `/api/session` says it runs in the Android app; the SPA hides from that: Add vault and onboarding (O9), remote
  servers (O10), Git, GitHub, agents, public links, lock and devices, CLI and service (O11).
- Where the server would still accept a hidden feature, say in the PR whether it is also refused.
- `cda-design-loop` at phone width; strings through i18n.

## Acceptance

CI:

- [ ] `vitest` / browser tests: with the flag, each listed control is absent; without it, nothing changes (parity
      suite green).
- [ ] Emulator screenshots of the vault home, a note and each Settings section, attached to the PR.

Phone:

- [ ] Walk every Settings section: nothing dead, nothing cut off, primary controls reachable at the bottom.
