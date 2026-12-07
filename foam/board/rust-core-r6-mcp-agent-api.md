---
title: "feat(core): MCP (HTTP + stdio) and agent REST API in Rust"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r2b-links-graph-search, rust-core-r4b-solo-lock]
---

Slice R6 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

Agents use the Rust binary: MCP over streamable HTTP (`/api/mcp`) and stdio (`fluffmind mcp --vault …`), plus the agent REST API that `packages/cli` calls, with hash-only per-vault tokens.

## Acceptance

- [x] Same 7 tool names and schemas: `get_workspace`, `search_notes`, `read_note`, `write_note`, `list_backlinks`, `get_graph`, `create_task`.
- [x] Handler tests ported from `apps/web/server/mcp/handlers.test.ts` pass against Rust.
- [x] `packages/cli` test suite passes against the Rust binary.
- [x] A `read` token cannot write; a token for vault A cannot read vault B (tests).
- [x] Token management per vault: the owner API (`/api/vaults/{vault}/agent[/tokens[/{id}]]`) and `fluffmind token create|list|revoke` on the machine. The UI moved to [[ui-redesign-9-settings-team]] (orchestrator decision 2026-12-08, as for R5a: no stopgap page while UI-1 changes the settings pages).

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/183
- `agent.rs` (tokens, gate, REST), `mcp.rs` (tools, `rmcp` 3.12 server). Tests: `tests/agent_api.rs` (the 9 Node handler tests ported, vault guards, scopes, vault isolation, revocation, rate limits, MCP over HTTP and stdio, team issuer checks, `fluffmind token`), `packages/cli/src/core.test.ts` (every CLI command over HTTP against `target/debug/fluffmind`; CI job `parity` sets `FLUFFMIND_CORE_BIN`, then it fails instead of skipping).
- Tokens: `fm_agent_<prefix>_<secret>` (192 random bits), table `agent_token` (migration steps 12–13): SHA-256 only, vault, `read`/`write`, issuer (`NULL` = the solo owner), last use, revoked flag (rows kept, as Node). ADR-010's per-vault opt-in stays: table `agent_vault`; access off → 403 even for a valid token. At most 100 active tokens per vault.
- Never broader than the issuer: in team mode each request re-reads the issuing account's role on the vault, so a disabled account or a lost grant stops its tokens (403) and a drop to `read` makes them read-only. Only owners (the gate's `/api/vaults/{vault}/…` rule) manage tokens; the core's bearer cannot issue one in team mode. A token of the other mode (solo ↔ team switch) is refused.
- Agent routes (`/api/mcp`, `/api/agent/*`) take an agent token only, in every mode, never a session or the core bearer (`server::Need::Agent`); an agent token opens no other route. `/api/mcp` is stateless with JSON answers, as Node's (`sessionIdGenerator: undefined`); stdio runs with the write scope and no token, as Node's `stdio.ts`.
- Guards: every tool calls the vault (`..`/absolute/backslash ids refused, symlinks out of the root refused, content roots, 16 MiB note cap), the parser never runs frontmatter (`---js` notes are skipped) and caps its depth; a task never drops a frontmatter it cannot read. Tool answers over 1 MiB are a tool error; the MCP body cap is the API's 16 MiB.
- Rate limits: a presented token that does not check out counts against its client (5 → 30 s lockout, doubling, as logins; a flood ceiling of 100 000 a minute); 600 requests a minute per token (429 + `Retry-After`).
- Shapes kept for the CLI: `whoami`, `search`, `read`, `backlinks` (`…/{id}/backlinks`), `graph`, `write` (`{ committed: false, pushed: false }`), `task`. The CLI also reads the core's `{ error }` message. Token rows answer Node's shape (`createdAt` etc. as ISO strings).
- Owner API (for UI-9): `GET|PATCH /api/vaults/{vault}/agent` (`{ agentEnabled, tokens }` / `{ agentEnabled }`), `POST …/agent/tokens` (`{ name, scope }` → the row plus `token`, shown once), `DELETE …/agent/tokens/{id}` (`body: {}`). Rows: `id, vault, name, scope, tokenPrefix, createdAt, lastUsedAt, revokedAt` (ISO strings, revoked rows kept).
- CLI on the machine (`agent::issue|list|revoke`): `fluffmind token create --vault <id> --scope read|write [--name]` turns access on and prints the token alone on stdout; team mode needs `--user <email>` of an active account that owns the vault (the token acts for it). `token list [--vault]` prints rows, never secrets; `token revoke <id>`. A running server sees the change at once.
- REST answers are capped at the same 1 MiB as MCP answers (422 to narrow); tool error texts at 4 KiB.
- R5c review, folded in: a pins `PUT` holds the vault lock across the check and the store, so a racing rename can no longer leave the old id behind.
- Not done: `create_task` reads then saves under two vault locks (a save of that note in between is overwritten, as on Node: `shortcut:` in `mcp.rs`); a vault removed by hand from a solo `fluffmind.toml` keeps its token rows (its requests 404).
