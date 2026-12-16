---
title: "feat(server): Recently deleted (trash) on every delete, restore API"
status: ready
priority: P1
updated: 2026-12-16
github_issue: 371
blocked_by:
  - history-1-store
---

Epic: [[epic-note-history]] · PRD [[../prd/PRD-054-note-history-and-trash|PRD-054]] (QH3, F5–F7,
F9; H1 a, H2 a, H3 b, H4 b') · ADR [[../decisions/ADR-036-version-store|ADR-036]] § 6, 7 · Plan
[[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-3. Size L.

## Goal

No delete through FluffMind loses data: its files go to a per-vault trash first, restorable.

## Scope

- One capture in `vault.rs` used by `delete_note`, recursive `delete_folder`, `delete_attachment`,
  `sync_delete`: sizes summed first, cap 512 MiB (`Config::trash_cap`) → `413
  too-large-for-trash` unless `permanent: true` (writers); store write before removal (fail
  closed).
- `GET /api/vaults/{vault}/trash`, `GET …/trash/{id}`, `GET …/trash/{id}/files/{*path}`
  (attachments through `attachments::sniff` / `safe_headers`), `POST …/trash/{id}/restore` `{}`
  (`write`) → `{ path, renamed }`: the original path when free (folders recreated), else `name
  (restored).md` / folder `name (restored)`, then `(restored 2)` … (`create_new`, never
  overwriting; vault guards), `DELETE …/trash/{id}` and `POST …/trash/empty` (`write`).
- Restored notes get their versions back; SSE `reason: "trash"`; route-table and relay rows.

## Acceptance

- [ ] Each delete route (note, folder with notes + images, attachment, sync delete) → one entry
      with the exact bytes; the files are gone from the vault.
- [ ] Restore puts them back (folder markers included), with the note's history; a taken path →
      `name (restored).md`, a second time `name (restored 2).md`, nothing overwritten.
- [ ] Over the cap: 413; `permanent: true` by a writer deletes without an entry; by `read` 403.
- [ ] Delete permanently / Empty (writers; `read` 403) remove entries; retention prunes old ones.
- [ ] A store failure refuses the delete (nothing removed).
- [ ] Route tables, relay, `tests/history.rs` (trash cases); fmt / clippy / test green.
