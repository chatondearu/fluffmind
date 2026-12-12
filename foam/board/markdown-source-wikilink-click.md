---
title: "feat(web): `⌘`-click a wikilink in the Markdown source view opens it"
status: backlog
priority: P2
updated: 2026-12-12
blocked_by: [markdown-source-view]
---

Deferred by the owner (decision 9a, 2026-12-12): [[markdown-source-view]] ships `⌘F` only. Linked
from [[epic-ui-redesign]] § Deferred work. Decision record:
[[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]] (an extension is its own card).

## Goal

`⌘`-click (`Ctrl`-click) on a `[[wikilink]]`, an embed or a relative Markdown link in the source view
opens its target as a click in Rendered mode does (`NotePane`: a note in the pane, an attachment in a
new tab, an unresolved note offers to create it); a plain click keeps placing the caret.

## Open before Ready (owner)

- Same modifiers as the tabs (`⌘`-click already means "new tab" in the shell, `Alt`-click "to the
  right")? Pick the mapping, and a keyboard equivalent (e.g. a key on the link under the caret).
