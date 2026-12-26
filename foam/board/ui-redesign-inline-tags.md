---
title: "feat(web): inline #tags from the note body in tag lists, the tag view and the graph"
status: done
priority: P2
updated: 2026-12-26
blocked_by: []
---

Deferred from [[ui-redesign-6-graph|UI-6]] (epic [[epic-ui-redesign]] § Deferred work). PRD
[[../prd/PRD-044-ui-redesign|PRD-044]] decision 9. Size M. Release: 2.0.0-beta.7.

## Why deferred

The prototype's tags (`app.js` `tagsOf`) are the frontmatter `tags` plus every `#tag` written in the
body. The app reads frontmatter tags only (`utils/shell.ts` `noteTags`, `vaultTags`): the notes list
(`GET /api/notes`) has no body, and the core extracts no body tags (`index.rs` `NoteSummary` is
`{ id, title, frontmatter }`). So the graph's Tag filter lists 9 tags of the Handbook test vault
where the prototype lists 12 (`#home`, `#ui`, `#team`, `#security` come from bodies), and the same
holds for the sidebar Tags, the palette's tag mode, the tag view (`pages/v/[vault]/tag/[tag].vue`)
and the rail colour (`NoteRail.vue`).

Three `#tag` rules exist today: the prototype's (`(^|\s)#([\w-]+)`), the editor chips'
(`packages/editor-blocks/src/inline-dom.ts`, `[\p{L}\p{N}_/-]+`) and the source view's
(`utils/source-view/matchers.ts`, a letter required).

## Decisions (owner, 2026-12-13)

- **D1.1 (a)** The editor chip rule (`#` then `[\p{L}\p{N}_/-]+`, after start of line or a space),
  outside fenced and inline code, links, URLs and headings.
- **D1.2 (a)** A `tags` field on the UI `GET /api/notes` only (`api.rs`); `NoteSummary`, `/core/v1`
  and `pnpm run parity` untouched. The parser collects them in the body scan (`parser.rs`
  `scan_markdown`, which already skips code).
- **D1.3 (a)** Not for MCP, agent tools or search.
- **D1.4 (a)** Case kept as written; exact duplicates dropped; frontmatter tags first, then body
  tags in reading order.

## Acceptance

- [x] The UI notes list gives each note's body tags (unit tests in `parser.rs`: code fence, inline
      code, heading, URL `x#y`, link text, nested `a/b`, digits-only, Unicode).
- [x] `noteTags` merges them (frontmatter first), so the sidebar, palette, tag view, rail and graph
      (Tag filter, colour by tag) show the prototype's 12 Handbook tags; `shell.test.ts` for the merge
      (`graph.filters` now checks the 12 options on both targets).
- [x] `pnpm run parity` clean; `e2e/parity` items `shell.tags`, `palette.tag-view`, screen `tag`
      and the graph Tag filter pass on the `app` target; `cargo test`, `pnpm lint`, `typecheck`,
      `test` green.
- [x] `cda-design-loop` run. (2026-12-26: PASS_WITH_NITS; tag chips are 22px high at 375.)
- [x] Review 2026-12-13 (decisions 1a, 2a): the server, the editor chips and the source view give
      the same tags on one table (`utils/fixtures/inline-tags.json`); no chip or colour for a `#`
      in a heading or link text.

## Overlaps

`parser.rs` with [[note-property-date-display]] and [[note-frontmatter-patch-style]] (other
functions: rebase); `utils/shell.ts` with [[wikilink-heading-targets]] (`resolveWikilink`);
`api.rs` with [[note-frontmatter-source-fidelity]] (read route).
