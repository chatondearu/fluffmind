---
title: "feat(web): Markdown mode is a code-editor source view (CodeMirror 6, notes and boards)"
status: done
priority: P2
updated: 2026-12-13
blocked_by: []
---

Shipped: PR #279 (merged 2026-12-12), follow-up PR #287. Board status reconciled on 2026-12-13.

Fast lane (owner request and decisions 1a–9a, 2026-12-12, on the prototype of draft PR #270,
`prototypes/markdown-source-view/`): no PRD, this card is the brief. Decision record:
[[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]]. Design: `DESIGN.md` `syntax` roles
and the `source-view` component. Linked from [[epic-ui-redesign]] § Deferred work. Size M–L (about
2 days with tests).

Not blocked by [[note-frontmatter-lossless-save]]: that card changes how `NoteEditor.vue` parses and
rebuilds the frontmatter (load, `switchToBlocks`, the save), this one only replaces the element that
edits `sourceText`. Both touch `NoteEditor.vue`; whichever lands second rebases (no shared logic).

## Goal

The Markdown mode of a note and of a board shows the whole file in a code editor that fills the
pane: Markdown highlighting (headings, emphasis, links, `[[wikilinks]]`, `![[embeds]]`, YAML
frontmatter, fences with their language, lists, quotes, callouts, tags), line numbers, current line,
monospace, soft wrap, frontmatter folding and `⌘F` search; still editable, saved as today.

## Decisions (owner, 2026-12-12)

1a CodeMirror 6, lazy-loaded only when a Markdown view opens, with an ADR (ADR-030) · 2a line
numbers hidden under 768px · 3a soft wrap always · 4a the view takes the whole pane, not the note
width setting · 5b frontmatter foldable, open by default · 6a `syntax-*` roles in `DESIGN.md` mapped
to existing tokens, reviewed in light and dark · 7a no line numbers in Blocks mode, except fenced code blocks (2b, [[code-block-highlighting]]) · 8a board notes'
Markdown mode uses the same component · 9a only `⌘F` search at first (`[[` autocomplete:
[[markdown-source-wikilink-autocomplete]]; `⌘`-click: [[markdown-source-wikilink-click]]).

## Scope

- `apps/web/app/components/shell/SourceEditor.vue`: props `modelValue` (string), `readonly`,
  `label` (accessible name); emits `update:modelValue` on every change. It mounts today's textarea
  (`.md-source`, same text), then swaps in CodeMirror once the dynamic `import()` of
  `utils/source-view/` resolves; a failed import keeps the textarea (ADR-030 § 2). An external
  change of `modelValue` (a reload after a `note-write` event) replaces the document without
  echoing an update.
- `apps/web/app/utils/source-view/`: the CodeMirror setup (`@codemirror/view`, `state`,
  `language`, `lang-markdown` with GFM, `lang-yaml` for the frontmatter, `language-data` for
  fences, `search`, `commands`), wikilink / embed / callout / tag decorations as in the
  prototype's option A, the frontmatter fold, and the theme from `DESIGN.md` `syntax` (CSS
  variables only). Exact versions in `apps/web/package.json` (ADR-030 § 3).
- `NoteEditor.vue` and `NoteBoard.vue`: the Markdown-mode `<textarea>` becomes `SourceEditor`
  (same `v-model` on `sourceText` / `source`, same `readonly`, same label key
  `shell.markdownSource`); the path caption and errors stay. The view fills the pane (wide page
  container in Markdown mode, ADR-030 § 6). Remove the `.md-source` rules no longer used.
