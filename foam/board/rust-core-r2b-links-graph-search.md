---
title: "feat(core): backlinks, graph, search and SSE events in Rust"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r2a-index-read-api]
---

Slice R2b of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

Rust serves backlinks, the graph, keyword/frontmatter search and an SSE change stream; Node proxies these reads when the core is enabled.

## Acceptance

- [x] Parity clean on backlinks, graph and search.
- [x] A save emits one SSE event within 100 ms (test).
- [x] With the core enabled, the existing UI's graph, backlinks and search work unchanged (manual check written here).

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/170
- Routes: `GET /core/v1/vaults/{vault}/graph` → `{ nodes, edges }` (as `GET /api/graph`); `GET …/search?q=&limit=` → `[{ id, title }]` (the MCP `search_notes` rules: id or title, case-insensitive, sorted by title, `limit` 1–100, default 20); the note read now has `backlinks` (sorted by title, one entry per link, like Node; no `filePath`); `GET /core/v1/events` (SSE).
- Events: one `data:` JSON per change made through the core API: `{ vault, change: "created" | "changed" | "deleted", id }`, or `{ vault, change: "tree" }` after a folder change; a rename sends `deleted` + `created`; a subscriber that falls 256 events behind gets `{ "change": "lagged", missed }`. Like Node's vault invalidate events, external edits send nothing (the watcher still refreshes the index). Bearer-gated like every route. Test `a_save_emits_one_event_within_100_ms`; over a real socket the event arrived 4 ms after the PUT. `fluffmind serve` now gives open connections 1 s after SIGTERM (an event stream never ends by itself).
- Search scope: "keyword and frontmatter search" = server search on id/title (parity with Node's MCP/agent search) plus the sidebar filter, which matches title, id and frontmatter `tags` client-side over the note list (frontmatter is in the list). No server-side frontmatter search exists in Node, so none is added here (PLAN-043 rule 5, no scope beyond parity).
- Node with `FLUFFMIND_CORE_URL`: `GET /api/graph`, backlinks in `GET /api/notes/:id`, and MCP/agent `search_notes`, `list_backlinks`, `get_graph` read from the core (`server/mcp/handlers.ts`, `server/vault/core.ts`). The note body, HTML and outgoing links still come from Node's index (no read proxy for them before R4a). Core down → 502 `Core unavailable`.
- Parity: `pnpm parity` now also diffs backlinks on every read, the graph (order-free: known difference 3) and 10 search queries, for the whole vault and `content_roots = ["projets"]`. New fixture `notes/backlinks.md` (repeated link, self-link, short name, ambiguous name). Known difference 3 ("no backlinks") is gone.
- Manual check (2026-12-07, macOS, `nuxt dev` with `AUTH_DISABLED=true`, a copy of the parity fixture, core on `:8799`): the same Nuxt routes the UI pages call, once without and once with `FLUFFMIND_CORE_URL`. `/api/graph`: 24 nodes and 23 edges, equal; backlinks equal on 24/24 notes (via core: no `filePath`, so they came from Rust); a save through Nuxt (`PUT /api/notes/notes/new-link`, written by the core) showed up at once as a graph edge and as a backlink of `projets/alpha`; with the core stopped, `/api/graph` answers 502 `Core unavailable`. The sidebar search runs in the browser over `/api/notes`, which this slice does not change. Not done: a click-through in a browser.
- Security: no new parser over note content (links come from the R2a parser, already depth/size-capped); search is a substring match on id and title; per-request work is linear in the vault's links.
- Deferred: backlinks are recomputed from all links on every read (`shortcut:` in `index.rs`; cache the map if large vaults get slow); events for external edits; per-vault event filtering (R5a, with grants).
