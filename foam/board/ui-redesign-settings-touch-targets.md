---
title: "fix(web): 44px touch targets on mobile in Settings"
status: backlog
priority: P2
updated: 2026-12-26
---

Epic: [[epic-ui-redesign]] § Deferred work. Found by the design loop on
[[ui-redesign-9-settings-team]]; rated Medium (maintainer, 2026-12-26). Size M.

## Goal

Under 768px every Settings control meets `DESIGN.md`'s 44px touch target. At 375 today: buttons
and most selects are 32px, text inputs 40px, checkbox and radio rows 16–32px, some links 16px.

## Scope

The prototype has the same sizes and the `settings-agents` / `settings-team` screen baselines are
rendered from it, so one change covers the prototype, the app (design system) and the baselines,
re-rendered in CI, never on a developer host.

## Acceptance

- [ ] At 375, every control on each Settings section and dialog, solo and team mode, has a hit
      area of at least 44px.
- [ ] The prototype matches, and the CI baselines are re-rendered.
