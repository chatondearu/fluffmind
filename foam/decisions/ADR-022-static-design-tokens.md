# ADR-022 — Static Notion-derived tokens replace the MD3 seed generator

- **Status**: accepted
- **Date**: 2026-12-07
- **Tags**: #design-system #ui #i18n

## Context

The UI ran on a Material Design 3 palette generated at build time from one seed colour
(`generateMd3Tokens` over `@material/material-color-utilities`, checked in as `md3.css`), with
Roboto Flex from Google Fonts. PRD-044 (decision 2) moves the UI to the root `DESIGN.md`: a
Notion-derived brief with hand-picked light and dark values, each contrast-checked, and a set of
FluffMind deviations (darker input border, darker success/warning text). A tonal generator cannot
produce those values, and a Google Fonts call breaks the offline SPA embedded in the binary
(ADR-021).

ADR-005 (two entry points: Node-safe `index.ts`, Vue `components.ts`) stays: only the visual
part of its context (MD3 seed tokens) changes here.

## Decision

- The tokens are **static CSS variables** `--fm-*` in one file,
  `packages/design-system/src/tokens/fluffmind.css` (the *tokens file*): light on `:root`, dark on
  `:root[data-theme="dark"]` and on `:root:not([data-theme="light"])` under
  `prefers-color-scheme: dark` ("System"). Values are the prototype's
  `prototypes/ui-redesign/tokens.css` (a test keeps them identical) plus the type scale and focus
  width from `DESIGN.md`.
- The Uno preset exposes the token names as colours (`bg-canvas`, `text-slate`,
  `bg-tag-blue-bg`), sizes (`text-ui`, `text-page-title`), radii and shadows, keeping the
  `color-mix()` alpha trick. The old MD3 role names (`--md-*`, `bg-surface-container-low`…) stay
  as aliases to `--fm-*` variables until UI-10, so every screen moved at once.
- `generateMd3Tokens` is no longer used or exported; UI-10 deletes it with
  `@material/material-color-utilities` and `md3.css`.
- Inter Variable is self-hosted (`@fontsource-variable/inter`, Latin subset only); icons are
  Lucide through UnoCSS `preset-icons` (build-time SVG).
- The tokens file is the **only** place raw colours and `px` live: ESLint rule
  `fluffmind/no-raw-tokens` (`packages/design-system/eslint/`) fails on raw hex/`rgb()`/`hsl()`
  and `px` in `.vue` styles, `.css` files, inline `style` and Uno arbitrary values in
  `apps/web` and `packages/editor-blocks`.
- UI strings come from vue-i18n message files (`apps/web/i18n/en.json`, `fr.json`; English
  default, French loaded on demand), enforced by `@intlify/eslint-plugin-vue-i18n`
  (`no-raw-text`, `no-missing-keys`, `no-missing-keys-in-other-locales`).

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Keep the MD3 generator with a purple seed | Cannot produce the brief's warm neutrals or its contrast deviations; one seed drives every role. |
| Generate the tokens file from `DESIGN.md` front matter | One more build step for ~80 values that change rarely; the test against the prototype file gives the same guarantee. |
| stylelint for the token rule | A second linter and two plugins for `.vue` styles; one ESLint rule reading the file text covers styles, templates and scripts. |
| `@nuxtjs/i18n` | Route prefixes and server features the SPA does not use; `vue-i18n` alone is lighter and enough. |

## Consequences

- **Positive**: one look in both themes with no flash (CSS decides before any script); works
  offline; agents cannot add one-off colours or spacing without the lint failing.
- **Negative**: `surface` means the old MD3 role (= canvas) until UI-10; the `--fm-surface` fill
  is reached through `surface-container` meanwhile.
- **Constraint**: a new value goes into `DESIGN.md` and the tokens file first; keep
  `prototypes/ui-redesign/tokens.css` and the tokens file in step until UI-10 deletes the
  prototype.

## References

- `packages/design-system/src/tokens/fluffmind.css`, `src/uno-preset.ts`, `eslint/no-raw-tokens.mjs`
- `apps/web/i18n/`, `apps/web/app/composables/useLocale.ts`
- [[../../prd/PRD-044-ui-redesign|PRD-044]] decisions 1, 2, 6 · [[ADR-005-design-system-dual-entry|ADR-005]] · [[ADR-021-rust-core-single-binary|ADR-021]]
- Card [[../board/ui-redesign-1-tokens|UI-1]]
