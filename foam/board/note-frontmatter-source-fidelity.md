---
title: "fix: Markdown mode shows and saves the file's frontmatter text"
status: review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]] D11, D17.
Size M. Left over from [[note-frontmatter-lossless-save]] (#272, owner decision (c), 2026-12-12).
Split on 2026-12-13 (owner, B3.3 (a)): the server patch's comment and list style is
[[note-frontmatter-patch-style]]. Release: 2.0.0-beta.7.

## Problem

Markdown mode (`NoteEditor.vue` `switchToSource`, `utils/note-source.ts` `buildNoteSourceFile`)
shows a YAML rebuilt from the parsed object (lists of scalars in flow style), not the file's text:
comments, quoting and list style vanish from the view, and unquoted dates show as ISO strings until
[[note-property-date-display]]. A save from that mode sends the parsed object
(`useNoteAutosave.ts`), which the server patches (`vault.rs` → `parser.rs` `patch_note_file`), so
untouched keys stay as written on disk; what is lost is anything typed there (a comment, a quote, a
list style). The note read has no raw frontmatter: `NoteDetail` (`index.rs`) holds the body only;
the UI route adds `contentHash` (`api.rs`).

## Decisions (owner, 2026-12-13)

- **B3.1 (a)** Markdown mode sends the frontmatter text it shows; the server checks it parses (same
  rules as the index: gray-matter / js-yaml 3, no `js` engine) and writes it as typed; a block that
  does not parse is refused with a reason the editor shows, nothing written.
- **B3.2 (a)** The raw text comes from a new field on the UI note read only (`GET /api/notes/{id}`,
  `api.rs`); `/core/v1` and parity untouched.
- **B3.3 (a)** This card is the SPA + read/save side; [[note-frontmatter-patch-style]] is the blocks
  patch side; they can run in parallel.

## Acceptance

- [ ] Markdown mode on a note with comments, quoted values, flow and block lists shows its
      frontmatter byte for byte; saving from it keeps them, and keeps an edit typed there.
- [ ] A frontmatter that does not parse is refused on save with a visible reason; the file is
      untouched; the editor keeps the text.
- [ ] Switching back to Blocks reads the saved frontmatter; the `expectedContentHash` conflict rule
      unchanged.
- [ ] Server tests for the new read field and save path; `note-source.test.ts`,
      `useNoteAutosave.test.ts`; `e2e/parity/frontmatter-save.spec.ts` extended (app target);
      `cargo test`, `pnpm lint`, `typecheck`, `test`, `pnpm run parity` green.
- [ ] Root `AGENTS.md` (the UI read field and save field) and `apps/web/AGENTS.md` updated.

## Follow-ups

- [[markdown-save-keeps-bom]]: a save from Markdown mode dropped the file's BOM (review of #302).
- [[board-markdown-source-fidelity]]: a board's Markdown mode still rebuilt the YAML (review of
  PR #302).

## Overlaps

`e2e/parity/frontmatter-save.spec.ts` with [[note-frontmatter-patch-style]] (separate tests:
rebase); `NoteEditor.vue` with [[markdown-source-wikilink-autocomplete]]; `api.rs` with
[[ui-redesign-inline-tags]] (list route, not read).
