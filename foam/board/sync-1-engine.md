---
title: "feat(server): sync engine (SyncBackend trait, sync_state, three-way planner, conflict copies, scheduler, one two-way source)"
status: backlog
priority: P1
updated: 2026-12-13
blocked_by: [modules-0-registry]
---

Epic: [[epic-sync-modules]] · PRD [[../../prd/PRD-050-sync-backends|PRD-050]] § Sync model (B1a, B2a,
B3a, B5a, B6a, B7b) · ADR [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 2–3 · Plan
[[../../plans/PLAN-050-sync-backends|PLAN-050]] (sync-1). Size L. Also blocked by PRD-050 Q1 (backup
deletes), Q2 (mass-delete guard default), Q3 (move detection).

## Goal

One engine syncs a vault with any `SyncBackend` in backup or two-way mode without ever losing an
edit, driven by a test `folder` backend.

## Scope

- `sync/mod.rs`: `SyncBackend` trait, `Caps`, `RemoteEntry`, `Tag`, backend registry by `kind`
  bound to the module list (a target of a module that is off never runs).
- `config.rs`: `[[vaults.sync]]` targets (`id`, `kind`, `mode`, `interval`, `encrypt` reserved for
  sync-5, schema fields); the one-two-way-source check (Git `sync` / GitHub vault / one `mode =
  "sync"` target) at start and on every edit.
- Migrations: `sync_state`, `sync_run`, `sync_credential` (ADR-031 § 2.3, § 3).
- `sync/plan.rs`: pure planner over (local, remote, state) per PRD-050's table; backup mode never
  pulls; Q1's delete rule; Q3's move detection.
- `sync/engine.rs`: list, plan, apply in batches under the vault lock (never across network calls;
  waits for a move job), pulls through the vault write path (guards, atomic write, index, SSE,
  snapshot debounce), hash recorded before the watcher sees it, conflict copies
  `name.conflict-<target>-<YYYYMMDD-HHMMSS>.<ext>`, mass-delete guard (Q2), first-run dry run,
  25 MiB pull cap (skipped and listed), GitHub tree limits.
- `sync/schedule.rs`: debounce 2 min after local writes, `interval` (default 5 min), on start, Sync
  now ≤ 1 per 10 s, one run per target, backoff doubling to 6 h, `signed-out` / `forbidden` stop.
- `sync/folder.rs`: test backend (cfg test or a test feature, never shipped).
- Routes (need class, route-table rows, device 403, not relayed, 404 when the module is off):
  `GET|POST /api/vaults/{vault}/sync/targets`, `PATCH|DELETE …/targets/{id}`,
  `POST …/targets/{id}/run|probe|confirm`, `GET …/targets/{id}/conflicts`; SSE event `sync`.
  Secrets accepted on write only, answered as `"set": true`.

## Acceptance

- [ ] Every row of PRD-050's three-way table has a planner test; edit beats delete both ways; both
      sides changed with different bytes gives one original + one conflict copy, nothing lost.
- [ ] A second two-way source on a vault is refused with a message naming the first; any number of
      backups are accepted.
- [ ] A run that would delete beyond the guard pauses the target until `confirm`; a first run into a
      non-empty vault answers a dry-run summary and waits.
- [ ] Engine writes do not trigger a new run; a move job holding the lock makes the batch wait.
- [ ] No secret in any answer or log line (test); removing a target deletes its credentials and state.
- [ ] `cargo fmt --check`, `clippy -D warnings`, `cargo test` green; `pnpm run parity` unchanged.

## Guard tests

- `cargo test`: planner table (NFC, case-fold), engine against `folder` (conflict, delete guard, dry
  run, watcher, lock wait, 25 MiB skip), scheduler (debounce, backoff, `signed-out`), config check,
  route tables `tests/solo_lock.rs` / `tests/team_mode.rs`.
- No e2e here (no UI): sync-6.
