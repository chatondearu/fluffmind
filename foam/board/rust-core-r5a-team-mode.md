---
title: "feat(core): team mode with users, teams, vault grants and invitation links"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4b-solo-lock]
---

Slice R5a of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **L**). Epic: [[epic-rust-core]].

## Goal

A VPS runs in auth mode `users`: an admin manages users, teams and vault entries, grants `read`/`write`/`owner` per vault, and invites people by link (no email).

## Acceptance

- [x] SQLite tables `user`, `team`, `team_member`, `grant`, `invitation`; first admin from `FLUFFMIND_ADMIN_PASSWORD` (with `FLUFFMIND_ADMIN_EMAIL`).
- [x] Role matrix test: each role × each route class gives the expected 2xx/403; vault list filtered by grants.
- [x] `GET /core/v1/events` sends only the events of the vaults the session is granted (per-vault event filter, from the R2b review; test).
- [x] Invitation link: single use, expires, grants the team/vault it names (test).
- [x] A disabled user's sessions stop working at once (test).
- [x] Admin JSON API edits vault entries in `fluffmind.toml` (comments kept): `PUT|DELETE /api/admin/vaults/{id}`, plus the users, teams, grants and invitations endpoints; the binary serves its own sign-in and invitation-accept pages (no SPA before auth, like `lock.html`). The Vue settings, team and sign-in screens are [[ui-redesign-8-lock-onboarding]] and [[ui-redesign-9-settings-team]] (owner decision 2026-12-07: no throwaway Vue page here); both cards list the endpoints.
- [x] VPS dry run: ≤ 3 steps to a logged-in admin with two vaults (steps below), run locally from a blank data dir. **Docker image gap:** no Rust image exists before R8, so the run on a real blank Coolify waits for R8.

## VPS dry run (blank Coolify)

1. Create the service from the fluffmind image (R8; until then `fluffmind serve --host 0.0.0.0` behind Coolify's HTTPS proxy) with two persistent volumes, one as the data dir (`FLUFFMIND_DATA_DIR`, e.g. `/data`) and one for the notes (e.g. `/vaults`: a vault may not sit inside the data dir), and two variables: `FLUFFMIND_ADMIN_EMAIL`, `FLUFFMIND_ADMIN_PASSWORD` (8+ characters). The first start writes `[auth] mode = "users"` and creates the admin; no `fluffmind.toml` is needed beforehand.
2. Open the URL and sign in with that email and password (the binary's own sign-in page).
3. Add the two vaults: `PUT /api/admin/vaults/handbook` `{ "path": "/vaults/handbook" }` and the same for `archive` (the settings screen of UI-9 calls it). The folder is created and served at once, no restart.

Local run (debug binary, blank temp data dir, `--host 0.0.0.0`, vaults in a sibling folder of the data dir): step 1 printed `set auth mode "users"` and `created the first admin`; `/` answered 401 with the sign-in page; the login set `fm_session` with `Secure`; both `PUT`s answered 201 (a path inside the data dir and `/etc` answered 400); `/api/vaults` listed both vaults as `owner`; a note saved through `/api/notes`; `fluffmind.toml` and `fluffmind.db*` were 0600 in a 0700 dir. After a restart with other admin variables, the vaults and the session were still there and the other email could not sign in.

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/178
- `team.rs`, migrations 2–9 in `auth.rs`. Grants name a user or a team (CHECK), unique per vault and subject; invitations are stored by the SHA-256 of their token, like sessions. A solo session has no user; a team session has one and dies with it (`ON DELETE CASCADE`), and a team session never opens a solo lock.
- Roles: the highest of the user's own grant and their teams' wins; admins own every vault. Owners manage their vault's grants and invite onto it; team invitations and vault entry fields are admin-only (an entry is a folder on the server: an owner could otherwise serve any folder the server can read). PRD-043 lets owners "manage the vault entry"; this slice keeps that to grants and invitations.
- Gate: `server.rs::need` gives each route a class from the method and raw path (vault read/write/owner, admin, any account, the UI's vault); 403 below it. In team mode the UI's `/api/*` works on the first configured vault the member can read (writes need `write` there; shortcut until the vault switcher of UI-3). Only `/invite/{token}` is public, never a deeper path (it would reach the SPA fallback). Unported `/api/*` (legacy proxy) is admin-only in team mode: Node knows nothing of team roles. The core bearer still opens everything.
- `GET /api/session` (`{ mode, user? }`) and `GET /api/vaults` (`[{ id, role }]`, filtered by grants) answer in every mode.
- Event streams (`/core/v1/events`, `/api/events`) re-check the member per event: only vaults they can read now. A logout or a disabled account also wakes every stream, so that session's stream ends at once, idle or not. This also closes the R4b low "an open stream outlives a logout" for team mode.
- Vault roots (review of #178, `config::check_roots`, at start and on every admin edit, on the real path with symlinks and `..` resolved): never the filesystem root, the home folder or a parent of it, the data dir, a parent of it or a folder inside it, a system folder (`/etc`, `/usr`, `/proc`, `/dev`…), or a parent or child of another vault (a grant on one would open the other, and a write-role member could recursively delete into it). A refused edit creates no folder and leaves the file as it was; a refused config does not start.
- Invitation forms answer 400 with one message for any refusal, a taken email included (no account enumeration from a link).
- Not done (review, non-blocking): anyone who knows an account's email can lock it out for up to 1 h with wrong passwords (per-account limit). Exempting loopback would also exempt every client behind a same-host reverse proxy until R5b trusts forwarded addresses; left for R5b.
- Admins edit `[[vaults]]` with `toml_edit` (comments and unknown keys kept; comments above a removed entry go with it). Every listed vault must open before the file is written; the new list is served at once (unchanged entries keep their index and snapshot). Removing an entry keeps the folder and drops its grants and pending invitations. With `--vault`, entries are read-only (409).
- Logins: per account (`account:<email>`) and per client (IPv6 by /64), 5 failures → 30 s doubling to 1 h; unknown emails check against a dummy hash. The global ceiling is 300 failures a minute in team mode (argon2id work cap only); the solo 20 stays. Sessions and the bearer are not limited.
- Sign-in and invitation pages are the binary's `lock.html` (EN/FR), posting JSON; the invitation token is never echoed into the page.
- Deferred: the settings screens and the SPA's sign-in/401 handling (UI-8, UI-9); forward-auth (R5b); agent tokens (R6); `cda-design-loop` screenshots of the sign-in and invitation pages (no browser in the worker).
