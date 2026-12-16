---
title: "feat(server): note history API and restore"
status: ready
priority: P1
updated: 2026-12-16
github_issue: 370
blocked_by:
  - history-1-store
---

Epic: [[epic-note-history]] · PRD [[../prd/PRD-054-note-history-and-trash|PRD-054]] (QH4, H8 b, F4, F7b, F9)
· ADR [[../decisions/ADR-036-version-store|ADR-036]] § 7, 9 · Plan
[[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-2. Size M.

## Goal

The app can list a note's versions, read one and restore it as a new write by the restorer.

## Scope

- `GET /api/vaults/{vault}/notes/{*id}/history?before=&limit=` (`read`, ≤ 100 a page).
- `GET …/history/{version}` (`read`, text ≤ 16 MiB).
- `POST …/history/{version}/restore` `{ expectedContentHash }` (`write`): ends the caller's session
  on the note, `Vault::write_note`, stores the result with `label`; 409 `conflict` / `gone`.
- `DELETE …/history/{version}` and `DELETE …/history` (clear a note's history; `owner`, H8 b).
- List / read / restore as `history.rs` functions, reused by [[history-6-agent-tools]].
- `server.rs::need` classes, `proxied_route` (relayed to a remote vault, H6 a), device rows.

## Acceptance

- [ ] List newest first with author / via / label; pagination; 404 for an unknown note or version.
- [ ] Restore writes the version's text, emits `changed`, appears as a new version labelled
      restored, attributed to the caller; a stale hash → 409; a `read` member → 403.
- [ ] No Git command runs on a restore (the next snapshot commits it).
- [ ] An owner deletes one version / clears a note's history (blobs no longer referenced gone);
      a writer → 403.
- [ ] Rows in `tests/solo_lock.rs`, `tests/team_mode.rs`; relay in `tests/remote_proxy.rs`;
      `tests/history.rs`; fmt / clippy / test green.
