---
title: "feat(server): sync engine (SyncBackend trait, sync_state, three-way planner, conflict copies, scheduler, one two-way source)"
status: in-review
priority: P1
updated: 2026-12-14
blocked_by: [modules-0-registry]
---

Epic: [[epic-sync-modules]] · PRD [[../prd/PRD-050-sync-backends|PRD-050]] § Sync model (B1a, B2a,
B3a, B5a, B6a, B7b) · ADR [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 2–3 · Plan
[[../plans/PLAN-050-sync-backends|PLAN-050]] (sync-1). Size L. PRD-050 Q1a–Q3a (2026-12-13):
backup mirrors deletes, guard at > 50 % or > 500 files, hash-based move detection (under the safety
conditions of ADR-031 § 2.4).

## Goal

One engine syncs a vault with any `SyncBackend` in backup or two-way mode without ever losing an
edit, driven by a test `folder` backend.

## Scope

- `sync/mod.rs`: `SyncBackend` trait, `Caps`, `RemoteEntry`, `Tag`, backend registry by `kind`
  bound to the module list (a target of a module that is off never runs). `rename` never replaces
  an existing destination, or answers `Unsupported` (ADR-031 § 2.1).
- `config.rs`: `[[vaults.sync]]` targets (`id`, `kind`, `mode`, `interval`, `encrypt` reserved for
  sync-5, schema fields); the one-two-way-source check (Git `sync` / GitHub vault / one `mode =
  "sync"` target) at start and on every edit.
- Migrations: `sync_state`, `sync_run`, `sync_credential` (ADR-031 § 2.3, § 3).
- `sync/plan.rs`: pure planner over (local, remote, state) per PRD-050's table, one column per
  mode; backup mode never pulls but mirrors local deletes (Q1a); local moves detected by hash only
  (Q3a), paired only under the four conditions of ADR-031 § 2.4, else a delete + create.
- `vault.rs`: a sync write path (write, delete, move) with containment, no symlink, no dot segment,
  fixed exclusions, `fsio` atomic write, index, SSE and snapshot debounce; content roots do not
  apply (ADR-031 § 2.6).
- State reset on a location change (fingerprint of the `location` schema fields, ADR-031 § 2.3);
  secrets bound to the origin they were typed for (ADR-031 § 3).
- `sync/engine.rs`: list, plan, apply in batches under the vault lock (never across network calls;
  waits for a move job), pulls through the sync write path, hash recorded before the watcher sees it, conflict copies
  `name.conflict-<target>-<YYYYMMDD-HHMMSS>.<ext>`, mass-delete guard (Q2a), first-run dry run,
  25 MiB pull cap (skipped and listed), GitHub tree limits. A failed or partial remote listing
  aborts the run before any action (ADR-031 § 2.4).
- `sync/schedule.rs`: debounce 2 min after local writes, `interval` (default 5 min), on start, Sync
  now ≤ 1 per 10 s, one run per target, backoff doubling to 6 h, `signed-out` / `forbidden` stop.
- `sync/folder.rs`: test backend (cfg test or a test feature, never shipped).
- Routes (need class, route-table rows, device 403, not relayed, 404 when the module is off):
  `GET|POST /api/vaults/{vault}/sync/targets`, `PATCH|DELETE …/targets/{id}`,
  `POST …/targets/{id}/run|probe|confirm`, `GET …/targets/{id}/conflicts`; SSE event `sync`.
  Secrets accepted on write only, answered as `"set": true`. Status and conflict reads need
  `write` (Q6a); target configuration needs `owner`.

## Acceptance

- [x] Every row of PRD-050's three-way table has a planner test in both modes. In `sync`: edit
      beats delete both ways; both sides changed with different bytes gives one original + one
      conflict copy, nothing lost. In `backup`: nothing is pulled or written locally.
- [x] With content roots set, a file outside them and a non-note, non-attachment file (`.canvas`)
      are pushed, pulled and deleted by a sync; a symlink, a dot segment or a `..` path from the
      remote is refused.
- [x] Changing `folder`, `prefix`, `url` or `bucket` (API or `fluffmind.toml`) to a place missing
      most files drops the target's state, deletes nothing locally and asks for the dry-run confirm.
- [x] A stored secret is never sent to another origin; changing the origin needs it again.
- [x] A second two-way source on a vault is refused with a message naming the first; any number of
      backups are accepted.
- [x] A local delete is mirrored to the remote, in backup mode too, under the mass-delete guard
      (Q1a).
- [x] A run that would delete more than 50 % of the synced files or more than 500 files pauses the
      target until `confirm`, in both directions (Q2a); a first run into a non-empty vault answers a
      dry-run summary and waits.
- [x] A listing that fails part-way (one folder or one page) aborts the run: no delete on either
      side, the run is failed and backs off.
- [x] Local move (Q3a), under ADR-031 § 2.4:
  - [x] one synced path gone and one new path with the same hash (≥ 1 KiB), source unchanged on the
        remote and destination absent there → one `rename`, made outside the app too;
  - [x] the source was edited on the remote by another device → no `rename`; the remote edit is
        pulled back to the old path (edit beats delete) and the new path is pushed: nothing lost;
  - [x] the destination already exists on the remote → no `rename`, the remote file is not
        overwritten (conflict per the table);
  - [x] two deleted paths, or two new paths, share the hash (duplicates), or the file is empty or
        under 1 KiB → delete + create, no pairing;
  - [x] the backend's `rename` answers `Unsupported` or fails → delete + create.
- [x] Engine writes do not trigger a new run; a move job holding the lock makes the batch wait.
- [x] No secret in any answer or log line (test); removing a target deletes its credentials and state.
- [x] `cargo fmt --check`, `clippy -D warnings`, `cargo test` green; `pnpm run parity` unchanged.

## Guard tests

- `cargo test`: planner table (NFC, case-fold), move pairing conditions, engine against `folder`
  (conflict, delete guard, dry run, partial listing, watcher, lock wait, 25 MiB skip), scheduler
  (debounce, backoff, `signed-out`), config check, route tables `tests/solo_lock.rs` /
  `tests/team_mode.rs`.
- No e2e here (no UI): sync-6.

## Delivery notes (sync-1 PR)

- `sync/folder.rs` is compiled in but registered only by `Config::test_module` (as
  `modules::TEST_MODULE`), never in `sync::BACKENDS` / `modules::BUILTIN`: no cargo feature.
- The vault's sync write path has write and delete; no local move. A remote move arrives as a
  delete + create (the planner pairs local moves only, Q3a). Emptied local folders stay.
- Each local write takes the vault lock on its own (a batch of one), re-checking the expected hash.
- Engine writes send their SSE events without arming the debounce (`AppState::emit_from_sync`);
  edits made outside the app are caught by the interval run.
- The GitHub tree check in pulls is unreachable today (a GitHub vault is already its two-way source,
  B3a; backup never pulls) but kept cheap for sync-2/3.
- Routes: `POST …/run` and every `GET` need `write`; `probe`, `confirm` and the rest `owner`.
