---
title: "feat(core): solo lock with PIN or master password, SQLite sessions"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door]
---

Slice R4b of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

A solo owner can lock their instance with a PIN (loopback only) or a master password; sessions live in `fluffmind.db` (SQLite, created and migrated at start).

## Acceptance

- [x] `fluffmind set-pin` / `set-password` write an argon2id hash to `fluffmind.toml`; on a container, `FLUFFMIND_ADMIN_PASSWORD` sets it on first start; login page + `HttpOnly` session cookie.
- [x] Route-table test: every route except `/health` and login returns 401 without a session.
- [x] 5 wrong PINs → lockout with increasing delay (test); login rate-limited per client.
- [x] `pin` + non-loopback bind → refuses to start with a clear message: a PIN is loopback-only, a LAN or VPS bind needs a password (owner decision 5).

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/176
- `auth.rs`: argon2id (crate defaults), `[auth] mode = "pin" | "password"` + `hash` in `fluffmind.toml` (only argon2id accepted). `set-pin`/`set-password` read the secret twice without echo, or one stdin line, never from argv. They also end every session. `FLUFFMIND_ADMIN_PASSWORD` applies only when no lock is saved yet (`config::start_lock`).
- Sessions: `fluffmind.db` in the data dir (now resolved also with `--vault`). It has a `schema_version` table and steps applied once, WAL mode, the token's SHA-256 as key, and 30-day expiry. Cookie `fm_session`: `HttpOnly; SameSite=Strict; Path=/`, plus `Secure` off loopback (so a LAN/VPS bind needs HTTPS). The worker spec chose `Strict` over PRD-043's `Lax`.
- Gate: `/health` and `/login` are public; everything else needs a session or the core bearer. A page `GET` gets the binary's own lock page (401: `lock.html`, EN/FR by `Accept-Language`, tokens from the prototype `tokens.css`), so neither the SPA nor its assets load before unlock. A password lock drops the loopback `Host` guard; a PIN keeps it.
- Lockout: 5 failures → 30 s, doubling to 1 h, 429 + `Retry-After`. PIN: one shared counter. Password: per peer address, IPv6 by its /64 (behind a proxy, shared, until R5b). Global ceiling: 20 failures a minute from all clients pause every login until the minute clears (also caps argon2id work). An attempt is counted before its argon2id check (taken back on success), so the check runs outside the limiter mutex and parallel guesses still get 5 checks and no more (test).
- Files: data dir 0700, `fluffmind.toml` (written via a 0600 temp file) and `fluffmind.db` (+ `-wal`/`-shm`) 0600; `serve` tightens looser ones on start with a log line (unix test).
- Each login re-reads the hash from `fluffmind.toml`: a new PIN/password set while running applies at once (sessions were already revoked by the CLI). A switch between PIN and password, or an unreadable file, refuses logins (503) until a restart.
- The `fm_session` cookie is stripped from requests proxied to `FLUFFMIND_LEGACY_URL`.
- R4a review items folded in: `spa.rs` refuses `.map` files and adds woff/jpg/jpeg/wasm; a test checks `/api/*` and the SPA are token-gated.
- Known lows: an open `/api/events` stream outlives a logout (or a revoke) until it reconnects.
- Deferred: `cda-design-loop` screenshots of the lock page (no browser in the worker); lock/logout button and 401 handling in the SPA (UI epic).
