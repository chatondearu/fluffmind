# ADR-036 — A per-instance version store and trash in `history.db`

- **Status**: accepted (decisions by the maintainer 2026-12-16, [[../prd/PRD-054-note-history-and-trash|PRD-054]] § Decisions; shipped with history-1 to history-6, 2026-12-22)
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
   - `note (id, vault, path, deleted, written_hash, written_by, written_via)`: a stable note key;
     `path` follows ADR-028 `moved` events (a folder move updates every path under it); the
     `written_*` columns name the last app write of the note (its hash and its actor), § 3–4.
   - `pending (author, note)`: the notes each author wrote in their open session (keyed by note
     key, so a move within a session keeps them).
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
3. **A version is the author's text at the end of their session.** On an author's session end,
   each note in their `pending` set whose `written_by` is still that author is read (the vault's
   guards, `O_NOFOLLOW`) and stored as their version when its hash differs from the note's last
   version. If the file no longer has `written_hash` (changed outside since), it is stored as an
   `outside` version instead (the author's last text is then not kept; an edge case).
4. **Every app write classifies the bytes it replaces.** An app write of a note (save, agent write,
   link rewrite, restore, `sync_write`) hands the store the bytes it replaces, the new hash and
   its actor. With `old` = the replaced bytes' hash:
   - `old` = the note's last version → nothing to keep;
   - `old` = `written_hash` and `written_by` is the same actor → the session goes on (autosaves
     add nothing);
   - `old` = `written_hash` and `written_by` is **another** actor → the replaced bytes are stored
     as that actor's version and the note leaves their `pending` set (two people on one note each
     keep their own text; a restore during someone else's session too);
   - otherwise (first sight of the note, an edit outside FluffMind) → stored, author none, via
     `outside` (`sync <target>` when the write is `Vault::sync_write`).
   Then `written_hash` / `written_by` / `written_via` take the new write's values and the note
   joins the actor's `pending` set. No watcher versions.
5. **Off the save path.** Store writes go to one store task per instance through a channel, after
   the file write and its event; the save answers without waiting for them. A store error is
   logged and never fails a save.
6. **Trash before delete.** `delete_note`, recursive `delete_folder`, `delete_attachment` and
   `sync_delete` read the files they remove (the folder delete's `holds_unknown` guarantee already
   limits it to notes, attachments and folder markers) and store one trash entry **before**
   removing anything, under the vault lock they already hold. A store failure refuses the delete
   (500); over the cap (512 MiB of files) the delete is `413 too-large-for-trash` unless the
   request says `permanent: true` (writers, PRD-054 H3 b). A crash between the two leaves an entry
   whose files still exist (a later restore lands under a `(restored)` name, § 7). Each trashed
   file has a kind: `note`, `attachment`, `marker` (a folder marker) or `file` (anything else
   `sync_delete` removes: any type, outside the content roots too).
7. **Restores are writes.** A version restore is `Vault::write_note` with the caller's
   `expectedContentHash`, by the caller's actor (§ 4 then keeps the replaced text if it was
   someone else's unversioned write) and stores the result at once as the caller's version with
   `label`. A trash restore recreates the files with `create_new` under the vault lock, through
   the guards of the path that deleted them: an entry from the app's deletes through the create
   guards (content roots), one from `sync_delete` through `Vault::sync_write`'s (containment, no
   symlink, no dot segment, content roots do not apply). Each file goes to its original path when
   free (missing folders made), else the item is renamed before its extension: `name (restored).md`,
   `photo (restored).png`, folder `name (restored)`, then `(restored 2)`, … (PRD-054 H4 b'; the
   first free name, reserved with `create_new`, never overwriting). It reattaches the note rows and
   emits the usual events. Nothing touches Git history; the next snapshot commits the restore like
   any change.
8. **Retention.** `history_days` on the vault entry (`0` = unlimited; absent = 30 when the vault
   has Git snapshots or GitHub, else unlimited). A prune at start and every hour drops older
   versions (never a live note's latest, never a version of a note a live trash entry holds) and
   older trash entries, then unreferenced blobs, then runs an incremental vacuum.
9. **Routes are UI vault routes** (`Need::Ui`, vault from `?vault=`, like `/api/notes`): the gate
   gives `read` to GET and `write` to other methods, a device credential opens them as its
   account, and `remote::proxy` relays them to a remote vault (its own store):
   - `GET /api/history?id=<note>&before=&limit=`, `GET /api/history/{version}`,
     `POST /api/history/{version}/restore`, `DELETE /api/history/{version}` and
     `DELETE /api/history?id=<note>` (clear);
   - `GET /api/trash`, `GET /api/trash/{entry}`, `GET /api/trash/{entry}/files/{*path}`,
     `POST /api/trash/{entry}/restore`, `DELETE /api/trash/{entry}`, `POST /api/trash/empty`.
   The two owner operations (delete a version, clear a note's history; PRD-054 H8 b) check the
   owner role in the handler (403 below it); a version or entry of another vault than `?vault=` is
   a 404. Retention is a vault-entry field, `PUT /api/vaults/{vault}/history/settings`
   (`Need::Vault(_, Owner)`, never relayed, like `PUT …/templates`). Rows in `tests/solo_lock.rs`
   and `tests/team_mode.rs`.
10. **Agents** (PRD-054 H7 b): `list_versions` and `restore_version` join the agent tools (MCP,
   `GET /api/agent/versions?id=`, `POST /api/agent/versions/{version}/restore`, the CLI) with the
   same scopes and the same `history.rs` code as the app's routes; the agent API version goes up so
   the CLI can refuse an older server.
11. **Capability.** `/health` says `history: true`; a remote's last probe keeps it (table `remote`,
   column `history`, like `relink`) and `/api/vaults` gives `server.history`. Without it the SPA
   hides History and Recently deleted for that vault and its delete confirm keeps today's
   "cannot be undone" wording.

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
