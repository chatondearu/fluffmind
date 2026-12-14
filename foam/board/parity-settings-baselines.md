---
title: "test(e2e): re-render the settings-agents and settings-team baselines with the Modules entry"
status: backlog
priority: P3
updated: 2026-12-14
blocked_by: []
---

From #337 (owner decision Modules1b, 2026-12-14, [[epic-ui-redesign]]). Size XS. Orchestrator
request, 2026-12-14.

## Goal

The `settings-agents` and `settings-team` screenshot baselines show the Settings section list as it
is now, so they pass without spending the screenshot tolerance.

## Problem

#337 added "Modules" to the Settings section list for admins and the solo owner, in the app and in
the prototype (`prototypes/ui-redesign/app.js`). The committed full-page baselines
(`e2e/parity/__screenshots__/`) predate it: both screens still pass, but only inside
`maxDiffPixelRatio: 0.01` (`e2e/parity/playwright.config.ts`). The extra row eats tolerance a real
regression of those pages would need.

## Plan

Re-render the two baselines on Linux per `e2e/parity/README.md` (screenshot section): take them from
CI's `parity-ui-baselines` artifact (or `pnpm run test:parity:update` on Linux), commit
`__screenshots__/settings-agents*` and `settings-team*` only. Never from the NixOS dev host (fonts).

## Acceptance

- [ ] The two baselines show the Modules entry; no other baseline changes.
- [ ] CI `parity-ui` green.
