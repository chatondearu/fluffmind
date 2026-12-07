---
title: "feat(core): per-user preferences store (pinned notes first)"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4b-solo-lock, rust-core-r5a-team-mode]
---

Slice R5c of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **S–M**). Epic: [[epic-rust-core]]. Needed by [[ui-redesign-3-app-shell]] (Pinned section).

## Goal

Owner decision 2026-12-07 ([[../../prd/PRD-044-ui-redesign|PRD-044]] decision 4): pinned notes are **per user**, not shared through `fluffmind.toml` or the notes. The Rust core stores small per-user preferences, pinned notes first.

## Acceptance

- [ ] A table in the SQLite store introduced by R4b (`fluffmind.db`, migrated at start), keyed by user and vault: pinned note ids in order (room for later preference keys, no other key in this slice).
- [ ] Solo modes (`none` / `pin` / `password`): one implicit local user owns the preferences. Team mode (`users`, R5a): one set per account; forward-auth (R5b) maps to the same user.
- [ ] Routes under the session (e.g. `GET|PUT /api/v/{vault}/prefs/pins`): a user reads and writes only their own pins, only on vaults they can read (role check from R5a); 401 without a session.
- [ ] Tests: two users pin different notes on one vault and each sees only their own; a user without a grant on the vault gets 403; a pinned note that is renamed or deleted is updated or dropped from the list (no dangling id returned).
- [ ] `migrate-from-v1` (R7) needs nothing: v1 has no pins.
