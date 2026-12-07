---
title: "chore(design-system): drop MD3 aliases, dead screens and the prototype"
status: backlog
priority: P2
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-4-command-palette, ui-redesign-5-note-page, ui-redesign-6-graph, ui-redesign-7-boards, ui-redesign-8-lock-onboarding, ui-redesign-9-settings-team]
---

Slice UI-10 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **S**). Epic: [[epic-ui-redesign]].

## Goal

Nothing of the old visual system or the prototype is left.

## Acceptance

- [ ] MD3 role aliases, `md3-*` shortcuts, `generateMd3Tokens` and `@material/material-color-utilities` removed; `md3.css` replaced by the `--fm-*` file.
- [ ] Unused components and pages removed (grep proves no imports).
- [ ] `prototypes/ui-redesign/` deleted and its `eslint.config.mjs` ignore removed.
- [ ] Root `DESIGN.md`, `packages/design-system/AGENTS.md` and the brief say "shipped", not "proposed"; PRD-044 → shipped with its success metrics.
- [ ] Final `cda-design-loop` at 375/768/1440 on every main route, both themes: PASS or PASS_WITH_NITS; axe-core: zero serious/critical issues; SPA gzip size vs the R4a build written in PRD-044.
