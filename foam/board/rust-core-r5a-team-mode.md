---
title: "feat(core): team mode with users, teams, vault grants and invitation links"
status: in-progress
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4b-solo-lock]
---

Slice R5a of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **L**). Epic: [[epic-rust-core]].

## Goal

A VPS runs in auth mode `users`: an admin manages users, teams and vault entries, grants `read`/`write`/`owner` per vault, and invites people by link (no email).

## Acceptance

- [ ] SQLite tables `user`, `team`, `team_member`, `grant`, `invitation`; first admin from `FLUFFMIND_ADMIN_PASSWORD`.
- [ ] Role matrix test: each role × each route class gives the expected 2xx/403; vault list filtered by grants.
- [ ] `GET /core/v1/events` sends only the events of the vaults the session is granted (per-vault event filter, from the R2b review; test).
- [ ] Invitation link: single use, expires, grants the team/vault it names (test).
- [ ] A disabled user's sessions stop working at once (test).
- [ ] Admin UI edits vault entries in `fluffmind.toml` (comments kept).
- [ ] VPS dry run from a blank Coolify: ≤ 3 steps to a logged-in admin with two vaults (steps written here).
