---
title: "feat(server): the desktop relays the agent API for a remote vault (server~vault)"
status: in-review
priority: P2
updated: 2026-12-15
blocked_by: [agents-6-cli-resolution]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 7 ·
ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 6. Size **M**.
Owner D5 (2026-12-15, former Q2 (a)): this card amends ADR-025 § 3 and § 9.
PR: [#358](https://github.com/chatondearu/fluffmind/pull/358).

## Goal

An agent on a laptop targets `<server>~<vault>`; the desktop relays its calls with the device
credential it already holds (RS1–RS6), so the user keeps one secret per server and revoking the
laptop revokes its agents.

## Scope

- Remote side: the gate accepts `Authorization: Bearer fm_device_…` on `/api/agent/*` with
  `?vault=<id>` when that vault's agent access is on (`agent_vault`), scope = the member's role
  (`read` / `write`), else 403. `server.rs::device_route` and the device rows of
  `tests/solo_lock.rs` / `tests/team_mode.rs` change; `/api/mcp` and token routes stay 403.
  Writes carry an agent tag (log, SSE `agent: true`).
- Local side: a local agent token may name a `<server>~<vault>` id of a registered remote
  (`agent::issue` checks the remote's stored vault list); `remote::proxy` relays `/api/agent/*`
  for such a token (added to `proxied_route` with the same `remote::judge` mapping: `502 offline`,
  `signed-out`, …). A7's outbox treats those 502s as retryable. The local token is minted by the
  user's switch on app-wide Settings → Agents (A4: the remote vault's row), never by an agent's call.
- `/health` `api` bump (ADR-025 § 8) since the device allowlist changes.
- ADR-025 § 3 and § 9 amended in this PR.

## Acceptance

- [ ] CLI `note read|write|patch|query|move` on `srv~docs` through a desktop against a second
      instance (`e2e` or `tests/remote_proxy.rs`).
- [ ] Remote agent access off → 403 relayed; device revoked on the remote → `signed-out`.
- [ ] Docs: `apps/docs/guide/remote-servers.md` and `agents.md`.

## Guard tests

- A device credential on `/api/agent/*` of a vault with agent access off → 403; on `/api/mcp` or
  `…/agent/tokens` → 403 (unchanged).
- A member with `read` on the remote: relayed patch → 403.
- A local token for `srv~a` cannot reach `srv~b`.
- An older remote (`api` below the bump) → `incompatible`, never relayed.