- Keys: `⌘⇧M` / `Ctrl+Shift+M` still toggles the mode with focus inside the editor (CodeMirror must
  not take it); `⌘F` / `Ctrl+F` opens the editor's search when focus is inside it (the browser's
  find otherwise); `⌘K` still opens the palette; Tab indents only if it does not trap focus (follow
  `note.editing-keys`: Esc then Tab leaves the editor, CodeMirror's `indentWithTab` contract).
- Saves: edits reach the existing autosaves (`useNoteAutosave`, `useBoardAutosave`) through
  `v-model`; the window-close flush, `flushVault` before a move, `leaveRightPane`, RS6's remote
  retry and the board's "YAML does not parse" guard behave as today.
- Mobile (< 768px): no gutter, the search panel at the bottom (`DESIGN.md` § Mobile), the fold
  marker reachable (44px); IME and the on-screen keyboard checked on a real iPhone and Android phone
  at the owner's demo (the worker lists it if it has no device).
- Lint (ADR-030 § 1): `no-restricted-imports` with patterns `@codemirror/*` and `@lezer/*` in
  **both** ESLint configs. Root `eslint.config.mjs` (it lints `packages/*`, ignores `apps/**`): a
  block for files `packages/**/*.ts` and `packages/editor-blocks/src/**/*.vue`, so
  `packages/editor-blocks` can never import them. `apps/web/eslint.config.mjs`: a block for
  `app/**/*.{ts,vue}` with `ignores` `app/components/shell/SourceEditor.vue` and
  `app/utils/source-view/**`.
- Contrast: add the `syntax` pairs (each role on `canvas` and on `surface`, both themes) to
  `packages/design-system/src/tokens/contrast.test.mjs`.
- i18n EN / FR: fold / unfold names, search panel labels (CodeMirror's `phrases` facet fed from the
  app's messages), any new string.
- Bundle: measure the lazy chunk(s) at the first Markdown open (fence languages excluded) and the
  entry bundle delta; write both in the PR (budget ≤ 150 KB gzip and ≤ 2 KB gzip, ADR-030 § 4).
- Docs: `apps/web/AGENTS.md` § Note page and § Boards (the source view replaces "the whole file in a
  textarea"); a line in the user guide where Markdown mode is described, if any.

## Out of scope

- `[[` autocomplete and `⌘`-click in the source ([[markdown-source-wikilink-autocomplete]],
  [[markdown-source-wikilink-click]]).
- Anything in `packages/editor-blocks` or Rendered / Blocks mode (no line numbers there, 7a; fenced
  code blocks are [[code-block-highlighting]], 2b).
- The board's card-edit textareas in `NoteBoard.vue` (they are not Markdown mode).
- A wrap toggle, a line-numbers setting, vim keys, other extensions (ADR-030: each its own card).
- The frontmatter's lossless save ([[note-frontmatter-lossless-save]]).

## Acceptance

- [ ] A note in Markdown mode: highlighted headings, emphasis, links, wikilinks, embeds, tags,
      callouts, lists, quotes, YAML frontmatter, and a ```` ```ts ```` fence highlighted as TypeScript.
- [ ] Line numbers and current line at 768 / 1440; none at 375; soft wrap, no horizontal scroll; the
      view fills the pane whatever the note width setting.
- [ ] The frontmatter folds and unfolds by mouse and keyboard; open on every load.
- [ ] `⌘F` finds text in the source; Esc closes the panel and returns focus to the text.
- [ ] Edits save (reload shows them); `⌘⇧M` from inside the editor switches to Rendered with the
      edit kept; a read-only vault shows the view, not editable.
- [ ] A board in Markdown mode uses the same view; a YAML error still blocks leaving as today.
- [ ] The Blocks path loads no CodeMirror chunk (network panel / Playwright request check); sizes
      within budget, written in the PR.
- [ ] An `@codemirror/view` import added to a file of `packages/editor-blocks` fails `pnpm lint`
      (root `eslint.config.mjs`), and one in any `apps/web/app` file but `SourceEditor.vue` and
      `utils/source-view/**` fails it too (`apps/web/eslint.config.mjs`); checked by hand, then
      removed.
- [ ] Existing parity tests `note.markdown-mode` and `board.toggle` stay green on `app`.
- [ ] `cda-design-loop` at 375 / 768 / 1440, light and dark (see § Visual review); `pnpm lint`,
      `typecheck`, `test`, the SPA build green.

## Tests to add

- Vitest: `utils/source-view/` pure parts: the frontmatter fold range (none, unterminated, `---`
  inside a fence), the wikilink / embed / callout / tag matchers on the prototype's sample note.
- Vitest (component): `SourceEditor` round trip: `modelValue` in → doc; a typed change → one
  `update:modelValue`; an external `modelValue` change does not emit; `readonly` blocks edits; a
  rejected import keeps the textarea.
- Playwright, app-only spec `e2e/parity/source-view.spec.ts` on the `app` target: open a note,
  `⌘⇧M`, type, reload, text kept; fold the frontmatter; `⌘F` finds a word; 375px has no gutter; a
  board's Markdown mode shows the same view; the Blocks page requested no CodeMirror chunk.

## UI rules

`DESIGN.md` `source-view` and `syntax`; tokens only (lint); every string through i18n (EN, FR);
mobile controls at the bottom; keyboard-only walk-through; no axe-core serious / critical issue in
both themes.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR. Known gap on
the NixOS dev host: [[playwright-nixos-host]].
