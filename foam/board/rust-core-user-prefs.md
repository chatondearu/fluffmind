---
title: "feat(core): per-user preferences store (pinned notes first)"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4b-solo-lock, rust-core-r5a-team-mode]
---

Slice R5c of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **S–M**). Epic: [[epic-rust-core]]. Needed by [[ui-redesign-3-app-shell]] (Pinned section).

## Goal

Owner decision 2026-12-07 ([[../../prd/PRD-044-ui-redesign|PRD-044]] decision 4): pinned notes are **per user**, not shared through `fluffmind.toml` or the notes. The Rust core stores small per-user preferences, pinned notes first.

## Acceptance

- [x] A table in the SQLite store introduced by R4b (`fluffmind.db`, migrated at start), keyed by user and vault: pinned note ids in order (room for later preference keys, no other key in this slice).
- [x] Solo modes (`none` / `pin` / `password`): one implicit local user owns the preferences. Team mode (`users`, R5a): one set per account; forward-auth (R5b) maps to the same user.
- [x] Routes under the session (e.g. `GET|PUT /api/v/{vault}/prefs/pins`): a user reads and writes only their own pins, only on vaults they can read (role check from R5a); 401 without a session.
- [x] Tests: two users pin different notes on one vault and each sees only their own; a user without a grant on the vault gets 403; a pinned note that is renamed or deleted is updated or dropped from the list (no dangling id returned).
- [x] `migrate-from-v1` (R7) needs nothing: v1 has no pins.

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/181
- `prefs.rs`. Table `pref (user_id, vault, key, value)`, migration steps 10–11; `key = "pins"`, `value` a JSON array of note ids in order. A `NULL` user is the solo owner (as a solo session), unique on `(IFNULL(user_id, 0), vault, key)`; a team row dies with its account. A lock set later keeps the open instance's pins (same owner). An open instance (auth mode `none`) now opens `fluffmind.db` in its data dir too; a data dir it cannot write only turns the pins off (503, a warning at start).
- Route: `GET|PUT /api/vaults/{vault}/prefs/pins`, body and answer `{ "pins": ["id", …] }`, next to the vault's grants (`/api/vaults/{vault}/…`). The gate classifies exactly that path as `read` on the vault, for writes too (pinning changes no note); 403 without a grant, 401 without a session. The core's bearer token in team mode is no account: 403. A `PUT` keeps only ids of existing notes, once each, in order (at most 500); a `GET` drops ids whose note is gone (an edit outside the API).
- A rename or delete through either API (`/api/*` or `/core/v1/*`, notes or folders) moves or drops every user's pins on that vault (`AppState::pins_moved`); removing a vault entry (team admin) drops its pins with its grants.
- R5b review, folded in: `[forward_auth] header` also refuses `Content-Length`, `Transfer-Encoding`, `Connection` and `Origin`; an `X-Forwarded-For` entry with a port (`1.2.3.4:5678`, `[v6]:443`) or brackets counts as its address instead of stopping the walk.
