---
title: "feat(core): solo lock with PIN or master password, SQLite sessions"
status: in-progress
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door]
---

Slice R4b of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

A solo owner can lock their instance with a PIN (loopback only) or a master password; sessions live in `fluffmind.db` (SQLite, created and migrated at start).

## Acceptance

- [ ] `fluffmind set-pin` / `set-password` write an argon2id hash to `fluffmind.toml`; on a container, `FLUFFMIND_ADMIN_PASSWORD` sets it on first start; login page + `HttpOnly` session cookie.
- [ ] Route-table test: every route except `/health` and login returns 401 without a session.
- [ ] 5 wrong PINs → lockout with increasing delay (test); login rate-limited per client.
- [ ] `pin` + non-loopback bind → refuses to start with a clear message: a PIN is loopback-only, a LAN or VPS bind needs a password (owner decision 5).
