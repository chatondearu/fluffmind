# PLAN-050 — Built-in modules and sync backends (WebDAV, S3)

- **Status**: draft
- **PRD**: [[../prd/PRD-050-sync-backends|PRD-050]] (approved-draft, owner decisions 2026-12-13)
- **ADR**: [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] (proposed)
- **GitHub**: none (board: [[../board/epic-sync-modules|epic-sync-modules]])
- **Date**: 2026-12-13

## Summary

A module registry in the binary lets an admin enable features for the instance (Settings →
Modules) and a vault owner for a vault (Settings → Vault → Modules). WebDAV and S3 are the first
modules: a vault backs up to, or syncs two ways with, a WebDAV folder or an S3 prefix, through one
engine (three-way compare, conflict copies, one two-way source per vault), configured in a new
Synchronisation tab where Git and GitHub move unchanged. Optional `age` encryption per target.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] | One binary, no host program for sync, no C dependency; config in `fluffmind.toml` (`toml_edit`, comments kept). |
| [[../decisions/ADR-024-github-vault-deploy-keys|ADR-024]] | Secrets never answered; failures back off to 6 h; the GitHub vault's tree limits hold for pulled files. |
| [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] | Credentials in `fluffmind.db` in plain, never answered or logged; the `reqwest` client pattern (OS trust store, no redirect, no proxy). Sync and module routes are never relayed to a remote vault. |
| [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] | A move job owns the vault lock; the engine waits per batch; a journal is recovered before any run. |
| [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] | Registry + enablement, `SyncBackend` trait, `sync_state` / `sync_run` / `sync_credential` tables, one two-way source, move pairing conditions, whole listings only, `age`. |

## Scope

### In scope

PRD-050 § Goals, in eight cards (table below).

### Out of scope

PRD-050 § Non-goals: third-party plugins (A3), recipes and agent-written plugins (A5c), mirror-in,
SFTP / Drive / Dropbox / OneDrive (B10d), moving Git / GitHub / agents / remote servers behind the
registry (Q8a).

## Technical approach

- **sync-0 (SPA)** — `pages/settings/vault.vue` gets a tab strip (General · Synchronisation; the
  Agents block stays on the Vault page as today, Q7a); the "Git snapshots" block and `SettingsVaultGithub` move into Synchronisation
  unchanged (same components, same routes); a remote vault keeps `SettingsRemoteVault` only. Mobile:
  tabs scroll, primary controls at the bottom (`DESIGN.md` § Responsive). Update the existing
  e2e selectors that reach the Git block.
- **modules-0 (server + SPA)** — `modules.rs`: `ModuleSpec` list (empty of behaviour until sync-2/3
  add `webdav` / `s3`, the only modules behind the registry, Q8a; off until an admin enables them,
  Q9a, then switched per vault by its owner, Q10a; a test-only module drives the tests), `[modules] enabled` and the vault
  entry's `modules` in `config.rs` (parse, keep comments on edit, unknown ids kept and inactive),
  `AppState::module_on(id, vault)`; routes `GET /api/modules`, `PUT /api/admin/modules/{id}`,
  `PUT /api/vaults/{vault}/modules/{id}` with `need` classes (`GET`: `Need::Signed`; the vault switch:
  `Need::Vault(vault, Owner)`, never `Need::Ui`) and route-table rows; SPA
  `pages/settings/modules.vue` (admins / solo owner), a Modules tab in Settings → Vault (owners),
  and a schema form renderer `components/settings/SchemaForm.vue` (fields by type, `secret` as
  `(set)` + Change, i18n keys) with Vitest tests. Its design loop runs in sync-2, the first card
  with a shipped module.
