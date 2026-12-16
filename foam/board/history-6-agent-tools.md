---
title: "feat(agents): list_versions and restore_version tools (MCP, REST, CLI)"
status: ready
priority: P1
updated: 2026-12-17
github_issue: 375
blocked_by:
  - history-2-api-restore
---

Epic: [[epic-note-history]] · PRD [[../prd/PRD-054-note-history-and-trash|PRD-054]] (H7 b, F7c) ·
ADR [[../decisions/ADR-036-version-store|ADR-036]] § 10 · Plan
[[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-6. Size M.

## Goal

An agent can list a note's versions and restore one, with the same scopes as the other agent tools.

## Scope

- `list_versions { id, before?, limit? }` (read scope) and `restore_version { id, version,
  expectedContentHash }` (write scope) on MCP and `/api/agent/*` (`GET …/notes/{*id}/versions`,
  `POST …/notes/{*id}/versions/{version}/restore`), calling hist-2's `history.rs` functions;
  answers ≤ 1 MiB; relayed for a `<server>~<vault>` token; `agentApi` / `agent::AGENT_API` bumped.
- CLI: `fluffmind note history <id>`, `fluffmind note restore <id> <version> --expect <hash>`
  (exit codes as `note write`; restore queued in the outbox on an outage).
- `skills/fluffmind/SKILL.md`, `apps/docs/guide/agents.md`.

## Acceptance

- [ ] A read token lists, cannot restore (403); a write token restores (a new version attributed
      to the token's owner, via agent); stale hash → 409 `conflict` + `contentHash`.
- [ ] MCP and REST give the same answers; relay to a remote vault works (`tests/remote_proxy.rs`).
- [ ] CLI commands in `tests/cli.rs` (exit codes, outbox); an older server → `upgrade-server`.
- [ ] Route-table rows; fmt / clippy / test green.
