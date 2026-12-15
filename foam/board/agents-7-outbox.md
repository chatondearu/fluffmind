---
title: "feat(cli): outbox, retry with backoff, and fallbacks for unreachable instances"
status: in-review
priority: P1
updated: 2026-12-15
blocked_by: [agents-6-cli-resolution, agents-1-single-writer]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 4
(owner D2, refined by R1–R2, owner 2026-12-15) ·
ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 7. Size **M**.
PR: [#356](https://github.com/chatondearu/fluffmind/pull/356).

## Goal

An agent write is never lost when its instance is down; a fallback is applied only on the user's
command; every fallback is reconciled through Fluffmind later and leaves nothing in a PR.

## Scope

- Outbox `<state dir>/fluffmind/outbox/` (0700), one JSON file per entry (0600): origin, vault,
  note id, op (`write`, `create`, `patch`, `move`), payload, base hash, attempts, last error,
  status (`queued`, `failed`, `applied-git`, `applied-local`, `conflict`, `settled`), created-at.
  No token. Caps: 16 MiB per entry, 500 entries, 256 MiB (`outbox-full`, exit 2).
- Retry: 3 attempts (1 s, 2 s, 4 s) on a network error, 502–504, `502 offline` / `signed-out`.
  Then queue, exit 4 `{ queued, path, fallbacks }`. Other 4xx: not queued. Every CLI call flushes
  queued entries first (oldest first, stops at the first network failure).
- Only an outage is queued: a server, or a local agent service marked `service = true`, that does
  not answer (the OS restart policy, e.g. launchd `KeepAlive`, should bring the service back). A
  permission state (no credential, service off, agent access off: A6) exits 2 at once and is never
  queued (D4, P2).
- One pending entry per note, keyed on the vault + the note id in NFC and case-folded (the client
  cannot know whether the server's file system folds case, so it always folds): a new write to it
  exits 4 `pending`.
- `fluffmind outbox list|retry [id]|drop <id>|apply <id> (--git|--local) [--yes]`.
- `fallbacks` lists every fallback available here, `git` first (R2): `git` when the repo of
  `.fluffmind.toml` is checked out, `local` when the vault folder exists; both when both exist.
- `--git` (D2 (a), R1 shape): never touches the user's branch or working tree. With git plumbing
  (`hash-object`, a temporary index, `write-tree`, `commit-tree`, `update-ref`) it creates the local
  branch `fluffmind-outbox/<entry>` from `origin/<default>` (else the local default branch) holding
  one commit that changes only the mapped path, trailer `Fluffmind-Outbox: <entry> base=<hash>`.
  Never pushed. Asks for confirmation unless `--yes`.
- `--local` (D2 (b)): the vault folder on this machine (the data dir's `fluffmind.toml`, typed by
  the user, not an agent); takes A1's lock (held → refuse: the instance is up), opens the vault with
  the server's `Vault` guards, checks the base hash, writes atomically.
- Reconciliation: `applied-*` entries replay through Fluffmind when it answers (same text → done;
  base matches → applied; else 409 → the agent's text saved as
  `<id>.conflict-agent-<YYYYMMDD-HHMMSS>.md` through the API, status `conflict`).
  **Settle**: once the replay succeeded (or the conflict copy exists), an `applied-git` entry's
  branch is deleted with `update-ref -d` only if it still points at the fallback commit (the user
  did not move it); if the user pushed it meanwhile, `outbox list` tells them to close its PR and
  delete the remote branch (the CLI never touches a remote). Status `settled`.
- Entries older than 30 days flagged in `outbox list`, never removed by the CLI.

## Acceptance

- [x] All of the above; `apps/docs/guide/agents.md` § "When Fluffmind is unreachable" (outbox
      path per OS, commands, the conflict risk of each fallback).
- [x] cargo checks green.

Shipped notes: fallbacks are offered only for a change that carries its own text (`write`,
`create` from text, `patch`); a template create or a move waits for Fluffmind (`retry` / `drop`),
since it holds nothing an outage could lose. `local` is offered when the entry's origin is a
loopback `http://` instance (its vault lives here); `apply --local` then finds the folder in the
data dir. A flush skips the rest of one origin's entries after a network failure, not every
origin's.

## Guard tests

- Server stopped: write → exit 4, entry on disk with 0600, no token string in it; server back →
  next command flushes it, the note has the text.
- Two writes to `docs/A` and `docs/a` (or NFD vs NFC) while down → the second exits 4 `pending`.
- `--git`: the current branch, HEAD and working tree unchanged (also with a dirty tree); one new
  local branch `fluffmind-outbox/<entry>` whose commit touches only the mapped path; nothing pushed.
- Replay succeeds → that branch deleted; branch moved by the user → kept, `outbox list` says so.
- `--local` while `serve` holds the lock → refused; with no server → written through the guards
  (a `..` id or a symlinked folder refused).
- Replay with a changed base → conflict copy created through the API, original untouched.
- Outbox full → exit 2 `outbox-full`, nothing written.
