---
title: "test(e2e): a note save keeps its frontmatter text (guard; the server already does it)"
status: done
priority: P2
updated: 2026-12-12
blocked_by: []
github_issue: 272
---

Epic: [[epic-templates]] · PRD [[../../prd/PRD-049-templates|PRD-049]] § 6 ("the note's own
frontmatter text stays as written"), D10, D11. Closed by owner decision (c), 2026-12-12.

## What was found

The card's premise (every save rebuilds the YAML) was wrong for blocks-mode saves: the binary's
`parser.rs` `patch_note_file` (commit 796db78, card `lossless-blocks-save`) keeps an unchanged
frontmatter block as written and rewrites only the lines of the top-level keys that changed (an
added key is appended, a removed key's lines go). Unit tests: `parser.rs`
`a_save_keeps_the_frontmatter_as_written` (comments, quoting, block scalars, flow lists, anchors,
CRLF, BOM).

Gaps left, moved to [[note-frontmatter-source-fidelity]]: Markdown mode shows a rebuilt YAML (not
the file's text), and a changed key loses its inline comment and its flow/block list style
(`patch_yaml_block` renders the value with `yaml_node`, block lists).

## Deliverable

The guard test `e2e/parity/frontmatter-save.spec.ts` (app target with `PARITY_APP_BIN`, CI job
`parity-ui`): a note with a YAML comment, an inline comment, a quoted string and a block list,
edited in blocks mode:

- [x] a body edit leaves the YAML block byte-identical;
- [x] changing `status` in the properties changes only that line;
- [x] adding a property appends it, the rest unchanged; removing one drops only its lines.

[[templates-3-slash-insert]] is no longer blocked by this card: its "rest of the frontmatter stays
as written" holds through the server patch for added and replaced keys.
