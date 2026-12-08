---
title: "feat(server): device sign-in (bearer session of kind device) and API version on /health"
status: backlog
priority: P1
updated: 2026-12-08
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 6–7 ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 3, 8. Remote side only: no
local registry, no proxy, no UI. Stays `backlog` until the owner answers PRD-045 § 9 and
accepts ADR-025 (epic gate).

## Goal

Any v2 server can hand a signed-in app a revocable per-device bearer credential, scoped to the UI
vault routes, through its existing `/login` and limiters.

## Scope

- Migration: `session` gains `kind` (`browser` default | `device`) and `label`.
- `POST /login` (solo `{ secret }`, team `{ email, password }`) accepts an optional
  `device: "<name>"` (≤ 100 characters): same limiter keys, lockout and global ceiling, same
  `create_session_if` hash check; answers `200 { token: "fm_device_…", api, version }` with **no**
  `Set-Cookie`. Device rows: 90 days idle expiry, renewed when `last_seen_at` is refreshed.
- `gate`: an `Authorization: Bearer fm_device_…` that matches a live `device` row stands for that
  session (owner in solo, the account in team mode; disabled account → 403). Allowed classes:
  the UI vault routes (`Need::Ui`), `/api/vaults/{v}/prefs/pins`, `/api/vaults`, `/api/session`,
  `/logout`. Everything else (admin, `/api/lock`, account, sessions, agent tokens, invitations,
  grants, GitHub, `/core/v1/*`, `/api/mcp`, `/api/agent/*`, pages) → 403. A cookie never opens a
  device row; a device bearer never opens a page.
- `POST /logout` with a device bearer ends that row only.
- `/health` → `{ ok: true, api: 1, signIn: "email-password" | "password" | "pin" | "none" }`
  (`REMOTE_API` constant next to the proxied-route allowlist of ADR-025).
- Team `GET /api/sessions` lists device rows with their label (UI-9 Settings → Sessions shows
  them; one string "App on <label>", EN/FR).

## Acceptance

- [ ] Device login works in solo password, solo PIN (loopback) and team mode; a wrong secret
      counts on the same limiter as the browser login (shared lockout, `attemptsLeft`,
      `retryAfter`, 429).
- [ ] Every revoke path ends device rows: `POST /logout` (bearer), team revoke-all, admin
      `…/sign-out`, disabled account, team password change, solo `PUT /api/lock` and
      `set-pin|set-password`.
- [ ] `/health` shape and `api = 1`.
- [ ] Clippy, fmt, `cargo test`, `pnpm run parity` clean.

## Guard tests

- `tests/solo_lock.rs` + `tests/team_mode.rs`: route-table rows for the device bearer (each
  allowed class 2xx, each refused class 403, an admin account's device bearer still 403 on
  `/api/admin/*`).
- Device login answers no `Set-Cookie`; a device token sent as the `fm_session` cookie is refused;
  the core token and agent tokens are not device credentials.
- Limiter: 5 failed device logins lock out the browser login for the same account/client.
- Revoke matrix above, one assertion each (the next device call → 401).
- Expiry: a row idle past 90 days → 401 (clock injected).
