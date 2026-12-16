# ADR-036 — A per-instance version store and trash in `history.db`

- **Status**: proposed (decisions by the maintainer 2026-12-16, [[../prd/PRD-054-note-history-and-trash|PRD-054]] § Decisions; accepted when history-1 ships)
- **Date**: 2026-12-16
- **Tags**: #architecture #storage #history
- **PRD / plan**: [[../prd/PRD-054-note-history-and-trash|PRD-054]], [[../plans/PLAN-054-note-history-and-trash|PLAN-054]]
- **Amends**: [[ADR-021-rust-core-single-binary|ADR-021]] § 6 (one SQLite file in the data dir →
  two: `fluffmind.db` for accounts and settings, `history.db` for note versions and the trash)
- **Builds on**: [[ADR-035-snapshot-attribution|ADR-035]] § 1, 4, 5 (actor, per-author session,
  identity)
- **Unaffected**: [[ADR-021-rust-core-single-binary|ADR-021]] § 3–4 (saves write the file only,
  Git stays an optional snapshot), [[ADR-028-link-rewrite-on-move|ADR-028]] (move job),
  [[ADR-031-modules-and-sync-engine|ADR-031]] (sync engine, its state tables)

## Context

PRD-054 asks for note versions on every vault, Git or not (QH1 b), one per editing session of each
author (QH2 a, the session of PRD-053), a per-vault trash (QH3 a), restores as ordinary writes
(QH4 a) and a retention per vault (QH5). Git cannot be the store (vaults without Git, and Git
vaults commit later and differently). The vault folder cannot hold it either: anything there is
synced, snapshotted and shown to other tools.

## Decision

