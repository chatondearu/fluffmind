---
title: "feat(web,android): show only what works on a phone"
status: in-review
priority: P2
updated: 2026-12-31
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decision O11. Several vaults and remote
servers **stay** (O9, O10): [[android-10-vaults]], [[android-11-remote-servers]].

## Goal

No screen of the app offers something that cannot work there.

## Scope

- `/api/session` says it runs in the Android app; the SPA hides from that: Git, GitHub, agents, public links, lock and
  devices, CLI and service.
- "Cannot work" is about the phone: a remote vault still shows what its server does (Git status, Sync now) and works
  through the relay.
- "This computer" reads "This phone".
- Where the server would still accept a hidden feature, say in the PR whether it is also refused.
- `cda-design-loop` at phone width; strings through i18n.

## Acceptance

CI:

- [ ] `vitest` / browser tests: with the flag, each listed control is absent; without it, nothing changes (parity
      suite green).
- [ ] Emulator screenshots of the vault home, a note and each Settings section, attached to the PR.

Phone:

- [ ] Walk every Settings section: nothing dead, nothing cut off, primary controls reachable at the bottom.
