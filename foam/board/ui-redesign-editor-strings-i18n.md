---
title: "feat(editor-blocks): editor UI strings through i18n (EN + FR)"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [ui-redesign-1-tokens]
---

Deferred from [[ui-redesign-1-tokens|UI-1]] (epic [[epic-ui-redesign]] § Deferred work). Do it with, or right before, [[ui-redesign-5-note-page|UI-5]], which rewrites the slash menu and block placeholders anyway.

## Why deferred

UI-1 moved every string of `apps/web` into `apps/web/i18n/{en,fr}.json`, with `no-raw-text` enforcing it there. `packages/editor-blocks` renders its own strings (slash menu labels in `slash-commands.ts`, block placeholders, `InlineFormatToolbar`, callout/image/mermaid/code block labels, 14 files) and has no i18n: the package needs a translator injected by the app (`provide`/`inject` of a `t` function, or `vue-i18n` as a peer dependency), which is a package API decision UI-5 makes with the editor rewrite.

## Acceptance

- [ ] Every user-visible string of `packages/editor-blocks` comes from the app's message files (EN default, FR shipped); the package does not hard-code text.
- [ ] A lint rule (the app's `no-raw-text` or equivalent) covers the package's `.vue` templates.
- [ ] The note page checked in both locales (slash menu, placeholders, toolbars).
