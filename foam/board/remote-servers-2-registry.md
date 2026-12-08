---
title: "feat(server): remote server registry and sign-in from the local binary"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [remote-servers-1-device-login]
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 6–7 a–d, g ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 4–6, 8. Local side, no proxy
of vault routes yet, no UI.

PR: https://github.com/chatondearu/fluffmind/pull/211

## Goal

A solo loopback instance can register, sign in to, list, rename and remove remote servers, holding
one device credential each, over a hardened HTTP client.

## Scope

- `remote.rs`: one `reqwest` 0.13 client per remote: certificates by `rustls-platform-verifier`
  (reqwest's default, the OS trust store; no invalid-certificate switch),
  `redirect::Policy::none()`, the limits of ADR-025 § 6. Origin parsing: scheme + host + port;
  `https`, or `http` to a literal loopback IP (`127.0.0.0/8`, `::1`); the name `localhost` is
  refused; no path, user info, query or fragment.
- Table `remote` in the local `fluffmind.db`: `id` (vault-id rules), `name`, `origin` (unique),
  `account` (email or null), `token`, `api`, `status`, `checked_at`, `vaults` (last list: id,
  name, role — metadata only, PRD-045 Q1; refreshed by every successful probe).
- Routes (owner only). **Off (404)** on a team-mode, non-loopback, `FLUFFMIND_ALLOW_OPEN=1` or
  `[forward_auth]` instance (Q8; review of #211: a proxy on the same host binds loopback too). On
  every other instance they answer 403 to a non-loopback `Host` (whatever the lock: the
  open-instance Host check alone is not enough), to `Sec-Fetch-Site: cross-site` and to a
  request carrying `Forwarded` or `X-Forwarded-For`.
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
  `signed-out` (401: token deleted) / `incompatible` (`api` differs). Any probe 401 drops the
  local token, a basic-auth proxy's in front of the remote included; the remote's device row
  then stays live until its idle expiry or a revoke there (ADR-025 § 7).
- A credential the remote answered but this instance does not keep (another `api`, no
  `fm_device_` prefix, a row added or removed meanwhile) is signed out of the remote at once
  (best effort).
- Docs note (README, data dir section): the local `fluffmind.db` now holds remote credentials in
  plain; a copy or backup of the data dir opens those servers until the device is revoked there.

## Acceptance

- [x] Add, list, rename, sign in again and remove work against a second in-process instance in
      solo password, solo PIN (loopback IP origin) and team mode.
- [x] `fluffmind.db` holds the token; no answer, log line or error message contains it or the
      secret.
- [x] Clippy, fmt, `cargo test`, `pnpm run parity` clean.

## Guard tests

- Origin validation table: `http://example.org`, `http://localhost:8788`, `http://192.168.1.2`
  refused; `http://127.0.0.1:8788`, `http://127.0.0.2:1`, `http://[::1]:1` accepted;
  `https://u:p@host` / `https://host/path` / `ftp://…` refused.
- A remote answering 302 to another host is never followed (the other host gets no request).
- A remote with a certificate the OS does not trust is refused.
- A response over 32 MiB and a call over 30 s are cut; the remote shows `offline`.
- `api` mismatch → `incompatible`, no login attempted.
- Open remote (`signIn: none`) refused with its message.
- Local side: `Host: evil.example` → 403 on `/api/remotes` on an open loopback instance and on a
  PIN-locked one with a valid session; `Sec-Fetch-Site: cross-site` → 403; an `ALLOW_OPEN`
  instance → 404.
- `/api/remotes*` rows in `tests/solo_lock.rs` (locked instance: session needed) and 404 in
  `tests/team_mode.rs` and on a non-loopback solo instance.
