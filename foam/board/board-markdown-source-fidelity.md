---
title: "fix(web): a board's Markdown mode shows and saves its YAML as written"
status: review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]] D17.
Size S. Gap found in the review of PR #302 ([[note-frontmatter-source-fidelity]]), maintainer
request 2026-12-13. Release: 2.0.0-beta.7.

## Goal

A board's Markdown mode (`NoteBoard.vue` `showMarkdown`) shows the file's frontmatter byte for byte
and saves the text it shows, as a note's does since #302; the guide says boards have the same
Markdown mode (`apps/docs/guide/getting-started.md` § Markdown mode).

## Decisions

The note's, taken by the owner on 2026-12-13 (card [[note-frontmatter-source-fidelity]]): B3.1 (a)
the server checks the typed frontmatter parses (index rules and limits) and writes it as typed, else
`400 bad-frontmatter`, nothing written, the editor text kept; B3.2 (a) raw `frontmatterText` on the
UI read only, `/core/v1` and parity untouched. A board saves through the same `PUT /api/notes/{id}`:
no server change.

## Acceptance

- [x] Markdown mode on a board with a commented / flow-style frontmatter shows it unchanged; an edit
      typed there is saved and the rest kept byte for byte.
- [x] A frontmatter the binary does not read is refused with a visible reason, the file untouched,
      the text kept; fixed, it saves again.
- [x] The board body (columns and cards) saves as before; `useBoardAutosave`, the remote relay and
      the 409 rule unchanged; a server without `frontmatterText` keeps the properties path.
- [x] `useBoardAutosave.test.ts`; `e2e/parity/frontmatter-save.spec.ts` (app target); lint,
      typecheck, test green.
- [x] `apps/web/AGENTS.md` § Boards and the guide line accurate.
