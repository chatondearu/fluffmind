---
title: "feat(web): `[[` autocomplete in the Markdown source view"
status: backlog
priority: P2
updated: 2026-12-12
blocked_by: [markdown-source-view]
---

Deferred by the owner (decision 9a, 2026-12-12): [[markdown-source-view]] ships `⌘F` only. Linked
from [[epic-ui-redesign]] § Deferred work. Decision record:
[[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]] (an extension is its own card).

## Goal

Typing `[[` in the source view offers the vault's notes (then attachments), as the Blocks editor's
`[[` picker does, and writes the same link text (`attachmentLink` / the note link rules).

## Open before Ready (owner)

- Reuse the palette's link mode (`usePalette().open('link')`, as Blocks) or CodeMirror's inline
  `@codemirror/autocomplete` list? The first keeps one picker; the second keeps focus in the text.
- Size, bundle cost of `@codemirror/autocomplete` against ADR-030 § 4.
