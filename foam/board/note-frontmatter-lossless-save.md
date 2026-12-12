---
title: "fix(web): saving a note keeps its frontmatter text (comments, quoting, list style)"
status: ready
priority: P2
updated: 2026-12-12
blocked_by: []
---

Epic: [[epic-templates]] (prerequisite of [[templates-3-slash-insert]]) · PRD
[[../../prd/PRD-049-templates|PRD-049]] § 6 ("the note's own frontmatter text stays as written").
Size M. Found while preparing T3; a card of its own before T3 (PRD-049 D10, owner 2026-12-12).

## Problem

`NoteEditor.vue` keeps the frontmatter as a plain object and every save rebuilds the YAML
(`utils/note-source.ts` `buildNoteSourceFile`: `new Document(obj)`, flow lists, plain strings). A
body edit on a note whose YAML has a comment, quoted strings or block lists rewrites all of it: the
comment is gone, `'draft'` becomes `draft`, a block list becomes `[a, b]`.

## Goal

A save changes only the frontmatter keys the user (or the app) changed; the rest of the YAML text
stays byte for byte.

## Scope

- Keep the parsed YAML `Document` next to the plain object in `NoteEditor.vue` (from the load and
  from `switchToBlocks`); `buildNoteSourceFile` (or a sibling) applies the object's changes to that
  document (set changed keys, delete removed ones, append new ones) and prints it, falling back to
  today's build when there is no document (new frontmatter, JSON fences).
- Unchanged frontmatter + unchanged body: the file is unchanged (no save); unchanged frontmatter +
  body edit: the YAML block is the same bytes.
- New keys keep today's style (flow lists of scalars, plain strings).
- `ShellNoteProperties`, the title header and the Markdown mode switch go through this path.

## Acceptance

- [ ] A note with `# owner` comment, `status: 'draft'` and a block `tags:` list: edit a paragraph,
      the file's YAML block is byte-identical.
- [ ] Change `status` in the properties: only that line changes.
- [ ] Add a property: appended, the rest unchanged; delete one: only its lines go.
- [ ] `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Vitest (`note-source.test.ts`): round trip with comments, quoting, block and flow lists, an
  anchor; set / add / delete one key; a document with no frontmatter gaining one.
- Playwright (app-only spec): edit the body of a note with a commented YAML, file read from disk.
