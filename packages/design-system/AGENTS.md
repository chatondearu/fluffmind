# Agent instructions — packages/design-system

See the root `AGENTS.md` and the root `DESIGN.md` (the design system this package
implements) first. This file covers this package specifically.

## Two entry points, on purpose — do not merge them

- `src/index.ts` — Node-safe only (tokens, Uno preset). Loaded by consuming apps'
  `uno.config.ts` via `unconfig`/`jiti`, which runs in a plain Node context that
  **cannot parse `.vue` files**.
- `src/components.ts` — the Vue component exports (`FluffmindButton`,
  `FluffmindTooltip`, ...).

Re-exporting a `.vue` component from `index.ts` breaks `nuxt build` in any consumer
(jiti tries to load the whole barrel and fails on the `.vue` import) — verified by
reproducing and fixing exactly this. If you add a new Vue component, export it from
`components.ts`, never from `index.ts`.

## Tokens (`src/tokens/`, ADR-022)

- `fluffmind.css` — **the tokens file**: the `--fm-*` variables of the root `DESIGN.md`
  (light on `:root`, dark on `[data-theme="dark"]` and under `prefers-color-scheme: dark`
  for "System"), the type scale, and the old `--md-*` role names aliased to `--fm-*`
  (removed in UI-10). Hand-written; `tokens.test.mjs` keeps its values identical to
  `prototypes/ui-redesign/tokens.css` and the System block equal to the dark one. It is
  the only file where raw colours and `px` may appear.
- `fluffmind.ts` — the token *names* the Uno preset exposes (`FM_COLOR_TOKENS`,
  `MD3_ALIAS_ROLES`, `unoColors()`). Add a colour here and in the CSS file together.
- `md3.ts`, `css.ts`, `md3.css`, `scripts/generate-tokens-css.ts` — the former MD3 seed
  generator, no longer exported or loaded; UI-10 deletes them with
  `@material/material-color-utilities`.

## Uno preset (`src/uno-preset.ts`)

Color values are
`color-mix(in srgb, var(--fm-<name>) calc(%alpha * 100%), transparent)` —
**not** a bare `var(...)`. Verified empirically: with a bare CSS-var color,
UnoCSS's built-in color parser doesn't recognize it as parseable, so `/50`-style
opacity modifiers are silently dropped (`bg-primary/50` produced plain
`background-color:var(--md-primary)`, no alpha at all). Uno's `%alpha` placeholder
fixes the substitution, but it resolves to a 0–1 fraction, and `color-mix()` requires
a `<percentage>` — hence the `calc(%alpha * 100%)` wrapper. If you touch this file,
re-verify with an actual build (`nuxt generate` + grep the output CSS for
`color-mix`), not just a read-through — this exact bug looked fine on paper.

A `postprocess` hook unwraps the full-opacity form (`bg-primary`, no `/N`) back to the
bare `var(--…)`: browsers compute any `color-mix()` as `color(srgb …)`, so without it a
button's computed colour is not the token's `rgb(…)` the parity suite compares
(`uno-preset.test.mjs`). Consequence: `bg-opacity-*`-style utilities do nothing; use `/N`.

On a shared name the MD3 alias wins until UI-10: `bg-surface` is the canvas, the
`--fm-surface` fill is `bg-surface-container`. `md3-*` shortcuts keep their names until
UI-10 but follow `DESIGN.md` (radii, type scale, no pill nav rows); `md3-body-sm` exists.

`fluffmindPreset()` has no `bg-`/`text-`/`border-` rules of its own. Consuming apps
must combine it with a base preset (e.g. `presetWind3()`) in their `uno.config.ts`, or
nothing generates at all (verified: even unrelated built-in classes like `bg-red-500`
produced no CSS without a base preset). Icons come from `presetIcons()` in the app's
config (`i-lucide-<name>`, needs `@iconify-json/lucide` in the app); components here may
use those classes.

## Components (`src/components.ts`, UI-2)

The one set every screen and `packages/editor-blocks` use; `/dev/components` (apps/web,
`nuxi dev` only) shows each in its states.

- `Button` (`primary` / `secondary` / `ghost` / `danger` / `danger-fill`, `as-child` to
  style a link: never put a button inside a link), `IconButton` (`label` required, shown
  as the tooltip).
- `TextField`, `TextArea`, `Select` take `label` / `help` / `error` (via `Field`:
  `aria-describedby`, `aria-invalid`); `Checkbox` and `RadioGroup` (native radios) too.
- `ContextMenu` (Reka ContextMenu: right-click, long press `press-delay` 500 ms on touch, the
  same `MenuItem` / `MenuSeparator` rows; `close-auto-focus` for the caller's focus).
- `Menu` + `MenuItem` / `MenuLabel` / `MenuSeparator` (Reka DropdownMenu, not modal,
  first item focused on open, flips above when there is no room). `SegmentedControl`
  (`aria-pressed`), `Tabs` (ARIA tabs, one slot per tab value).
- `Dialog` (its body is a form: a `type="submit"` button in `#actions` + `@submit`, so
  Enter submits; focus returns to the opener, or to the menu trigger when opened from a
  menu item) and `ConfirmDialog` (`danger`, optional `confirm-value` type-to-confirm).
- `Toaster` (mounted once in `app.vue`) + `useToast()` (`show`, `copy`), `SecretBox`.

`components.ts` and the `.vue` files are type-checked by `apps/web` too, so their value
imports of `.ts` files are extensionless (`../toast`; `import type` may keep `.ts`).
Components hold no strings of their own: labels (Close, Cancel, Copied…) come in as
props from the app's i18n. Give each property one value per element (variants own their
border colour and radius): two Uno utilities for one property resolve by stylesheet
order, not class order.

## Token lint rule (`eslint/no-raw-tokens.mjs`)

ESLint plugin `fluffmind`, rule `no-raw-tokens`: raw hex/`rgb()`/`hsl()` and `px` in
`.vue` `<style>`, inline and bound (`:style`) styles, `.css` files (via `rawParser`) and
Uno arbitrary values (`bg-[#fff]`, `p-[13px]`) fail, and so do raw colours in scripts
(`.ts`, `<script>`). Wired into `apps/web/eslint.config.mjs` and, for
`packages/editor-blocks` and this package's `src/` (not `src/tokens/`), the root
`eslint.config.mjs`. Fixtures: `eslint/no-raw-tokens.test.mjs` (`pnpm test` here). Don't
silence it: add a token.

## Running scripts standalone

`scripts/` and the tests run via plain `node` (`--experimental-strip-types` for `.ts`),
not a bundler — imports between files in this package use **explicit `.ts`
extensions** (`./fluffmind.ts`), unlike `apps/web` (see root `AGENTS.md` for why this
differs by context).
