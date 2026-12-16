---
title: "feat(server): version store (history.db), shared session clock, retention"
status: ready
priority: P1
updated: 2026-12-16
github_issue: 369
blocked_by:
  - 364
---

Epic: [[epic-note-history]] · PRD [[../prd/PRD-054-note-history-and-trash|PRD-054]] (QH1, QH2,
QH5, F1–F3, F8) · ADR [[../decisions/ADR-036-version-store|ADR-036]] § 1–5, 8 · Plan
[[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-1. Size L.

Blocked by snap-1 ([[git-attribution-1-server]], #364): it ships the actor on every event, the
per-author idle clock and the identity this card reuses. Do not edit PRD-053's docs.

## Goal

Every open vault stores a version of each note an author touched when that author's session ends,
in `<data dir>/history.db`, with a per-vault retention.

## Scope

- `history.rs`: store task + channel, migrations, tables (ADR-036 § 1, `note.written_*`,
  `pending`), `Config::history_db`.
- `session.rs`: snap-1's per-author clock moved out of `snapshot.rs`, for every vault; on an
  author's session end it tells the snapshotter and the history; shutdown ends every session.
- `vault.rs` write paths (`save_note`, `write_note`, `patch_note_file`, relink swaps, `sync_write`)
  send the replaced bytes, new hash and actor; the store classifies them per ADR-036 § 4
  (autosaves add nothing; another author's unversioned text → their version; else `outside` /
  `sync <target>`, H5 a).
- `moved` → note paths follow (folders by prefix, `Vault::fold`); `pending` keyed by note.
- `/health` `history: true`, kept in `remote.history`, `/api/vaults` `server.history`
  (ADR-036 § 11).
- `history_days` vault field, `GET|PUT /api/vaults/{vault}/history/settings` (owner PUT), prune at
  start + hourly, blob GC, incremental vacuum. Route-table rows.

## Acceptance

- [ ] Two sessions of one author on a note → two versions; ten autosaves in one session → one
      version and no `outside` one; Alice then Bob on one note → Alice's text as her version,
      Bob's as his (author name = ADR-035 identity, `via` set); no version when the text did not
      change.
- [ ] An edit outside FluffMind, then an app save → an `outside` version before the new one.
- [ ] A note moved (alone or with its folder) keeps its versions; written then moved within one
      session → its version at the new path.
- [ ] Prune keeps the versions of a note a live trash entry holds.
- [ ] `/health` `history: true`; a remote's probe stores it (`tests/remotes.rs`).
- [ ] Retention: default 30 days with Git / GitHub, unlimited without; `history_days` set by an
      owner; prune keeps a live note's latest version; a vault id re-added on another folder starts
      a new history.
- [ ] A save never waits on the store (a store error logs, the save answers 200).
- [ ] snap-1's snapshot tests still green; `cargo fmt --check`, `clippy -D warnings`, `cargo test`,
      `pnpm run parity` green.
