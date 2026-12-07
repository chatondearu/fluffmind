---
title: "feat(design-system): Notion-derived tokens, Inter, Lucide icons and theme setting"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite]
---

Slice UI-1 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]]. PR: [#182](https://github.com/chatondearu/fluffmind/pull/182).

## Goal

Every screen switches to the new look at once: the `--fm-*` tokens from the root `DESIGN.md` replace the MD3 seed palette, with the old role names kept as aliases. The foundations every later slice relies on land here too: i18n (EN + FR, PRD-044 decision 1) and a lint rule that keeps agents on the tokens (decision 2).

## Prototype reference

Match `prototypes/ui-redesign/` for colours, type, radii, shadows and icons on every screen, light and dark (`tokens.css` is the source of the values). Parity items: [[epic-ui-redesign]] § Foundations (UI-1 lines). The `cda-design-loop` pass compares the restyled routes with the prototype's note, graph and settings screens at the same widths.

## Acceptance

- [x] `--fm-*` variables (light, dark, `prefers-color-scheme`, `[data-theme]`) shipped from `packages/design-system`, values identical to `prototypes/ui-redesign/tokens.css`; Uno exposes them as colours (`bg-canvas`, `text-slate`, `bg-tag-blue-bg`…) with the `color-mix()` alpha trick (verified with a real `nuxt build` grep, per the package AGENTS.md). — `src/tokens/fluffmind.css` (+ `tokens.test.mjs`); `nuxi generate` output has `.bg-scrim\/40{background-color:color-mix(in srgb,var(--md-scrim) 40%,transparent)}`.
- [x] MD3 role names (`primary`, `surface-container-low`, `outline`…) point at the new variables (mapping table in the brief); `generateMd3Tokens` is no longer used at runtime. — `--md-*` aliases in the tokens file; the generator is no longer exported or loaded (UI-10 deletes it).
- [x] Inter Variable self-hosted (`@fontsource-variable/inter`, Latin subset); the Google Fonts link in `nuxt.config.ts` removed (works offline in the binary). — `apps/web/app/assets/css/fonts.css` (one 48 KB woff2).
- [x] **Token lint rule** (stylelint or an ESLint plugin, wired into `pnpm lint` and CI) fails on raw hex/`rgb()`/`hsl()` colours and raw `px` spacing in `apps/web` and `packages/editor-blocks` (`.vue` styles and Uno arbitrary values such as `bg-[#…]`, `p-[13px]`), everywhere except the tokens file; a test fixture proves it fails on a raw colour and passes on a token. This is the enforcement agents can't skip. — ESLint rule `fluffmind/no-raw-tokens` (`packages/design-system/eslint/`, fixtures in `no-raw-tokens.test.mjs`).
- [x] **i18n set up** (`@nuxtjs/i18n` / `vue-i18n`): English default, French shipped; EN and FR message files with one key per string; every string of the screens UI-1 restyles moved to them (string extraction); a lint rule (`@intlify/eslint-plugin-vue-i18n` `no-raw-text` or equivalent) fails on hard-coded text in templates; a missing FR key falls back to EN and is reported by a check. The locale switch itself is in UI-9 (Appearance). — `vue-i18n` (no `@nuxtjs/i18n`, ADR-022), `apps/web/i18n/{en,fr}.json` (521 keys), FR lazy-loaded; `no-raw-text`, `no-missing-keys`, `no-missing-keys-in-other-locales` (checked: a key missing in `fr.json` fails `pnpm lint`). `packages/editor-blocks` strings: deferred to [[ui-redesign-editor-strings-i18n]]. A minimal Language switch exists for `found.i18n` (owner option A); UI-9 owns it.
- [x] Lucide icons via UnoCSS `preset-icons` (PRD-044 decision 6); `md3-body-sm` (35 uses, undefined today) defined or replaced; shortcuts radii follow the brief (no `rounded-full` nav rows). — Unicode glyphs and emoji replaced by `i-lucide-*`; buttons `md`, icon buttons and nav rows `sm`, cards `lg`.
- [x] Theme setting System / Light / Dark keeps the no-flash inline script. — `/settings/appearance` (theme radios) + sidebar Light/Dark toggle; System = no `data-theme`, CSS `prefers-color-scheme` decides on the first frame (`found.theme-tokens`).
- [x] ADR-022 written: static Notion-derived tokens replace the MD3 seed generator (supersedes the visual part of ADR-005's context, not its dual-entry rule).
- [x] A11y: contrast of every text/background pair in the brief re-checked with a tool in both themes; `prefers-reduced-motion` sets transitions to 0. — `src/tokens/contrast.test.mjs` (WCAG formula, 29 pairs × 2 themes, all pass); reduced motion zeroes `--fm-duration` and every transition/animation.
- [x] `cda-design-loop` at 375/768/1440 on `/`, a note, `/graph`, settings (before/after screenshots in the PR): PASS or PASS_WITH_NITS. — PASS_WITH_NITS (light and dark, 24 screenshots); nits owned by later cards: graph edges in `primary` instead of `hairline` (UI-6), header/sidebar layout (UI-3).
- [x] SPA gzip size within +10% of the R4a build (measured, written here; the FR messages are lazy-loaded so they do not count against it). — JS + CSS + HTML gzip: R4a (`origin/main` c4c63f9) 1 325 163 B → UI-1 1 355 406 B (**+2.3 %**); with the new Inter woff2 (48 256 B) +5.9 %; FR chunk 7 877 B gzip, lazy, not counted.
- [x] **Parity app target wired** (first UI card, so it lands here; R4a is merged):
  - [x] Test vault: a script writes `prototypes/ui-redesign/data.js` out as Markdown files (one vault folder per prototype vault: Handbook, neomind, Archive) plus the `fluffmind.toml` that declares them (Archive read-only for the team shape); its output is what the `app` target serves. — `e2e/parity/test-vault.mjs` (`pnpm run parity:vault`). Archive read-only is a team `read` grant (R5a API), not a `fluffmind.toml` field: set by the team-shape instance, deferred to [[ui-redesign-parity-team-instance]].
  - [x] `parity-ui` CI steps before "Parity UI": SPA build (`pnpm --filter @fluffmind/web run generate`), `cargo build --locked -p fluffmind-server`, `fluffmind serve` on the test vault in the background with a readiness wait, `PARITY_APP_URL` (and `PARITY_APP_MODE` / `PARITY_APP_LOCK` per instance) written to `$GITHUB_ENV`; Rust toolchain + Cargo cache as in the `parity` job.
  - [x] The "app target not wired yet" notice in `parity-ui` removed. — Also: a not-done screen the app does not have yet is reported, not failed (`screens.spec.ts`).
- [x] **Parity tests**: this card's items in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-1-tokens`); each ticked epic checklist line names its passing test id. — `found.theme-tokens`, `found.system-theme`, `found.icons`, `found.font`, `found.i18n` pass on `app` and `prototype`.
- [x] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise. — [[ui-redesign-editor-strings-i18n]], [[ui-redesign-parity-team-instance]].

## Owner decision (2026-12-07, option A)

The five UI-1 parity tests need three surfaces of later cards: the `/v/<vault>/n/<note>` route and the sidebar theme toggle (UI-3), and Settings → Appearance with a Language setting (UI-9). UI-1 ships thin versions of them (old `/notes/…` URLs redirect); [[ui-redesign-3-app-shell|UI-3]] and [[ui-redesign-9-settings-team|UI-9]] restyle and own them (noted in both cards).
