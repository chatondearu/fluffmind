---
title: "feat(cli): outbox, retry with backoff, and user-chosen fallbacks for unreachable instances"
status: backlog
priority: P1
updated: 2026-12-15
blocked_by: [agents-2-cli, agents-3-single-writer]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 4
(owner D2) · ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 7. Size **M**.

## Goal

An agent write is never lost when its instance is down; the user, not the agent, chooses a
fallback; every fallback is reconciled through Fluffmind later.

## Scope

- Outbox `<state dir>/fluffmind/outbox/` (0700), one JSON file per entry (0600): origin, vault,
  note id, op (`write`, `create`, `patch`, `move`), payload, base hash, attempts, last error,
  status (`queued`, `failed`, `applied-git`, `applied-local`, `conflict`), created-at. No token.
  Caps: 16 MiB per entry, 500 entries, 256 MiB (`outbox-full`, exit 2).
- Retry: 3 attempts (1 s, 2 s, 4 s) on a network error, 502–504, `502 offline` / `signed-out`.
  Then queue, exit 4 `{ queued, path, fallbacks }` (`fallbacks` lists only those available here).
  Other 4xx: not queued. Every CLI call flushes queued entries first (oldest first, stops at the
  first network failure). One pending entry per note: a new write to it exits 4 `pending`.
- `fluffmind outbox list|retry [id]|drop <id>|apply <id> (--git|--local) [--yes]`.
- `--git`: the repo of `.fluffmind.toml` (found from the cwd); refuses the default branch
  (`origin/HEAD`, else `main`/`master`), a detached head, a dirty mapped path; asks for confirmation
  unless `--yes`; writes the file, `git add -- <path>`, commits with trailer
  `Fluffmind-Outbox: <id> base=<hash>`; never pushes.
- `--local`: the vault folder on this machine (the data dir's `fluffmind.toml`); takes A3's lock
  (held → refuse: the instance is up), opens the vault with the server's `Vault` guards, checks the
  base hash, writes atomically.
- Reconciliation: `applied-*` entries replay through Fluffmind when it answers (same text → done;
  base matches → applied; else 409 → the agent's text saved as
  `<id>.conflict-agent-<YYYYMMDD-HHMMSS>.md` and status `conflict`, shown by `outbox list`).
- Entries older than 30 days flagged in `outbox list`, never removed by the CLI.

## Acceptance

- [ ] All of the above; `apps/docs/guide/agents.md` § "When Fluffmind is unreachable"
      (the outbox path per OS, the commands, the conflict risk of each fallback).
- [ ] cargo checks green.

## Guard tests

- Server stopped: write → exit 4, entry on disk with 0600, no token string in it; server back →
  next command flushes it, the note has the text.
- Two writes to one note while down → the second exits 4 `pending`.
- `--git` on `main` or a detached head → refused, nothing committed; on a feature branch with
  `--yes` → one commit touching only the mapped path, trailer present, no push.
- `--local` while `serve` holds the lock → refused; with no server → written through the guards
  (a `..` id or a symlinked folder refused).
- Replay with a changed base → conflict copy created through the API, original untouched.
- Outbox full → exit 2 `outbox-full`, nothing written.
