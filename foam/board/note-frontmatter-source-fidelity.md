---
title: "fix: Markdown mode shows the file's YAML, and a changed key keeps its comment and list style"
status: backlog
priority: P2
updated: 2026-12-12
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]] D11. Size
M–L. Left over from [[note-frontmatter-lossless-save]] (#272, owner decision (c), 2026-12-12).

## Problem

- Markdown mode (`NoteEditor.vue`, `utils/note-source.ts` `buildNoteSourceFile`) shows a YAML
  rebuilt from the parsed object, not the file's text: comments, quoting and list style vanish from
  the source view, and a save from that mode writes the rebuilt text.
- In blocks mode the server keeps unchanged keys as written (`parser.rs` `patch_note_file`), but a
  **changed** key is rendered anew (`patch_yaml_block` → `yaml_node`): its inline comment goes and a
  flow list (`[a, b]`) becomes a block list.

## Goal

Markdown mode shows and saves the file's real frontmatter text; a changed key keeps its inline
comment and its flow or block list style.

## Scope

- Server: `patch_yaml_block` keeps a changed key's trailing comment and the flow/block style of a
  sequence it replaces (unit tests next to `a_save_keeps_the_frontmatter_as_written`).
- SPA: Markdown mode loads the note's raw frontmatter text (the read answer or a new field; decide
  in the card) and saves it as typed.

## Acceptance

- [ ] Markdown mode on a note with comments shows them; saving from it keeps them.
- [ ] Changing a commented key keeps its comment; changing a flow list keeps it flow.
- [ ] `e2e/parity/frontmatter-save.spec.ts` extended for both; `cargo test`, `pnpm lint`,
      `typecheck`, `test` green.
