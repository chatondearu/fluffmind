# PLAN-054 — Note version history, restore and Recently deleted

- **Status**: draft (ready to implement once H1–H8 are answered; drafted with the recommendations)
- **PRD**: [[../prd/PRD-054-note-history-and-trash|PRD-054]]
- **ADR**: [[../decisions/ADR-036-version-store|ADR-036]]
- **GitHub**: [#368](https://github.com/chatondearu/fluffmind/issues/368) (hist-1 #369, hist-2 #370, hist-3 #371, hist-4 #372, hist-5 #373)
- **Date**: 2026-12-16
- **Board**: [[../board/epic-note-history|epic-note-history]]

## Summary

The binary keeps, per instance, a `history.db` next to `fluffmind.db`: a version of a note each
time an author's editing session on it ends (the PRD-053 session clock, shared), the text a write
replaces when the store has not seen it, and a trash entry with the bytes of every delete. Routes
list, show, compare and restore versions and trash entries; the SPA gets a History panel on the note
page, a Recently deleted view and a retention setting.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] § 3 | No Git or store call blocks a save; store writes go after the file write. |
| [[../decisions/ADR-035-snapshot-attribution|ADR-035]] § 1, 4, 5 | The actor on every event, the per-author session and the identity come from snap-1 (#364): reuse, never a second clock. |
| [[../decisions/ADR-036-version-store|ADR-036]] | `history.db`, trash before delete, restores are conditional writes, retention per vault. |
| [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] | History follows `moved`; the move job keeps the vault lock (store writes stay outside it). |
| [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 2.5 | `sync_write` / `sync_delete` go through the same capture (via `sync <target>`). |
| [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] | History and trash routes are `path_vault` routes relayed to a remote vault. |

## Scope

### In scope

- hist-1: `history.db`, the shared session clock, version capture, baseline / outside capture,
  moves, retention setting and pruning.
- hist-2: history routes (list, one version, restore) and their route-table rows.
- hist-3: trash capture on every delete path, trash routes, cap and `permanent`.
- hist-4: History panel, diff, restore; Settings → Vault → History.
- hist-5: Recently deleted view; user guide; ADR-036 accepted, PRD shipped, `AGENTS.md`.

### Out of scope

- Agent tools for history (H7), per-version purge (H8, backlog
  [[../board/history-purge-version|history-purge-version]]), attachment versions, fine checkpoints.

## Technical approach

### hist-1 — store and capture (server)

- `history.rs` (new): `History` (one per instance, `AppState::history`) owns a `rusqlite`
  connection on a blocking task fed by a bounded channel (`Op::Session { vault, author, notes }`,
  `Op::Replaced { vault, path, bytes, via }`, `Op::Moved`, `Op::Prune`); migrations as
  `auth.rs::migrate` (own `schema_version`). Tables as ADR-036 § 1. `Config::history_db` lets
  tests use a temporary file; durations come from the shared clock's `Config` overrides.
- `session.rs` (new, moved out of snap-1's `snapshot.rs`): per vault, per author
  `{ last_write, active_since, notes }`; `touch(actor, change)` from `AppState::send_quiet`;
  timers as ADR-035 § 4; subscribers `Snapshotter` (commits that author's group) and `History`
  (stores each touched note). Exists for every open vault. Snap-1's tests stay green unchanged.
- `vault.rs`: `save_note`, `write_note`, `patch_note_file`, relink swaps (`Job`) and `sync_write`
  pass the replaced bytes (already in memory: `existing`) to `History::replaced` after the write.
- `moved` events → `Op::Moved { from, to, folder }` updates `note.path` (a folder moves every
  path under it, compared as the vault compares: `Vault::fold`).
- Retention: `VaultEntry::history_days: Option<u32>` (`config.rs`, `toml_edit` like `templates`),
  `VaultEntry::history_retention()` (absent → 30 days if `git` is set or GitHub, else unlimited);
  `GET|PUT /api/vaults/{vault}/history/settings` `{ days }` (`Need::Vault(_, Owner)` for PUT, read
  for GET; never relayed to a remote vault, like `PUT …/templates`: set it on the remote).
  Prune at start and every hour (`Op::Prune`), blobs GC, `PRAGMA incremental_vacuum`.
- Shutdown: the `server::Handle` drain ends every session (snap-1 already flushes snapshots there)
  and waits for the store channel to empty.

### hist-2 — history routes (server)

- `GET /api/vaults/{vault}/notes/{*id}/history?before=<version>&limit=` → `{ versions: [{ id, at,
  author: { name } | null, via, size, hash, label }], next }` (≤ 100 a page; `read`).
- `GET …/history/{version}` → `{ id, at, author, via, text }` (`read`; ≤ 16 MiB).
- `POST …/history/{version}/restore` `{ expectedContentHash }` (`write`) → the save's answer +
  `{ version }`; 409 `conflict` / `gone` as `write_note`; restoring onto a deleted note is a 409
  `gone` (use the trash). Ends the caller's session on the note first (`session.rs::end(author,
  note)`), stores the result with `label`.
- Route-table rows (solo, team, device), `proxied_route` entries, `tests/history.rs`.

### hist-3 — trash (server)

- Capture in `vault.rs` before the removal, under the lock already held: `delete_note`,
  `delete_folder(recursive)` (walk with the same rules as `holds_unknown`, markers included),
  `delete_attachment`, `sync_delete`; sum sizes first: over `TRASH_CAP` (512 MiB,
  `Config::trash_cap` for tests) → `413 too-large-for-trash` unless `permanent` (owner, checked in
  the handler). Store write is synchronous here (fail closed: no entry → no delete, 500).
- `GET /api/vaults/{vault}/trash` → `{ entries: [{ id, kind, path, at, by, files, size }], next }`
  (`read`); `GET …/trash/{id}` → its files (`[{ path, size, note }]`); `GET …/trash/{id}/files/{*path}`
  → a note's text, or an attachment's bytes through `attachments::sniff` / `safe_headers`;
  `POST …/trash/{id}/restore` `{ path? }` (`write`) → `{ path }`, 409 `exists` (nothing written) /
  400 guards as a create; `DELETE …/trash/{id}` and `POST …/trash/empty` (`owner`).
- Deletes accept `permanent: true` (owners): `DELETE /api/notes/{id}`, `/api/folders/{path}`,
  `/api/attachments/{*path}` bodies (JSON `{}` today).
- SSE `reason: "trash"` on every trash change (relayed by RS4 like any event).

### hist-4 — History panel (SPA)

- Note page: "History" in the note's menu (and palette "Show history"), a side panel (desktop) /
  bottom sheet (mobile): versions grouped by day, author name + via chip, relative time.
  Selecting one shows it read-only, with a toggle "Compare with current" (line diff,
  `utils/line-diff.ts`, a small Myers diff with Vitest table tests, no new dependency; notes over
  1 MiB show the text without a diff). Restore asks to confirm, sends the current
  `expectedContentHash` (the editor flushes first), then reloads the note.
- Settings → Vault → History: retention select (30 / 90 / 365 days / Unlimited / custom), owner only.
- i18n EN + FR, DESIGN.md tokens; not in the prototype → app-only e2e (`e2e/parity/history.spec.ts`,
  target guard as AGENTS.md) and `cda-design-loop`.

### hist-5 — Recently deleted (SPA) and wrap-up

- Sidebar footer "Recently deleted" (and palette) → `pages/v/[vault]/trash.vue`: entries newest
  first (kind icon, path, who, when, files / size), preview (a note's text, an image), Restore (a
  409 `exists` asks for another path), Delete permanently and Empty (owners, confirm). The
  tree's delete confirm handles `413 too-large-for-trash` (owners: "Delete permanently"; others:
  the refusal).
- `apps/docs/guide/history.md` (EN), root `AGENTS.md` paragraph, ADR-036 `accepted`, PRD-054
  `shipped`, `CHANGELOG.md`.

## Tasks

- [ ] hist-1 [[../board/history-1-store|history-1-store]] (after snap-1 #364)
- [ ] hist-2 [[../board/history-2-api-restore|history-2-api-restore]] (after hist-1)
- [ ] hist-3 [[../board/history-3-trash-api|history-3-trash-api]] (after hist-1)
- [ ] hist-4 [[../board/history-4-history-ui|history-4-history-ui]] (after hist-2)
- [ ] hist-5 [[../board/history-5-trash-ui|history-5-trash-ui]] (after hist-3, hist-4)

## Gaps (sent to the maintainer 2026-12-16; drafted with **rec**)

| # | Question | Options (rec first) |
| - | -------- | ------------------- |
| H1 | What goes to Recently deleted? | **a** notes, folders (all they hold) and attachments deleted alone · b notes and folders only |
| H2 | Size cap for one delete kept in the trash | **a** 512 MiB, above: "Delete permanently" (second confirm) · b no cap · c above: delete without trash |
| H3 | Roles | **a** read: see; write: restore; owner: delete permanently, empty, retention · b writers may also delete permanently |
| H4 | Trash restore onto a taken path | **a** missing folders recreated, taken path 409 `exists`, user picks another · b auto-rename |
| H5 | Edits outside FluffMind, sync pulls | **a** stored lazily before the next app write (`outside` / `sync <target>`), outside deletes not in the trash · b watcher versions too |
| H6 | Remote vaults | **a** the remote's history and trash, relayed · b not on remote vaults in v1 |
| H7 | Agents | **a** not in v1 (writes versioned, no history tools) · b agent tools now |
| H8 | Per-version purge | **a** not in v1, backlog card · b owners delete a version / clear a note's history |

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| Store grows unbounded without Git | Dedup by hash; Settings shows the vault's history size; owners set retention. |
| A delete path forgets the trash | Every `Vault` remove goes through one `trash_capture`; a test per delete route asserts an entry. |
| Store lag at shutdown loses the last versions | Drain ends sessions and waits for the store channel. |
| Snap-1 not landed / changes its clock | hist-1 is blocked by #364 and moves the clock it ships; no parallel copy. |
| Huge folder delete stalls the lock | Size summed before reading; cap 512 MiB; refuse above unless permanent. |
| Two instances on one folder (sync) | Each keeps its own history (documented); versions of the other's edits arrive as `outside` / `sync`. |

## Test plan

- [ ] `tests/history.rs`: sessions with test durations → one version per author session; outside
      edit then app save → `outside` version first; move keeps history; restore = new version with
      `label`, 409 on a stale hash; retention prunes but keeps a live note's latest; two vault
      entries on one id but other folders do not share history.
- [ ] Trash: each delete route → an entry with the bytes; folder restore with attachments; 409
      `exists`; cap 413 and `permanent` (owner only); sync delete → entry via `sync`.
- [ ] Route tables (`tests/solo_lock.rs`, `tests/team_mode.rs`): roles, device rows, relayed
      (`tests/remote_proxy.rs`).
- [ ] Vitest: `line-diff.ts` table, panel helpers; app-only e2e `history.spec.ts`, `trash.spec.ts`.

## Verification

- [ ] `mise exec -- cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm run parity`, `pnpm run test:parity` (app)
- [ ] `cda-design-loop` on hist-4 and hist-5
- [ ] Update foam / ADR if a new decision was made
