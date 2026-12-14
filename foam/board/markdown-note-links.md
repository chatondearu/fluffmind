---
title: "fix(web): open a markdown link to a note"
status: in-review
priority: P2
updated: 2026-12-14
blocked_by: []
---

## Goal

A relative Markdown link to a note (`[Index](index.md)`, `[Vision](../product/vision.md)`) opens
that note. A path that matches nothing creates nothing.

## Decisions

- The click uses the rewrite's `note_link` (ADR-028 § 2): relative to the linking note's folder,
  else the vault root; percent-decoded; `?` and `#` cut; a trailing `.md` dropped, case-sensitive.
  An `<angle>` destination is unwrapped first, as the parser does before `note_link`.
- `..` above the vault root matches nothing and does not fall through to a root note.
- A miss shows `notePage.linkNotFound` and creates nothing. A bare wikilink still creates a note.
- An external URL, a `/…` path, a `#…` fragment and a non-`.md` destination stay with the
  browser. An attachment keeps its media page. Embeds are untouched.

## Acceptance

- [x] Rendered and the source view open the note. The source view keeps modifier-click and
      `⌘Enter` / `Ctrl+Enter`.
- [x] Shared fixture `apps/web/app/utils/fixtures/markdown-note-links.json`, run by `cargo test`
      and vitest.
- [x] `e2e/parity/markdown-note-links.spec.ts` on the app target.
- [x] i18n EN + FR. User guide § Links and § Markdown mode.
