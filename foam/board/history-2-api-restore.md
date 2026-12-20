---
title: "feat(server): note history API and restore"
status: in-progress
priority: P1
updated: 2026-12-20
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

UI vault routes (ADR-036 § 9): `/api/history` joins the `Need::Ui` list (GET `read`, others
`write`, vault from `?vault=`, device credentials and the remote relay follow, H6 a).

- `GET /api/history?id=<note>&before=&limit=` (≤ 100 a page); `GET /api/history/{version}` (text
  ≤ 16 MiB; another vault's version → 404).
- `POST /api/history/{version}/restore` `{ expectedContentHash }`: `Vault::write_note` by the
  caller (another author's unversioned text kept first, ADR-036 § 4), result stored as the
  caller's version with `label`; 409 `conflict` / `gone`.
- `DELETE /api/history/{version}` and `DELETE /api/history?id=<note>` (clear): owner role checked
  in the handler (H8 b).
- List / read / restore as `history.rs` functions, reused by [[history-6-agent-tools]].

## Acceptance

- [ ] List newest first with author / via / label; pagination; 404 for an unknown note or version.
- [ ] Restore writes the version's text, emits `changed`, appears as a new version labelled
      restored, attributed to the caller; a stale hash → 409; a `read` member or device → 403;
      Bob restoring during Alice's open session keeps Alice's text as her version.
- [ ] No Git command runs on a restore (the next snapshot commits it).
- [ ] An owner deletes one version / clears a note's history (blobs no longer referenced gone);
      a writer → 403.
- [ ] Rows in `tests/solo_lock.rs`, `tests/team_mode.rs`; relay in `tests/remote_proxy.rs`;
      `tests/history.rs`; fmt / clippy / test green.
