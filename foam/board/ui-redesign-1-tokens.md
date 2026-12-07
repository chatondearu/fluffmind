---
title: "feat(design-system): Notion-derived tokens, Inter, Lucide icons and theme setting"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door]
---

Slice UI-1 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

Every screen switches to the new look at once: the `--fm-*` tokens from `packages/design-system/DESIGN.md` replace the MD3 seed palette, with the old role names kept as aliases.

## Prototype reference

Match `prototypes/ui-redesign/` for colours, type, radii, shadows and icons on every screen, light and dark (`tokens.css` is the source of the values). Parity items: [[epic-ui-redesign]] § Foundations (UI-1 lines). The `cda-design-loop` pass compares the restyled routes with the prototype's note, graph and settings screens at the same widths.

## Acceptance

- [ ] `--fm-*` variables (light, dark, `prefers-color-scheme`, `[data-theme]`) shipped from `packages/design-system`, values identical to `prototypes/ui-redesign/tokens.css`; Uno exposes them as colours (`bg-canvas`, `text-slate`, `bg-tag-blue-bg`…) with the `color-mix()` alpha trick (verified with a real `nuxt build` grep, per the package AGENTS.md).
- [ ] MD3 role names (`primary`, `surface-container-low`, `outline`…) point at the new variables (mapping table in the brief); `generateMd3Tokens` is no longer used at runtime.
- [ ] Inter Variable self-hosted (`@fontsource-variable/inter`, Latin subset); the Google Fonts link in `nuxt.config.ts` removed (works offline in the binary).
- [ ] Lucide icons via UnoCSS `preset-icons`; `md3-body-sm` (35 uses, undefined today) defined or replaced; shortcuts radii follow the brief (no `rounded-full` nav rows).
- [ ] Theme setting System / Light / Dark keeps the no-flash inline script.
- [ ] ADR-022 written: static Notion-derived tokens replace the MD3 seed generator (supersedes the visual part of ADR-005's context, not its dual-entry rule).
- [ ] A11y: contrast of every text/background pair in the brief re-checked with a tool in both themes; `prefers-reduced-motion` sets transitions to 0.
- [ ] `cda-design-loop` at 375/768/1440 on `/`, a note, `/graph`, settings (before/after screenshots in the PR): PASS or PASS_WITH_NITS.
- [ ] SPA gzip size within +10% of the R4a build (measured, written here).
