---
title: "feat(editor): edit a fenced code block in Blocks mode with a highlighting code editor"
status: backlog
priority: P2
updated: 2026-12-12
blocked_by: [code-block-highlighting]
---

Deferred by the owner (decision 1c, 2026-12-12): [[code-block-highlighting]] ships highlight only
(unfocused block coloured, focused block edited as plain text). Linked from [[epic-ui-redesign]]
§ Deferred work. Decision record: [[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]]
§ 1, which this card must **amend first** (today `editor-blocks` imports no CodeMirror).

## Goal

A focused code block is edited in a real code editor (CodeMirror 6, the source view's setup):
highlighting while typing, Tab indent, its own undo, with the block's keys (Enter at the end, ↑ / ↓
out, Backspace on empty, `⌘/` menu) kept.

## Open before Ready (owner)

- Seam: the app passes an editor component to `BlockEditor` (host, no import in `editor-blocks`), or
  `editor-blocks` depends on CodeMirror directly (ADR-030 amendment either way).
- Undo: the code block's own history vs the note's.
- Mobile keyboards and IME inside a block: checked on real phones before Ready.
