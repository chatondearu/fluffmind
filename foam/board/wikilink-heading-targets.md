---
title: "fix: wikilinks with #heading or #^block resolve in the index and the app"
status: in-review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Found while planning [[epic-tree-move]] (ADR-028 § 2, orchestrator review of #230). PRD
[[../../prd/PRD-047-tree-move|PRD-047]] § 9 Q6. Size M. Release: 2.0.0-beta.7.

## Goal

`[[note#Heading]]` and `[[note#^block]]` count as links to `note` for backlinks, the graph and
search, and a click opens `note`, as in Obsidian and Foam.

## Why

- Server: `parser.rs::extract_wikilinks` (now ~685, spans in `wikilink_spans`) keeps `#Heading` in
  the target, so the index's `Resolver::resolve` (`index.rs`, used for outgoing links, backlinks and
  the graph) looks for a note named `note#Heading` and never finds it.
- SPA: `utils/shell.ts` `resolveWikilink` does not cut either, so a click on `[[b#H]]` in Rendered
  mode **creates a note named `b#H`** (`NotePane.vue` → `createNote`).
- The shared table `apps/web/app/utils/fixtures/wikilink-resolution.json` pins `index: null, spa:
  null` for `b#H` and `b#^id` (read by `shell.test.ts` and `relink.rs`). ADR-028's oracle cuts at
  `#` for the rewrite only (`relink.rs` `oracle_target`).

## Decisions (owner, 2026-12-13)

- **A3.1 (a)** The parse keeps the full target (so a later card can jump to the heading); the cut
  at the first `#` happens at resolve time, in the index's `Resolver` and in the SPA's
  `resolveWikilink`. Never cut at a bare `^`.
- **A3.2 (a)** A click opens the note at its top. Scrolling to the heading / block is a later card
  (create it in this PR, linked from the epic's § Deferred work).
- **A3.3 (a)** The index's answers diverge from the recorded Node answers; the difference is listed
  with its reason in `scripts/parity/README.md`.

## Acceptance

- [x] `[[b#H]]` and `[[b#^id]]` resolve to `b` on the server (backlinks, graph, outgoing links) and
      in the SPA (click opens `b`, no note `b#H` created); the alias and the cut part kept for display.
- [x] `wikilink-resolution.json` rows updated (both resolvers), `relink.rs` and `shell.test.ts`
      still read the one table; ADR-028's rewrite of such links unchanged (`tests/move_links.rs`).
- [x] Parity: a new fixture note with heading and block links, `node scripts/parity/run.mjs
      --update` reviewed by hand, the difference listed in `scripts/parity/README.md`.
- [x] `tests/front_door.rs`: backlinks and graph include such links; `cargo test`, `pnpm lint`,
      `typecheck`, `test`, `pnpm run parity` green.
- [x] Follow-up card for scroll-to-heading created and linked ([[wikilink-scroll-to-heading]]).

## Notes

- A click on an unresolved `[[m#H]]` creates `m` (the cut target), never `m#H`; `[[#H]]` (a
  heading of the same note) names no note and does nothing until [[wikilink-scroll-to-heading]].
- Browser check: `e2e/parity/wikilinks.spec.ts` (app target).

## Overlaps

`scripts/parity/expected.json` + README with [[note-property-date-display]] (run one, then the
other); `utils/shell.ts` with [[ui-redesign-inline-tags]] (`noteTags`, other function).
