---
title: "feat(server): Recently deleted (trash) on every delete, restore API"
status: in-progress
priority: P1
updated: 2026-12-20
github_issue: 371
blocked_by:
  - history-1-store
---

Epic: [[epic-note-history]] · PRD [[../prd/PRD-054-note-history-and-trash|PRD-054]] (QH3, F5–F7,
F9, F6b; H1 a, H2 a, H3 b, H4 b') · ADR [[../decisions/ADR-036-version-store|ADR-036]] § 6, 7 · Plan
[[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-3. Size L.

## Goal

No delete through FluffMind loses data: its files go to a per-vault trash first, restorable.

## Scope

- One capture in `vault.rs` used by `delete_note`, recursive `delete_folder`, `delete_attachment`,
  `sync_delete`: sizes summed first, cap 512 MiB (`Config::trash_cap`) → `413
  too-large-for-trash` unless `permanent: true` (writers); store write before removal (fail
  closed).
- File kinds `note`, `attachment`, `marker`, `file` (anything else `sync_delete` removes, any
  type, outside the content roots too); entry origin `app` / `sync <target>`.
- UI vault routes (`/api/trash` in the `Need::Ui` list, `?vault=`, relayed; ADR-036 § 9):
  `GET /api/trash`, `GET /api/trash/{entry}`, `GET /api/trash/{entry}/files/{*path}` (attachments
  through `attachments::sniff` / `safe_headers`, a `file` as a download),
  `POST /api/trash/{entry}/restore` `{}` → `{ path, renamed }`: through the guards of the path that
  deleted it (app: create guards; sync: `sync_write`'s), the original path when free (folders
  recreated), else renamed before the extension (`name (restored).md`, `photo (restored).png`,
  folder `name (restored)`, then `(restored 2)` …; `create_new`, never overwriting),
  `DELETE /api/trash/{entry}` and `POST /api/trash/empty`.
- Capability (ADR-036 § 11; maintainer 2026-12-17, moved here from history-1): `/health`
  `history: true`, kept from a remote's probe (table `remote`, column `history`, migration as
  `relink`), `/api/vaults` `server.history`.
- Restored notes get their versions back; SSE `reason: "trash"`; route-table and relay rows.

## Acceptance

- [ ] Each delete route (note, folder with notes + images, attachment, sync delete) → one entry
      with the exact bytes; the files are gone from the vault.
- [ ] Restore puts them back (folder markers included), with the note's history; a taken path →
      `name (restored).md`, a second time `name (restored 2).md`, an image `photo (restored).png`,
      nothing overwritten.
- [ ] A sync delete of a non-note file outside the content roots → a `file` entry, previewed as a
      download, restored through the sync guards.
- [ ] Over the cap: 413; `permanent: true` by a writer deletes without an entry; by `read` 403.
- [ ] Delete permanently / Empty (writers; `read` 403) remove entries; retention prunes old ones.
- [ ] A store failure refuses the delete (nothing removed).
- [ ] `/health` `history: true`; a remote's probe stores it and `/api/vaults` gives
      `server.history` (`tests/remotes.rs`).
- [ ] Route tables, relay, `tests/history.rs` (trash cases); fmt / clippy / test green.
