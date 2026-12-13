---
title: "feat(web): a heading or block link scrolls to its heading or block"
status: backlog
priority: P3
updated: 2026-12-13
blocked_by: [wikilink-heading-targets]
---

Split out of [[wikilink-heading-targets]] (owner decision A3.2 (a), 2026-12-13): since that card,
a click on `[[note#Heading]]` or `[[note#^block]]` opens `note` at its top. Listed in
[[epic-tree-move]] § Deferred work.

## Goal

A click on `[[note#Heading]]` opens `note` scrolled to that heading, and `[[note#^block]]` to the
block that carries `^block`, as in Obsidian and Foam.

## Acceptance

- [ ] The note opens at the heading (matched as Obsidian does) or the `^id` block, in Rendered and
      Markdown mode; an unknown heading or block opens the note at its top.
- [ ] `[[#Heading]]` scrolls within the current note.
- [ ] e2e: a click on `[[x#H]]` lands on `H` (`e2e/parity`, app target).