- **sync-1 (server)** — `sync/mod.rs` (trait, `Caps`, `RemoteEntry`, registry by `kind` from the
  module list; `rename` never replaces), `sync/plan.rs` (pure three-way planner), `sync/engine.rs` (run: list both sides
  (a partial listing aborts the run),
  plan, apply batches under the vault lock through a sync write path in `vault.rs` (guards of
  ADR-031 § 2.6, no content roots), record `sync_state` (reset when the target's location changes),
  conflict copies, secrets bound to their origin, deletes mirrored in backup mode (Q1a), mass-delete guard at > 50 % or > 500 files (Q2a), hash-based move detection
  under ADR-031 § 2.4's conditions (Q3a), first-run dry run), `sync/schedule.rs` (debounce 2 min, interval, start, Sync now ≤ 1 per 10 s,
  backoff, `signed-out` / `forbidden`), migrations for `sync_state`, `sync_run`, `sync_credential`;
  `config.rs` `[[vaults.sync]]` + the one-two-way-source check (Git `sync` / GitHub count);
  `sync/folder.rs` test backend; routes `GET|POST /api/vaults/{vault}/sync/targets`,
  `PATCH|DELETE …/targets/{id}`, `POST …/targets/{id}/run|probe|confirm`,
  `GET …/targets/{id}/conflicts`, SSE event `sync` (target status changes).
- **sync-2 / sync-3 (server)** — `sync/webdav.rs` (PROPFIND `Depth: infinity` with a `Depth: 1`
  fallback, If-Match, MKCOL, MOVE with `Overwrite: F`; `quick-xml`), `sync/s3.rs` (SigV4, `ListObjectsV2`, multipart
  above 16 MiB, conditional writes where the provider answers them, a conditional copy + delete for
  moves where the provider refuses an existing key, else `Unsupported`); each
  registers its `ModuleSpec` and schema; CI service containers (a WebDAV server, MinIO); binary size
  measured before/after (`cargo bloat`, release musl build). Both apply the by-mode origin rule
  (PRD-050 Q11a, ADR-031 § 3). sync-2 also runs `cda-design-loop` on the Modules pages.
- **sync-4 (SPA)** — Synchronisation overview (Git + targets: status dot, last run, counts),
  "+ Add a target" (kinds of the vault's enabled modules; disabled with the B3a reason), target
  sub-sections rendered by `SchemaForm`, Test connection, Sync now, Conflicts list (open the note
  and its copy), first-run dry-run confirm, mass-delete confirm, the shell status dot summarising
  all targets; status and conflicts for writers and up (Q6a); i18n EN/FR. Browser runs against the
  WebDAV module and container (after sync-2).
- **sync-5 (server + SPA)** — `encrypt` field, `age` X25519 identity in `fluffmind.db` (Q5a), clear
  names with `.age` contents (Q4a), encrypt on put / decrypt on get in the engine (not in backends),
  one-time export / import of the key in the target form, re-upload on toggle with a confirm; one
  identity per vault, kept when a target goes (O1a); a remote file without `.age` on an encrypted
  `sync` target left in place and listed as an error (O2a).
- **sync-6 (tests + docs)** — app-only Playwright spec against the WebDAV and MinIO containers;
  `apps/docs/guide/sync.md`, `apps/docs/guide/sync-interop.md` (Syncthing, rclone); root
  `AGENTS.md` and `apps/web/AGENTS.md`; `CHANGELOG.md`; PRD-050 success metrics measured.

## Tasks

- [ ] [[../board/sync-0-settings-tab|sync-0]] Settings → Vault tab strip; Git + GitHub moved to Synchronisation.
- [ ] [[../board/modules-0-registry|modules-0]] registry, `[modules]`, vault switch, Modules pages, schema renderer.
- [ ] [[../board/sync-1-engine|sync-1]] engine, tables, planner, conflicts, scheduler, one-source rule, routes.
- [ ] [[../board/sync-2-webdav|sync-2]] WebDAV module; design loop of the Modules pages.
- [ ] [[../board/sync-3-s3|sync-3]] S3 module.
- [ ] [[../board/sync-4-ui|sync-4]] Synchronisation UI: status, Conflicts, Sync now.
- [ ] [[../board/sync-5-age-encryption|sync-5]] optional `age` encryption.
- [ ] [[../board/sync-6-e2e-docs|sync-6]] e2e, user guide, Syncthing / rclone interop page.

Order: sync-0 → modules-0 → sync-1 → (sync-2 ∥ sync-3); sync-2 → sync-4 → sync-5 → sync-6.

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| An edit lost in a two-way run | Pure planner with a test per row of PRD-050's table; edit always beats delete; conflict copies; a two-device e2e (sync-6). |
| A hash-matched "move" carries a remote edit or overwrites a remote file | Pairing only under ADR-031 § 2.4 (one-to-one, ≥ 1 KiB, source unchanged, destination absent, non-replacing `rename`), else delete + create; a test per condition (sync-1). |
| Remote folder came back empty → vault wiped | Mass-delete guard (> 50 % or > 500 files, Q2a) and first-run dry run; a partial listing aborts the run; a location change resets the state; pulls go through the sync write path (snapshot keeps history where Git is on). |
| The server is pointed at internal services, or a stored secret at another host | By-mode origin rule, checked on the connected address (Q11a); a secret is bound to its origin. |
| Engine writes seen as user edits → ping-pong | Record the new hash in the same batch before the watcher event; one two-way source per vault (B3a). |
| `PROPFIND Depth: infinity` refused (Apache, some Nextcloud) | `Depth: 1` per folder fallback; both servers in CI. |
| S3 provider without conditional writes | Detect in `probe`/`caps`; race becomes a conflict copy at the next run, never a lost byte. |
| Binary grows past the 40 MB image goal | Measure in sync-2 and sync-3; hand-rolled clients (B4a); `quick-xml` only. |
| Credentials leak through logs or answers | `sync_credential` never in a response type; a test asserts no secret in any answer or log line; zeroize. |
| Lost `age` key | Shown once with a required "I saved it" confirm; the local vault stays plain. |
| Module off while a run is in flight | The scheduler checks `module_on` before each batch; the run ends cleanly. |

## Test plan

- [ ] `cargo test`: config parse/edit of `[modules]`, vault `modules`, `[[vaults.sync]]`, the
      two-way-source check; `GET /api/modules` per role; module routes 404 when off; planner table
      (every row, case-fold, NFC); move pairing conditions; engine against `folder` (conflict copy,
      edit beats delete, mass-delete pause, partial listing abort, dry run, watcher not re-triggered,
      move lock wait); scheduler (debounce,
      backoff, `signed-out`); credentials never answered; route tables `tests/solo_lock.rs`,
      `tests/team_mode.rs` (device 403); WebDAV and S3 against containers; `age` round trip.
- [ ] Vitest: `SchemaForm` (each field type, secret, i18n keys), module and target state helpers.
- [ ] Playwright (app-only, not a parity checklist item: the prototype has no sync tab): tabs and
      moved Git block (sync-0), add a WebDAV target, Sync now, conflict listed (sync-4, WebDAV
      container), Modules pages, two-side sync, conflict copy, a `read` member (sync-6).
- [ ] `pnpm run parity` unchanged (no parser or index change).

## Verification

- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`; `mise exec -- cargo fmt --check`,
      `mise exec -- cargo clippy --all-targets -- -D warnings`, `mise exec -- cargo test`
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes, on sync-0, sync-2 (Modules pages), sync-4,
      sync-5
- [ ] Root `AGENTS.md` (modules, sync, tables, routes), `apps/web/AGENTS.md`, user guides,
      `CHANGELOG.md`; PRD-050 success metrics measured, status `shipped`; ADR-031 `accepted`
