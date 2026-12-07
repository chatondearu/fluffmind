---
title: "feat(core): MCP (HTTP + stdio) and agent REST API in Rust"
status: in-progress
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r2b-links-graph-search, rust-core-r4b-solo-lock]
---

Slice R6 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

Agents use the Rust binary: MCP over streamable HTTP (`/api/mcp`) and stdio (`fluffmind mcp --vault …`), plus the agent REST API that `packages/cli` calls, with hash-only per-vault tokens.

## Acceptance

- [ ] Same 7 tool names and schemas: `get_workspace`, `search_notes`, `read_note`, `write_note`, `list_backlinks`, `get_graph`, `create_task`.
- [ ] Handler tests ported from `apps/web/server/mcp/handlers.test.ts` pass against Rust.
- [ ] `packages/cli` test suite passes against the Rust binary.
- [ ] A `read` token cannot write; a token for vault A cannot read vault B (tests).
- [ ] Token management UI per vault.
