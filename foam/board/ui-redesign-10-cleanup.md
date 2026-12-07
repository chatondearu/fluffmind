---
title: "chore(design-system): prove prototype parity, then drop MD3, dead screens and the prototype"
status: backlog
priority: P2
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-1-tokens, ui-redesign-2-components, ui-redesign-3-app-shell, ui-redesign-4-command-palette, ui-redesign-5-note-page, ui-redesign-6-graph, ui-redesign-7-boards, ui-redesign-8-lock-onboarding, ui-redesign-9-settings-team]
---

Slice UI-10 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **S**). Epic: [[epic-ui-redesign]].

## Goal

The shipped UI matches the prototype all the way (owner, 2026-12-07); only then is the prototype deleted with the rest of the old visual system.

## Prototype reference

The whole prototype. A final side-by-side walk-through of every item in [[epic-ui-redesign]] § Definition of done = prototype parity, prototype and app open together.

## Acceptance

- [ ] **Parity checklist fully ticked**: every item in [[epic-ui-redesign]] § Definition of done = prototype parity is checked, each with the PR that shipped it and its passing parity test id. An item that cannot ship gets an owner-approved note in the checklist and a card in § Deferred work (not a silent drop).
- [ ] **Full parity suite green on the `app` target**: `pnpm run test:parity` with every item and screen `done: true` in `e2e/parity/status.json` (no `fixme` left), every screenshot comparison required and passing, in CI (`parity-ui` job).
- [ ] **Owner sign-off** on parity (owner checkpoint 3), recorded here and in the epic (date + PR or comment link), after a side-by-side review of prototype and app at 375/768/1440, both themes.
- [ ] When the prototype goes: the `prototype` target is removed from `e2e/parity/playwright.config.ts`; the `app` target keeps running against the committed baselines in `e2e/parity/__screenshots__/` (they are the prototype's record).
- [ ] Final `cda-design-loop` at 375/768/1440 on every main route, both themes, compared with the prototype: PASS or PASS_WITH_NITS; axe-core: zero serious/critical issues; SPA gzip size vs the R4a build written in PRD-044.
- [ ] Only after the two items above: `prototypes/ui-redesign/` deleted and its `eslint.config.mjs` ignore removed.
- [ ] MD3 role aliases, `md3-*` shortcuts, `generateMd3Tokens` and `@material/material-color-utilities` removed; `md3.css` replaced by the `--fm-*` file.
- [ ] Unused components and pages removed (grep proves no imports).
- [ ] Root `DESIGN.md` (the design system), `foam/product/design-rationale.md` § Design system and `packages/design-system/AGENTS.md` say "shipped", not "proposed"; PRD-044 → shipped with its success metrics.
- [ ] No hard-coded UI string left anywhere in `apps/web` and `packages/editor-blocks` (the i18n lint rule covers every file, no ignore list); every route checked in EN and FR.
