# PLAN-054 — Note version history, restore and Recently deleted

- **Status**: draft (ready to implement: H1–H8 answered by the maintainer 2026-12-17)
- **PRD**: [[../prd/PRD-054-note-history-and-trash|PRD-054]]
- **ADR**: [[../decisions/ADR-036-version-store|ADR-036]]
- **GitHub**: [#368](https://github.com/chatondearu/fluffmind/issues/368) (hist-1 #369, hist-2 #370, hist-3 #371, hist-4 #372, hist-5 #373, hist-6 #375)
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
| [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] | History and trash routes are UI vault routes (`?vault=`) relayed to a remote vault; `/health` `history` says a remote has them. |

## Scope

### In scope

- hist-1: `history.db`, the shared session clock, version capture, baseline / outside capture,
  moves, retention setting and pruning.
- hist-2: history routes (list, one version, restore, delete a version, clear a note's history)
  and their route-table rows.
- hist-3: trash capture on every delete path, trash routes, cap and `permanent`.
- hist-4: History panel, diff, restore, delete / clear; Settings → Vault → History.
- hist-5: Recently deleted view; user guide; ADR-036 accepted, PRD shipped, `AGENTS.md`.
- hist-6: agent tools `list_versions` / `restore_version` (MCP, REST, CLI).

### Out of scope

- Attachment versions, fine checkpoints, watcher versions, history shared between instances.

## Technical approach

### hist-1 — store and capture (server)

- `history.rs` (new): `History` (one per instance, `AppState::history`) owns a `rusqlite`
  connection on a blocking task fed by a bounded channel (`Op::Written { vault, path, old,
  new_hash, actor }`, `Op::SessionEnd { vault, author }`, `Op::Moved`, `Op::Prune`); migrations
  as `auth.rs::migrate` (own `schema_version`). Tables as ADR-036 § 1 (`note.written_*`,
  `pending`). `Config::history_db` lets tests use a temporary file; durations come from the
  shared clock's `Config` overrides.
- `session.rs` (new, moved out of snap-1's `snapshot.rs`): per vault, per author
  `{ last_write, active_since }`; `touch(actor)` from `AppState::send_quiet`; timers as ADR-035
  § 4; on an author's session end it tells `Snapshotter` (commits that author's group) and
  `History` (`Op::SessionEnd`). It keeps no note paths: `History` keeps each author's notes in
  `pending` by note key. Exists for every open vault. Snap-1's tests stay green unchanged.
- `vault.rs`: `save_note`, `write_note`, `patch_note_file`, relink swaps (`Job`) and `sync_write`
  send `Op::Written` with the replaced bytes (already in memory: `existing`), the new hash and the
  actor, after the write. The store classifies them as ADR-036 § 4 (last version → nothing; last
  app write by the same actor → nothing; by another actor → that actor's version, note leaves
  their `pending`; else → `outside` / `sync <target>`), then updates `written_*` and `pending`.
- `Op::SessionEnd` → ADR-036 § 3 for each of the author's `pending` notes still `written_by`
  them.
- `moved` events → `Op::Moved { from, to, folder }` updates `note.path` (a folder moves every
  path under it, compared as the vault compares: `Vault::fold`); `pending` is keyed by note, so a
  note written then moved in one session still gets its version.
- Retention: `VaultEntry::history_days: Option<u32>` (`config.rs`, `toml_edit` like `templates`),
  `VaultEntry::history_retention()` (absent → 30 days if `git` is set or GitHub, else unlimited);
  `GET|PUT /api/vaults/{vault}/history/settings` `{ days }` (`Need::Vault(_, Owner)` for PUT, read
  for GET; never relayed to a remote vault, like `PUT …/templates`: set it on the remote).
  Prune at start and every hour (`Op::Prune`; keeps a live note's latest version and the versions
  of notes a live trash entry holds), blobs GC, `PRAGMA incremental_vacuum`.
- Shutdown: the `server::Handle` drain ends every session (snap-1 already flushes snapshots there)
  and waits for the store channel to empty.

### hist-2 — history routes (server)

UI vault routes (ADR-036 § 9): add `/api/history` to the `Need::Ui` list of `server.rs::need`
(GET `read`, others `write`; device credentials and `remote::proxy` follow from it), vault from
`?vault=` (`api::Ui`). A version of another vault → 404.

- `GET /api/history?id=<note>&before=<version>&limit=` → `{ versions: [{ id, at, author: { name }
  | null, via, size, hash, label }], next }` (≤ 100 a page).
- `GET /api/history/{version}` → `{ id, note, at, author, via, text }` (≤ 16 MiB).
- `POST /api/history/{version}/restore` `{ expectedContentHash }` → the save's answer +
  `{ version }`; 409 `conflict` / `gone` as `write_note`; restoring onto a deleted note is a 409
  `gone` (use the trash). The write goes through `Op::Written` (another author's unversioned text
  is kept first), then the result is stored as the caller's version with `label` and the note
  leaves the caller's `pending`.
- `DELETE /api/history/{version}` and `DELETE /api/history?id=<note>` (clear: every version of the
  note, the file untouched): the handler requires the owner role (403 below; H8 b); rows, then
  unreferenced blobs in the same transaction.
- The list / read / restore logic lives in `history.rs` functions hist-6 calls too.
- Route-table rows (solo, team, device), relay in `tests/remote_proxy.rs`, `tests/history.rs`.

### hist-3 — trash (server)

- Capture in `vault.rs` before the removal, under the lock already held: `delete_note`,
  `delete_folder(recursive)` (walk with the same rules as `holds_unknown`, markers included),
  `delete_attachment`, `sync_delete`; sum sizes first: over `TRASH_CAP` (512 MiB,
  `Config::trash_cap` for tests) → `413 too-large-for-trash` unless `permanent` (writers: the
  delete's own role). Store write is synchronous here (fail closed: no entry → no delete, 500).
- Each trashed file has a kind: `note`, `attachment`, `marker`, or `file` (anything else
  `sync_delete` removes, any type, outside the content roots too); the entry records its origin
  (`app` / `sync <target>`).
- UI vault routes like hist-2 (`/api/trash` in the `Need::Ui` list, `?vault=`, relayed):
  `GET /api/trash` → `{ entries: [{ id, kind, path, at, by, files, size }], next }`;
  `GET /api/trash/{entry}` → its files (`[{ path, kind, size, note }]`);
  `GET /api/trash/{entry}/files/{*path}` → a note's text, an attachment's bytes through
  `attachments::sniff` / `safe_headers`, a `file` as a download (`application/octet-stream`,
  `Content-Disposition: attachment`);
  `POST /api/trash/{entry}/restore` `{}` → `{ path, renamed }`: each file through the guards of
  the path that deleted it (app deletes: the create guards; sync deletes: `Vault::sync_write`'s),
  at its original path when free, else the item renamed before its extension (`name
  (restored).md`, `photo (restored).png`, folder `name (restored)`, then `(restored 2)` …; H4 b';
  reserved with `create_new`, never overwriting; a restored note keeps its history under the new
  path); `DELETE /api/trash/{entry}` and `POST /api/trash/empty` (`write`, H3 b).
- Deletes accept `permanent: true` (writers): `DELETE /api/notes/{id}`, `/api/folders/{path}`,
  `/api/attachments/{*path}` bodies (JSON `{}` today).
- Capability (maintainer 2026-12-17: here, not in hist-1): `/health` `history: true` (ADR-036
  § 11); `remote.rs` keeps it from the probe (table `remote`, column `history`, migration as
  `relink`), `/api/vaults` gives `server.history`.
- SSE `reason: "trash"` on every trash change (relayed by RS4 like any event).

### hist-4 — History panel (SPA)

- Note page: "History" in the note's menu (and palette "Show history"), a side panel (desktop) /
  bottom sheet (mobile): versions grouped by day, author name + via chip, relative time.
  Selecting one shows it read-only, with a toggle "Compare with current" (line diff,
  `utils/line-diff.ts`, a small Myers diff with Vitest table tests, no new dependency; notes over
  1 MiB show the text without a diff). Restore asks to confirm, sends the current
  `expectedContentHash` (the editor flushes first), then reloads the note. Owners: "Delete this
  version" and "Clear history" (confirm, H8 b).
- Settings → Vault → History: retention select (30 / 90 / 365 days / Unlimited / custom), owner only.
- A remote vault whose `server.history` is not `true` shows no History entry (ADR-036 § 11).
- i18n EN + FR, DESIGN.md tokens; not in the prototype → app-only e2e (`e2e/parity/history.spec.ts`,
  target guard as AGENTS.md) and `cda-design-loop`.

### hist-5 — Recently deleted (SPA) and wrap-up

- Sidebar footer "Recently deleted" (and palette) → `pages/v/[vault]/trash.vue`: entries newest
  first (kind icon, path, who, when, files / size), preview (a note's text, an image), Restore
  (a toast names the landing path, "restored as …" when renamed), Delete permanently and Empty
  (writers, confirm). The tree's delete confirm says the item goes to Recently deleted and
  handles `413 too-large-for-trash` ("Delete permanently", second confirm; hidden for `read`).
  A remote vault whose `server.history` is not `true` has no Recently deleted entry and keeps
  today's "cannot be undone" confirm (ADR-036 § 11). A `file` entry previews as a download.
- `apps/docs/guide/history.md` (EN), root `AGENTS.md` paragraph, ADR-036 `accepted`, PRD-054
  `shipped`, `CHANGELOG.md`.

### hist-6 — agent tools (server + CLI)

- `agent.rs` / `mcp.rs`: `list_versions { id, before?, limit? }` (read scope) and `restore_version
  { id, version, expectedContentHash }` (write scope), same schemas on MCP and `/api/agent/*`
  (`GET /api/agent/versions?id=<note>&before=&limit=`, `POST
  /api/agent/versions/{version}/restore`: no suffix after the `{*id}` catch-all), calling hist-2's
  `history.rs` functions; answers ≤ 1 MiB like the other tools; relayed for a `<server>~<vault>`
  token (`proxied_route`); `/health` `agentApi` bumped, `agent::AGENT_API` too.
- `cli.rs`: `fluffmind note history <id>` and `fluffmind note restore <id> <version> --expect
  <hash>` (exit codes as `note write`). Outbox (agents-7): a restore that meets an outage is kept
  with its `version` and base hash, no text; replay resends it as is; a 409 on replay is reported
  (`note restore` `conflict`) and the entry dropped (nothing lost: the version stays in the store);
  `outbox apply --git|--local` refuses a restore entry (exit 2 `needs-server`).
- `skills/fluffmind/SKILL.md` and `apps/docs/guide/agents.md` list the two commands.

## Tasks

- [ ] hist-1 [[../board/history-1-store|history-1-store]] (after snap-1 #364)
- [ ] hist-2 [[../board/history-2-api-restore|history-2-api-restore]] (after hist-1)
- [ ] hist-3 [[../board/history-3-trash-api|history-3-trash-api]] (after hist-1)
- [ ] hist-4 [[../board/history-4-history-ui|history-4-history-ui]] (after hist-2, hist-3: the `history` flag)
- [ ] hist-5 [[../board/history-5-trash-ui|history-5-trash-ui]] (after hist-3, hist-4)
- [ ] hist-6 [[../board/history-6-agent-tools|history-6-agent-tools]] (after hist-2)

## Gaps (answered by the maintainer 2026-12-17)

H1 a (notes, folders, lone attachments) · H2 a (512 MiB cap, then Delete permanently) · H3 b
(writers also delete permanently and empty; owners set retention) · H4 b' (original path when free,
else auto-rename `name (restored).md`, no dialog) · H5 a (outside edits stored lazily) · H6 a (remote
vaults relayed) · H7 b (agent tools in v1: hist-6) · H8 b (owners delete a version / clear a note's
history in v1). Detail: PRD-054 § Decisions.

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

- [ ] `tests/history.rs`: sessions with test durations → one version per author session, ten
      autosaves in one session → one version, no `outside`; Alice then Bob on one note → Alice's
      text as her version, Bob's as his; outside edit then app save → `outside` version first;
      a note written then moved (alone, in a folder) in one session → its version at the new path; move keeps history; restore = new version with
      `label`, 409 on a stale hash; retention prunes but keeps a live note's latest; two vault
      entries on one id but other folders do not share history.
- [ ] Trash: each delete route → an entry with the bytes; folder restore with attachments; taken
      path → `(restored)` then `(restored 2)`, an image `photo (restored).png`; cap 413 and
      `permanent` (writer yes, read no); sync delete of a non-note file outside the content roots →
      a `file` entry, restored through the sync guards; retention keeps a trashed note's versions.
- [ ] `/health` `history`, `remote` column, `/api/vaults` `server.history` (`tests/remotes.rs`).
- [ ] Delete a version / clear history (owner only, blobs gone); agent tools on MCP, REST, CLI
      (`tests/history.rs`, `tests/cli.rs`, scopes).
- [ ] Route tables (`tests/solo_lock.rs`, `tests/team_mode.rs`): roles, device rows, relayed
      (`tests/remote_proxy.rs`).
- [ ] Vitest: `line-diff.ts` table, panel helpers; app-only e2e `history.spec.ts`, `trash.spec.ts`.

## Verification

- [ ] `mise exec -- cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm run parity`, `pnpm run test:parity` (app)
- [ ] `cda-design-loop` on hist-4 and hist-5
- [ ] Update foam / ADR if a new decision was made
