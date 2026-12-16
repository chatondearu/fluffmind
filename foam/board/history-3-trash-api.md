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
F9; H1–H4 drafted with **a**) · ADR [[../decisions/ADR-036-version-store|ADR-036]] § 6, 7 · Plan
[[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-3. Size L.

## Goal

No delete through FluffMind loses data: its files go to a per-vault trash first, restorable.

## Scope

- One capture in `vault.rs` used by `delete_note`, recursive `delete_folder`, `delete_attachment`,
  `sync_delete`: sizes summed first, cap 512 MiB (`Config::trash_cap`) → `413
  too-large-for-trash` unless `permanent: true` (owner); store write before removal (fail closed).
- `GET /api/vaults/{vault}/trash`, `GET …/trash/{id}`, `GET …/trash/{id}/files/{*path}`
  (attachments through `attachments::sniff` / `safe_headers`), `POST …/trash/{id}/restore`
  `{ path? }` (`write`; folders recreated, 409 `exists`, vault guards), `DELETE …/trash/{id}` and
  `POST …/trash/empty` (`owner`).
- Restored notes get their versions back; SSE `reason: "trash"`; route-table and relay rows.

## Acceptance

- [ ] Each delete route (note, folder with notes + images, attachment, sync delete) → one entry
      with the exact bytes; the files are gone from the vault.
- [ ] Restore puts them back (folder markers included), with the note's history; a taken path →
      409 `exists`, nothing written; another `path` works.
- [ ] Over the cap: 413; `permanent: true` by an owner deletes without an entry; by a writer 403.
- [ ] Delete permanently / Empty (owners) remove entries; retention prunes old entries.
- [ ] A store failure refuses the delete (nothing removed).
- [ ] Route tables, relay, `tests/history.rs` (trash cases); fmt / clippy / test green.
