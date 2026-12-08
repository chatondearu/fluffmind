---
title: "feat(server): remote server registry and sign-in from the local binary"
status: backlog
priority: P1
updated: 2026-12-08
blocked_by: [remote-servers-1-device-login]
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 6–7 a–d, g ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 4–6, 8. Local side, no proxy
of vault routes yet, no UI.

## Goal

A solo loopback instance can register, sign in to, list, rename and remove remote servers, holding
one device credential each, over a hardened HTTP client.

## Scope

- `remote.rs`: one `reqwest` client (rustls, web PKI roots, `redirect::Policy::none()`, limits of
  ADR-025 § 6) per remote; origin parsing (scheme + host + port; `https` or a literal loopback
  host over `http`; no path, user info, query or fragment).
- Table `remote` in the local `fluffmind.db`: `id` (vault-id rules), `name`, `origin` (unique),
  `account` (email or null), `token`, `api`, `vaults` (last list: id, name, role — metadata only,
  per PRD-045 Q1), `status`, `checked_at`.
- Routes (owner only; 404 on a team-mode or non-loopback instance):
  - `GET /api/remotes` → `[{ id, name, origin, account, status, api }]` (never the token).
  - `POST /api/remotes` `{ url, name?, email?, secret }`: `GET <origin>/health` (must be
    FluffMind, same `api`, `signIn` ≠ `none`; a 3xx or HTML → "SSO proxy in front, not supported"),
    then `POST <origin>/login` with `device = "FluffMind app on <hostname>"`; stores the token.
    The secret is dropped from memory after the call (zeroized), never logged.
  - `POST /api/remotes/{id}/sign-in` `{ email?, secret }`: new credential after `signed-out`.
  - `PATCH /api/remotes/{id}` `{ name }`; `DELETE /api/remotes/{id}`: best-effort
    `POST <origin>/logout` with the bearer (5 s), then delete the row.
- Remote login answers pass through to the SPA as data: wrong secret → 401 with `attemptsLeft`,
  lockout → 429 with `retryAfter` (the local server never retries a sign-in by itself).
- Status probe (`GET <origin>/api/vaults` with the bearer, 5 s): `online` / `offline` /
  `signed-out` (401: token deleted) / `incompatible` (`api` differs).

## Acceptance

- [ ] Add, list, rename, sign in again and remove work against a second in-process instance in
      solo password, solo PIN (loopback origin) and team mode.
- [ ] `fluffmind.db` holds the token; no answer, log line or error message contains it or the
      secret.
- [ ] Clippy, fmt, `cargo test`, `pnpm run parity` clean.

## Guard tests

- Origin validation table: `http://example.org` refused, `http://127.0.0.1:8788` and
  `http://[::1]:1` accepted, `https://u:p@host` / `https://host/path` / `ftp://…` refused.
- A remote answering 302 to another host is never followed (the other host gets no request).
- A remote with a self-signed certificate is refused.
- A response over 32 MiB and a call over 30 s are cut; the remote shows `offline`.
- `api` mismatch → `incompatible`, no login attempted.
- Open remote (`signIn: none`) refused with its message.
- `/api/remotes*` rows in `tests/solo_lock.rs` (locked instance: session needed) and 404 in
  `tests/team_mode.rs` and on a non-loopback solo instance.
