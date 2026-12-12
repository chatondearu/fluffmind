---
title: "feat(editor): fenced code blocks in Blocks mode are highlighted like the source view"
status: in-review
priority: P2
updated: 2026-12-12
blocked_by: [markdown-source-view]
---

Fast lane (owner addition, 2026-12-12): no PRD, this card is the brief. Decision record:
[[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]] § 1 (optional extension: code blocks
in `editor-blocks`). Design: `DESIGN.md` `code-block` and the `syntax` roles. Linked from
[[epic-ui-redesign]] § Deferred work. Size M (about 1 day with tests).

After [[markdown-source-view]]: it reuses that card's pinned `@codemirror/*` / `@lezer/*` set,
`utils/source-view/` (fence languages, `syntax` theme) and its ESLint import guard.

## Goal

A fenced (multi-line) code block in Blocks mode, when not focused, shows its text highlighted with
the same highlighter and colours as the Markdown source view, with line numbers from 2 lines up at
≥ 768px. Editing a code block works exactly as today.

## Decisions (owner, 2026-12-12)

- Addition: use the source view's code-editor style for fenced (multi-line, not inline) code blocks
  in Blocks mode.
- **1c** highlight only, now: the unfocused code block is rendered with the same CodeMirror
  highlighter (lazy chunk); the focused block is edited in today's editing surface without
  highlighting; `editor-blocks` core unchanged. A real per-block CodeMirror editor is a later card:
  [[code-block-editor]] (backlog).
- **2b** line numbers in code blocks from 2 lines up, hidden under 768px.
- **Chunk (owner, 2026-12-12, option 1):** `language-data` imports `@codemirror/language`, which
  imports `@codemirror/view`, so the build puts view, state, language and language-data in one
  chunk shared with the source view (96.9 KB gzip). Accepted on Blocks pages **with a fence only**;
  the check is narrowed to "no fence → no CodeMirror / Lezer chunk; a fence → no source-view
  (search panel) chunk". The highlighter's own chunk is 578 bytes, plus the fence language's chunk.

## Scope

- *Technical choice (planner):* `editor-blocks` imports no CodeMirror (ADR-030 § 1). `BlockEditor`
  takes an optional host, `highlight?: (code: string, lang: string | null) =>
  Promise<HighlightToken[][] | null>` (one array per line, each token `{ text, role }` where `role`
  is a `syntax` role name or empty), exported as a type from `packages/editor-blocks/src/index.ts`
  like `EditorFiles`. `null` = not highlighted (unknown language, failure).
- `packages/editor-blocks/src/components/blocks/CodeBlock.vue`: when not focused and a host is
  given, ask it (on mount and on text / `lang` change, latest answer wins) and render the lines as
  DOM text nodes in spans (`textContent`, never `innerHTML`), with the gutter when 2+ lines and the
  viewport ≥ 768px; focused, the current `EditableSurface` as is. Without a host or an answer it
  renders as today. The block's text, `lang`, parsing (`mdast-to-blocks.ts`) and serialising
  (`blocks-to-markdown.ts`) are untouched.
- `apps/web/app/utils/source-view/highlight.ts`: the host, built on `@lezer/highlight`
  (`highlightCode` + a tag → `syntax` role map shared with the source view's theme) and
  `@codemirror/language-data` (each language its own lazy chunk); loaded by dynamic `import()` the
  first time a code block asks, never `@codemirror/view`. `NoteEditor.vue` passes it to
  `BlockEditor`.
- Theme: the role names map to the `DESIGN.md` `syntax` tokens (`--fm-*` variables, CSS in the
  app or the block's scoped styles reading variables only; token lint).
- Mermaid blocks, inline code and the source view are not touched.
- Budget: the markdown-source-view card checks that a Blocks page loads no CodeMirror chunk; this
  card narrows that check to "a Blocks page with no fenced code block loads none; one with a fence
  loads the highlighter chunk and its language only, no `@codemirror/view`". Measure the highlighter
  chunk (gzip) and write it in the PR; it counts within ADR-030 § 4.
- Docs: `apps/web/AGENTS.md` § Note page (the `highlight` host), the editor-blocks README or
  `AGENTS.md` if it lists `BlockEditor` props.

## Out of scope

- Editing with highlighting, a CodeMirror editor in the block ([[code-block-editor]]).
- A language picker, a copy button, a language label (not decided; ask before adding).
- Board cards, the source view itself ([[markdown-source-view]]).

## Acceptance

- [ ] A note with a ```` ```ts ```` fence of 3 lines: in Blocks mode, unfocused, the code is
      coloured as in the source view, with line numbers 1–3 at 768 / 1440 and none at 375.
- [ ] A 1-line fence: coloured, no line numbers. A fence with no or an unknown language: plain text,
      no error.
- [ ] Click into the block: today's plain editing, same text position; type, leave: the new text is
      highlighted; the saved file is byte-identical to today's output for the same edit.
- [ ] Selecting and copying the unfocused block copies the code without line numbers.
- [ ] A Blocks page without a fence requests no CodeMirror / Lezer chunk; with a fence, no
      source-view chunk (the shared one with `@codemirror/view` is accepted: § Decisions, Chunk).
- [ ] `editor-blocks` has no `@codemirror/*` / `@lezer/*` import: the `no-restricted-imports` rule
      of the root `eslint.config.mjs` (files `packages/**/*.ts`, `packages/editor-blocks/src/**/*.vue`,
      added by [[markdown-source-view]]) passes in `pnpm lint`.
- [ ] `cda-design-loop` at 375 / 768 / 1440, light and dark (see § Visual review); `pnpm lint`,
      `typecheck`, `test`, the SPA build green; parity suite green on `app`.

## Tests to add

- Vitest (`packages/editor-blocks`): `CodeBlock` with a fake host renders the tokens as text (an
  `<img onerror>` in the code stays text), shows the gutter only for 2+ lines, falls back to plain
  text on `null` and without a host, ignores a stale answer after a text change.
- Vitest (`apps/web`): `utils/source-view/highlight.ts` on a TS and a YAML sample (roles per token,
  lines joined = the input), unknown language → `null`.
- Playwright, app-only (`e2e/parity/source-view.spec.ts` or a sibling): a note with a `ts` fence
  shows highlighted spans and 3 line numbers at 1440, none at 375; focus shows plain text; a page
  without a fence requests no CodeMirror chunk.

## UI rules

`DESIGN.md` `code-block` and `syntax`; tokens only (lint); every new string through i18n (EN, FR);
keyboard behaviour of the block unchanged; no axe-core serious / critical issue in both themes.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR. Known gap on
the NixOS dev host: [[playwright-nixos-host]].
