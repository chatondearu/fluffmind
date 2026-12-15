---
title: "feat(server): one writer per vault (process lock) and per Git branch (writer marker)"
status: backlog
priority: P1
updated: 2026-12-15
blocked_by: [agents-2-cli]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 3 ·
ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 5. Size **M**.

## Goal

Two processes on one machine, or two instances on one Git branch, cannot both write a vault
without someone deciding it.

## Scope

- Process lock: `<data dir>/locks/<vault>.lock`, exclusive advisory lock (`flock` / `LockFileEx`,
  e.g. `fs4`), held while a vault is open by `serve`, `fluffmind mcp --vault` and the CLI's local
  fallback (A4). `fluffmind mcp` on a held vault exits non-zero with "Fluffmind is running on this
  vault: use `<url>/api/mcp`". A vault opened by path (`--vault <path>`) locks on its canonical
  path's hash. Closes the race noted in `vault.rs` ("a second process on the same vault").
- Writer marker: a GitHub vault or Git `sync` vault keeps `.fluffmind/writer.toml` (`instance` =
  a random id stored once per data dir in `fluffmind.db`, `label` = hostname, `since`) at the vault
  root, written on its first push. A fetch (`Snapshotter`) that sees another instance's id on the
  branch stops pushing: state `foreign-writer` (`GET /api/vaults/{vault}/git`), commits stay
  local. `POST /api/vaults/{vault}/git/take-over` (owner) rewrites the marker and pushes. UI: the
  GitHub banner shows it with Take over (i18n EN/FR).
- `.fluffmind/` is a dot folder: the index already skips it; the snapshot commits it.

## Acceptance

- [ ] Lock and marker as above; route rows in `tests/solo_lock.rs` / `tests/team_mode.rs`.
- [ ] `AGENTS.md` (GitHub vaults paragraph, MCP stdio), `apps/docs/guide/mcp.md` and
      `sync-interop.md` mention the rule.
- [ ] cargo checks, `pnpm` checks, `e2e/parity/github.spec.ts` green.

## Guard tests

- Two `AppState`s on one data dir and vault: the second open fails with the lock error.
- `fluffmind mcp --vault` while `serve` holds it → exit code and message; after `serve` stops it opens.
- Fake GitHub (`tests/github_vault.rs`): instance B fetches A's marker → no push, state
  `foreign-writer`, local commit kept; take-over → B's marker pushed, A then stops pushing.
- A `read` member gets 403 on take-over; a device credential 403.
