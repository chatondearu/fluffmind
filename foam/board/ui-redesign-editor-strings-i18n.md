---
title: "feat(editor-blocks): editor UI strings through i18n (EN + FR)"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [ui-redesign-1-tokens]
---

Deferred from [[ui-redesign-1-tokens|UI-1]] (epic [[epic-ui-redesign]] § Deferred work). Do it with, or right before, [[ui-redesign-5-note-page|UI-5]], which rewrites the slash menu and block placeholders anyway.

## Why deferred

UI-1 moved every string of `apps/web` into `apps/web/i18n/{en,fr}.json`, with `no-raw-text` enforcing it there. `packages/editor-blocks` renders its own strings (slash menu labels in `slash-commands.ts`, block placeholders, `InlineFormatToolbar`, callout/image/mermaid/code block labels, 14 files) and has no i18n: the package needs a translator injected by the app (`provide`/`inject` of a `t` function, or `vue-i18n` as a peer dependency), which is a package API decision UI-5 makes with the editor rewrite.

Shipped inside [[ui-redesign-5-note-page|UI-5]] (PR https://github.com/chatondearu/fluffmind/pull/190): the package asks for a
translator (`provideEditorTranslate`, `useEditorT`; the key shows when none is given), the web
app maps it to `editor.*` in `apps/web/i18n/{en,fr}.json`, and the root ESLint config runs
`@intlify/vue-i18n/no-raw-text` on `packages/editor-blocks/src/**/*.vue` (vue-eslint-parser).

## Acceptance

- [x] Every user-visible string of `packages/editor-blocks` comes from the app's message files (EN default, FR shipped); the package does not hard-code text.
- [x] A lint rule (the app's `no-raw-text` or equivalent) covers the package's `.vue` templates.
- [x] The note page checked in both locales (slash menu, placeholders, toolbars).
