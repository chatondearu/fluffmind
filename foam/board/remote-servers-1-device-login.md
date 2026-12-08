---
title: "feat(server): device sign-in (bearer session of kind device) and API version on /health"
status: in-review
priority: P1
updated: 2026-12-08
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 6–7 ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 3, 8. Remote side only: no
local registry, no proxy, no UI except the remote's own device list (Q6). Owner decisions
Q1–Q8 (2026-12-08) are in PRD-045 § 9; ADR-025 is accepted.

PR: https://github.com/chatondearu/fluffmind/pull/206

## Goal

Any v2 server can hand a signed-in app a revocable per-device bearer credential, scoped to the UI
vault routes, through its existing `/login` and limiters.

## Scope

- Migration: `session` gains `kind` (`browser` default | `device`) and `label`.
- `POST /login` (solo `{ secret }`, team `{ email, password }`) accepts an optional
  `device: "<name>"` (≤ 100 characters): same limiter keys, lockout and global ceiling, same
  `create_session_if` hash check; answers `200 { token: "fm_device_…", api, version }` with **no**
  `Set-Cookie`. Device rows: 90 days idle expiry, renewed when `last_seen_at` is refreshed
  (Q4), and ended 1 year after sign-in whatever the use (Q7).
- `gate`: an `Authorization: Bearer fm_device_…` that matches a live `device` row stands for that
  session (owner in solo, the account in team mode). A disabled account's device → 401, like its
  cookie sessions (`Store::member` filters `disabled`), so the app shows "signed out". Allowed
  classes: the UI vault routes (`Need::Ui`), `/api/vaults/{v}/prefs/pins`, `/api/vaults`,
  `/api/session`, `/logout`. Everything else (admin, `/api/lock`, account, sessions, agent tokens,
  invitations, grants, GitHub, `/core/v1/*`, `/api/mcp`, `/api/agent/*`, pages) → 403. A cookie
  never opens a device row; a device bearer never opens a page.
  **New code in solo mode:** the solo gate never classifies routes today (`need` only feeds the
  team `authorize`); this card applies the device allowlist through `need` in both modes.
- **Revoke closes streams:** an open `/api/events` stream of a device ends at the next revoke tick
  once its row is gone. Today `delivery` (`server.rs`) returns `Send`/`Skip` for every non-team
  stream and never `End`, and a team stream ends only through `team.store.current(member)`: the
  stream remembers its session key and `delivery` checks that row in both modes. Every revoke path
  sends `state.revoked` (solo lock change included).
- `POST /logout` with a device bearer ends that row only.
- `/health` → `{ ok: true, api: 1, signIn: "email-password" | "password" | "pin" | "none" }`
  (`REMOTE_API` constant next to the proxied-route allowlist of ADR-025).
- Team `GET /api/sessions` lists device rows with their label (UI-9 Settings → Sessions shows
  them; one string "App on <label>", EN/FR).
- Solo device list (Q6): solo owner `GET /api/devices` (`{ id: public_id, label, createdAt, lastSeenAt }`,
  device rows only) and `DELETE /api/devices/{id}`, listed in the remote's Settings → Security
  (i18n EN/FR, `DESIGN.md` tokens).

## Acceptance

- [ ] Device login works in solo password, solo PIN (loopback) and team mode; a wrong secret
      counts on the same limiter as the browser login (shared lockout, `attemptsLeft`,
      `retryAfter`, 429).
- [ ] Every revoke path ends device rows **and their open event streams**: `POST /logout`
      (bearer), team revoke-all, team `DELETE /api/sessions/{id}`, admin `…/sign-out`, disabled
      account, team password change, a used set-password link (team), solo `PUT /api/lock` and
      `set-pin|set-password`, and `DELETE /api/devices/{id}`. An event stream's own re-check
      never renews a device's idle expiry (only a request made with it does).
- [ ] `/health` shape and `api = 1`.
- [ ] Clippy, fmt, `cargo test`, `pnpm run parity` clean.

## Guard tests

- `tests/solo_lock.rs` + `tests/team_mode.rs`: route-table rows for the device bearer (each
  allowed class 2xx, each refused class 403, an admin account's device bearer still 403 on
  `/api/admin/*`; the solo rows are the first route classes the solo gate checks).
- Device login answers no `Set-Cookie`; a device token sent as the `fm_session` cookie is refused;
  the core token and agent tokens are not device credentials.
- Limiter: 5 failed device logins lock out the browser login for the same account/client.
- Revoke matrix above, one assertion each: the next device call → 401, and an `/api/events`
  stream opened with that device before the revoke ends within one tick (solo and team).
- Disabled account: device call → 401 (not 403).
- Expiry: a row idle past 90 days → 401; a row used daily → 401 after 1 year (clock
  injected).
