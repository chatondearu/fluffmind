---
title: "feat(web): `[[` autocomplete in the Markdown source view"
status: in-review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Deferred by the owner (decision 9a, 2026-12-12): [[markdown-source-view]] (shipped, #279, #287)
shipped `⌘F` only. Linked from [[epic-ui-redesign]] § Deferred work. Decision record:
[[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]] · PRD
[[../../prd/PRD-044-ui-redesign|PRD-044]] decision 9. Size S. Release: 2.0.0-beta.7.

## Goal

Typing `[[` in the source view offers the vault's notes (then attachments), as the Blocks editor's
`[[` picker does, and writes the same link text.

## Today

Blocks: `[[` (`packages/editor-blocks` `LineBlock.vue`) → `requestInlinePrompt('reference')` →
`InlinePrompt.vue` → `palette.open('link', …)`; a note is written `[[<id>]]`, a file through
`attachmentLink` (`utils/attachments.ts`, passed in by `NoteEditor.vue`). `@codemirror/autocomplete`
is in the lockfile (via `@codemirror/lang-yaml`) but not a direct dependency.

## Decisions (owner, 2026-12-13)

- **B2.1 (a)** The palette's link mode, as Blocks: one picker, no new direct dependency, ADR-030 § 4
  budget untouched. Focus returns to the source view at the inserted text.
- **B2.2 (a)** The text written is the Blocks one: `[[<id>]]` for a note, `attachmentLink` for a
  file; no alias.
- **B.1 (a)** Boards' Markdown mode too.

## Acceptance

- [x] Typing `[[` opens the palette in link mode; picking a note writes `[[<id>]]` in place of the
      `[[`, picking a file writes `attachmentLink`'s text; Escape leaves `[[` as typed; the caret
      lands after the link; works in notes and boards.
- [x] Unit tests (the trigger and the insert) and `e2e/parity/source-view.spec.ts` on the `app`
      target; `pnpm lint`, `typecheck`, `test` green; the entry bundle unchanged (ADR-030 § 4).

## Overlaps

`utils/source-view/index.ts`, `SourceEditor.vue` with [[markdown-source-wikilink-click]] (run
after it); `NoteEditor.vue` with [[note-frontmatter-source-fidelity]] and
[[remote-servers-attachment-writes]] (other parts: rebase).
