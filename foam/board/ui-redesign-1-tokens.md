---
title: "feat(design-system): Notion-derived tokens, Inter, Lucide icons and theme setting"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite]
---

Slice UI-1 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

Every screen switches to the new look at once: the `--fm-*` tokens from the root `DESIGN.md` replace the MD3 seed palette, with the old role names kept as aliases. The foundations every later slice relies on land here too: i18n (EN + FR, PRD-044 decision 1) and a lint rule that keeps agents on the tokens (decision 2).

## Prototype reference

Match `prototypes/ui-redesign/` for colours, type, radii, shadows and icons on every screen, light and dark (`tokens.css` is the source of the values). Parity items: [[epic-ui-redesign]] § Foundations (UI-1 lines). The `cda-design-loop` pass compares the restyled routes with the prototype's note, graph and settings screens at the same widths.

## Acceptance

- [ ] `--fm-*` variables (light, dark, `prefers-color-scheme`, `[data-theme]`) shipped from `packages/design-system`, values identical to `prototypes/ui-redesign/tokens.css`; Uno exposes them as colours (`bg-canvas`, `text-slate`, `bg-tag-blue-bg`…) with the `color-mix()` alpha trick (verified with a real `nuxt build` grep, per the package AGENTS.md).
- [ ] MD3 role names (`primary`, `surface-container-low`, `outline`…) point at the new variables (mapping table in the brief); `generateMd3Tokens` is no longer used at runtime.
- [ ] Inter Variable self-hosted (`@fontsource-variable/inter`, Latin subset); the Google Fonts link in `nuxt.config.ts` removed (works offline in the binary).
- [ ] **Token lint rule** (stylelint or an ESLint plugin, wired into `pnpm lint` and CI) fails on raw hex/`rgb()`/`hsl()` colours and raw `px` spacing in `apps/web` and `packages/editor-blocks` (`.vue` styles and Uno arbitrary values such as `bg-[#…]`, `p-[13px]`), everywhere except the tokens file; a test fixture proves it fails on a raw colour and passes on a token. This is the enforcement agents can't skip.
- [ ] **i18n set up** (`@nuxtjs/i18n` / `vue-i18n`): English default, French shipped; EN and FR message files with one key per string; every string of the screens UI-1 restyles moved to them (string extraction); a lint rule (`@intlify/eslint-plugin-vue-i18n` `no-raw-text` or equivalent) fails on hard-coded text in templates; a missing FR key falls back to EN and is reported by a check. The locale switch itself is in UI-9 (Appearance).
- [ ] Lucide icons via UnoCSS `preset-icons` (PRD-044 decision 6); `md3-body-sm` (35 uses, undefined today) defined or replaced; shortcuts radii follow the brief (no `rounded-full` nav rows).
- [ ] Theme setting System / Light / Dark keeps the no-flash inline script.
- [ ] ADR-022 written: static Notion-derived tokens replace the MD3 seed generator (supersedes the visual part of ADR-005's context, not its dual-entry rule).
- [ ] A11y: contrast of every text/background pair in the brief re-checked with a tool in both themes; `prefers-reduced-motion` sets transitions to 0.
- [ ] `cda-design-loop` at 375/768/1440 on `/`, a note, `/graph`, settings (before/after screenshots in the PR): PASS or PASS_WITH_NITS.
- [ ] SPA gzip size within +10% of the R4a build (measured, written here; the FR messages are lazy-loaded so they do not count against it).
- [ ] **Parity tests**: this card's items in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-1-tokens`); each ticked epic checklist line names its passing test id. The `app` target adapter in `e2e/parity/parity.ts` and the CI app step (start the binary on the fixture vault, set `PARITY_APP_URL`) land here, as the first UI card.
- [ ] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.
