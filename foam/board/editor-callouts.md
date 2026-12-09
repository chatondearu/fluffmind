---
title: "feat(editor): editable callouts and rich quotes in blocks mode"
status: in-review
priority: P1
updated: 2026-12-09
---

Owner, 2026-12-09: "callouts oui". Since #218 a quote holding anything but paragraphs (an
Obsidian callout with a list, code or a nested quote) is a read-only raw block in blocks mode,
so an edit never drops content. This card makes them editable, still without loss.

## Goal

Callouts (`> [!note] Title`, foldable `+`/`-`) and quotes with rich content are edited in
blocks mode like Obsidian or Notion, and a save rewrites only what the user changed.

## Acceptance

- [x] A callout, and a quote holding more than paragraphs, is a container block (`callout`)
  whose children are blocks (paragraph, heading, list, code, table, nested quote or callout,
  raw). Callout data: type, title (Markdown, as written), fold marker (`+`, `-` or none).
  A quote of paragraphs only stays a quote line, as before.
- [x] Rendering: Obsidian types and aliases with a Lucide icon and a tag tint (unknown type →
  note style); a foldable callout opens and closes in the UI without rewriting its marker.
- [x] Editing: type picker, fold picker, title (inline Markdown shown rendered), children
  edited like top-level blocks by a nested `BlockEditor` (Enter, Backspace, slash menu, Turn
  into, ↑ ↓ in and out of the callout, Enter on an empty last line leaves it). Insert: slash
  command `callout`, or type `> [!type] Title` then Enter (or leave the line).
- [x] Lossless (#217): an unedited quote or callout is written byte for byte (lazy lines,
  `>a`, CRLF, nested `> >` and `>>`, quotes in lists, read-only); an edited child rewrites only its own
  lines with the quote prefix of its depth (`document.ts::writeQuote`); an edited header
  rewrites only the header line. Content the container cannot model stays a read-only raw
  child.
- [x] Tests: 17 new round-trip notes in the lossless corpus (41 in all: every type and alias,
  fold markers, inline-Markdown titles, nested callouts, code and lists inside, empty
  callout, lazy lines, CRLF, quote in a list, HTML and table children), edit-one-child,
  header, add/remove/move byte tests and the type/colour mapping (`callouts.test.ts`). The
  component has no mount test (the package has no SFC test setup); checked by hand in the
  browser (1440 and 375 px, light and dark): edit, title, `> [!tip]` + Enter, fold toggle.
- [x] User guide: Getting started → Callouts. CHANGELOG [Unreleased].

## Review (#222) follow-ups

- [x] "Turn into" on a callout dropped tables, code, marks and wikilink targets (it went
  through the plain text): a callout or quote with anything but paragraphs offers Delete
  only (`canConvert`, also refused in `convertBlock`); one of paragraphs keeps its Markdown.
- [x] A `>` content line at the end of a child (indented code `>     >`) was taken for the
  quote's blank padding, so an edit of that code duplicated it: only lines with no more than
  the quote's own markers are padding.
- [x] A list with a quote or callout in an item (pre-existing: an edit of the list moved the
  quote after the list, before nested lists) is one read-only raw block, written as read.

## Deferred

- A list with a quote or callout in one of its items is read-only in blocks mode (Markdown
  mode edits it); editing it in place needs list items that hold blocks.
- A code block in a list item still moves after the list when the list is edited
  (lossless-blocks-save.md § Deferred), as before this card.
- No drag and drop between a callout and the blocks around it (each level reorders its own).
- Backspace in a callout's empty first line does nothing; delete a callout from its handle
  menu (⌘/ in the title).
- Not in the parity suite: the prototype has no callouts.