1. **Store: `<data dir>/history.db`**, a second SQLite file next to `fluffmind.db` (same
   `schema_version` migration pattern, WAL, 0600 like `fluffmind.db*`). Separate because it grows
   with content while `fluffmind.db` holds small, hot rows; it can be pruned, vacuumed, backed up
   or deleted on its own (losing history never loses a note). Tables:
   - `blob (hash TEXT PRIMARY KEY, size, data BLOB)`: content-addressed (SHA-256 of the bytes),
     stored once whatever the number of versions or trash entries naming it; uncompressed
     (shortcut: compress when a store passes a size that hurts, measured first).
   - `vault (id, vault_id, root)`: a vault is its id **and** its canonical folder, so a vault
     entry removed then re-added on another folder starts a new history.
   - `note (id, vault, path, deleted)`: a stable note key; `path` follows ADR-028 `moved` events.
   - `version (id, note, at, author_user, author_name, via, hash, size, label)`: `author_user`
     `NULL` = solo owner or none (`via` says which); `author_name` is ADR-035 § 5's identity,
     resolved when the version is stored (frozen like a commit's author); `via` = `web`,
     `agent <token>`, `device <label>`, `outside`, `sync <target>`; `label` = `restored <version>`.
   - `trash (id, vault, kind, path, at, by_user, by_name, via, files, size)` and `trash_file
     (trash, path, hash, note)`: one entry per delete; a deleted note keeps its `note` row
     (`deleted = 1`) and so its versions.
2. **One session clock for snapshots and history.** ADR-035 § 4's per-author idle clock (5 min
   reset by each write; after 1 h of activity, the first 30 s pause) moves out of `snapshot.rs`
   into a shared `session.rs`, per vault, keyed by author, fed by `AppState::send_quiet` with the
   event's actor. It exists for every vault (not only Git ones) and tells each subscriber when an
   author's session ends: the snapshotter commits that author's group, the history stores a version
   of each note that author touched. Shutdown ends every session (ADR-035's drain).
3. **A version is the file at the end of a session.** On a session end, each touched note's file
   is read (the vault's guards, `O_NOFOLLOW`) and stored as a version when its hash differs from
   the note's last version. Two authors on one note each get a version at their own session end.
4. **Baseline and outside changes.** An app write of a note (save, agent write, link rewrite,
   restore) hands the bytes it replaces to the store; they are stored first, author none, when
   they differ from the note's last version: via `outside` (first sight of the note, or an edit
   outside FluffMind), or `sync <target>` for `Vault::sync_write`. No watcher versions.
5. **Off the save path.** Store writes go to one store task per instance through a channel, after
   the file write and its event; the save answers without waiting for them. A store error is
   logged and never fails a save.
6. **Trash before delete.** `delete_note`, recursive `delete_folder`, `delete_attachment` and
   `sync_delete` read the files they remove (the folder delete's `holds_unknown` guarantee already
   limits it to notes, attachments and folder markers) and store one trash entry **before**
   removing anything, under the vault lock they already hold. A store failure refuses the delete
   (500); over the cap (512 MiB of files) the delete is `413 too-large-for-trash` unless the
   request says `permanent: true` (writers, PRD-054 H3 b). A crash between the two leaves an entry
   whose files still exist (a later restore lands under a `(restored)` name, § 7).
7. **Restores are writes.** A version restore is `Vault::write_note` with the caller's
   `expectedContentHash`, by the caller's actor; it ends the caller's open session on that note
   first and stores the result at once with `label`. A trash restore recreates the files with
   `create_new` under the vault lock and the vault guards: at the original path when free (missing
   folders made), else at `name (restored).md` / folder `name (restored)`, then `(restored 2)`, …
   (PRD-054 H4 b'; the first free name, reserved with `create_new`, never overwriting), reattaches the note rows and emits the usual events.
   Nothing touches Git history; the next snapshot commits the restore like any change.
8. **Retention.** `history_days` on the vault entry (`0` = unlimited; absent = 30 when the vault
   has Git snapshots or GitHub, else unlimited). A prune at start and every hour drops older
   versions (never a live note's latest) and older trash entries, then unreferenced blobs, then
   runs an incremental vacuum.
9. **Routes** belong to `api.rs` / a `history.rs` module under `/api/vaults/{vault}/…`, each with a
   `server.rs::need` class (read / write / owner per PRD-054 F9) and rows in `tests/solo_lock.rs`
   and `tests/team_mode.rs`; they are `path_vault` routes relayed to a remote vault
   (`proxied_route`), so a remote vault's history is the remote's own. Owners delete one version
   or clear a note's history (rows, then unreferenced blobs at once; PRD-054 H8 b).
10. **Agents** (PRD-054 H7 b): `list_versions` and `restore_version` join the agent tools (MCP,
   `/api/agent/*`, the CLI) with the same scopes and the same code as the app's routes; the agent
   API version goes up so the CLI can refuse an older server.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Build history from Git | Vaults without Git have none (QH1 b); commits group authors and land later. |
| Tables in `fluffmind.db` | Content bloats the accounts / sessions file; one vacuum or backup for both. |
| Files under `<data dir>/history/<vault>/…` | Many small files, no transaction between a version row and its bytes, harder pruning. |
| A `.fluffmind/history` folder in the vault | Synced, snapshotted and seen by other tools; leaks deleted content into Git. |
| A version per save | Noise; the editor's undo is the fine-grained history (QH2 a). |
| Watcher-driven versions | A `git pull` or a sync would flood the store; outside edits are caught at the next app write (§ 4). |
| A second idle clock for history | Two notions of "session" for one user; the PRD asks for the same rule (QH2 a). |

## Consequences

- **Positive**: every vault gets history and a trash; no Git knowledge needed; restore is safe
  (conditional write, Git untouched).
- **Negative**: the data dir grows with content (unlimited without Git by default); an instance's
  history does not travel with the folder (another instance on the same folder starts empty);
  edits made while FluffMind is not running are folded into one `outside` version.
- **Constraint**: a new delete path must go through the trash capture; a new write path must hand
  the replaced bytes to the store and emit its event with an actor; `history.db` is never inside a
  vault folder.

## References

- `crates/fluffmind-server/src/vault.rs`, `server.rs` (`send_quiet`), `snapshot.rs`, `auth.rs`
  (`migrate`)
- [[../board/epic-note-history|epic-note-history]]
