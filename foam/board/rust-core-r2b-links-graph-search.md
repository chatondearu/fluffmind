---
title: "feat(core): backlinks, graph, search and SSE events in Rust"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r2a-index-read-api]
---

Slice R2b of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]]. Ends the kill-criterion window (PLAN-043 § Avoiding a stall).

## Goal

Rust serves backlinks, the graph, keyword/frontmatter search and an SSE change stream; Node proxies these reads when the core is enabled.

## Acceptance

- [ ] Parity clean on backlinks, graph and search.
- [ ] A save emits one SSE event within 100 ms (test).
- [ ] With the core enabled, the existing UI's graph, backlinks and search work unchanged (manual check written here).
- [ ] Owner check-in: R1 → R2b shipped within about 4 weeks of R1 starting, or re-decide.
