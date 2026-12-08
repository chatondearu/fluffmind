---
title: "feat(web): settings sections for vault, agents, security and team"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r4a-spa-front-door, rust-core-r5a-team-mode, rust-core-r6-mcp-agent-api, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

Slice UI-9 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **L**). Epic: [[epic-ui-redesign]].

## Goal

One settings page (Obsidian layout: section list + pane, wireframe 7) replacing `/settings`, `/settings/workspace`, `/settings/admin` and the per-workspace admin console.

## Prototype reference

Match the prototype settings `#/settings/appearance`, `/vault`, `/agents`, `/security` (solo and team mode), `/team` (all four tabs), and the Invite people, Create agent token, Revoke, Remove vault and Change PIN/password dialogs. Parity items: [[epic-ui-redesign]] § Settings. The `cda-design-loop` pass compares every section and dialog with the app at 375/768/1440.

## Acceptance

- [x] **Owns the minimal `pages/settings/appearance.vue` UI-1 added** (Theme + Language radio groups over `useTheme` / `useLocale`, for the `found.i18n` parity test): restyle it into the settings layout, no second implementation.
- [x] Appearance has a **Language** setting (English / Français, PRD-044 decision 1): switching applies at once without a reload, is remembered, and sets `<html lang>`; default English.
- [x] Sections: Appearance; Vault (name, folder, content roots, Git snapshot mode, "Snapshot now", status, remove entry — never deletes the folder); Agents (MCP endpoint, per-vault tokens: create shows the secret once, revoke **with** confirmation); Security (solo: lock mode, set/change PIN or password; team: own sessions, sign out everywhere); Team (admins: members, teams, vault access, invitation links copied by hand, no email). Sections hidden when the mode lacks them.
- [x] Layout: the settings page fills the main area; every section and every Team tab renders in one shared content container, left-aligned, max width `settings-content-width` (880px); fields, tables and tabs take its full width; no section sets its own width (checked by comparing all sections at 1440).
- [x] Mobile (< 768px, owner 2026-12-07 "mobile tout en bas"): the section list is a horizontal strip at the **bottom**, above UI-3's bottom bar, and the sections scroll above it (parity: `settings.layout`); the Team tabs sit at the bottom of the section, sticky above that strip; "Invite people", "New team" and "Create token" sit under their table, full width (parity: `settings.mobile`). Rendered in that order in the DOM (the prototype only reorders with CSS). The Appearance help does not say "top bar" there.
- [x] Removed: GitHub App/PAT sections (`WorkspaceGitHubSection.vue`), sync-mode select, deployment/GitHub permission checklist, instance repair tools, the admin link shown to non-admins. (Already deleted by [[rust-core-r8-drop-node]] with the Node server: `/settings`, `/settings/workspace`, `/settings/admin*` and `components/settings/*`; the top-bar Settings link points at `/settings/appearance` meanwhile.)
- [x] Role checks mirror the R5a matrix in the UI (disabled controls say why).
- [x] Uses the R5a API (no other server change needed): `GET /api/session`, `GET /api/vaults` (`[{ id, role }]`); admins: `GET /api/admin/users`, `PATCH /api/admin/users/{id}` (`{ name?, admin?, disabled? }`), `GET|POST /api/admin/teams`, `DELETE /api/admin/teams/{id}`, `PUT|DELETE /api/admin/teams/{id}/members/{user}`, `POST /api/admin/invitations` (`{ team?, vault?, role?, expiresInHours? }` → `{ path, expiresAt }`), `GET /api/admin/vaults` (`{ editable, vaults }`), `PUT|DELETE /api/admin/vaults/{id}`; vault owners: `GET /api/vaults/{vault}/grants`, `PUT|DELETE /api/vaults/{vault}/grants/{users|teams}/{id}` (`{ role }`), `POST /api/vaults/{vault}/invitations` (`{ role, expiresInHours? }`). Agents section, the R6 API (vault owners; the gate answers 403 below `owner`): `GET /api/vaults/{vault}/agent` → `{ agentEnabled, tokens }`, `PATCH /api/vaults/{vault}/agent` (`{ agentEnabled }`, same answer), `POST /api/vaults/{vault}/agent/tokens` (`{ name, scope: "read" | "write" }` → the row plus `token`, shown once; 400 while access is off), `DELETE /api/vaults/{vault}/agent/tokens/{id}` (`body: {}`, → `{ ok }`). Rows: `{ id, vault, name, scope, tokenPrefix, createdAt, lastUsedAt, revokedAt }` (ISO strings; revoked rows are kept, hide them). MCP endpoint `/api/mcp`, CLI `FLUFFMIND_URL`/`FLUFFMIND_TOKEN`. Until this card ships, owners use `fluffmind token create|list|revoke`.
- [x] A11y: every control labelled; tables have headers; role selects labelled with the person's name; destructive actions confirmed; status never by colour or ✓/○ glyph alone.
- [ ] `cda-design-loop` at 375/768/1440 on each section in solo and team mode: PASS or PASS_WITH_NITS. (Not run by the worker: no Linux screenshots on its machine; the `settings-agents` / `settings-team` screen comparisons run in CI `parity-ui`, and the visual pass is left to review.)
- [x] Starts only after owner checkpoints 1 and 2 ([[epic-ui-redesign]] § Owner checkpoints).
- [x] **Parity tests**: this card's items and the `settings-agents` and `settings-team` screens in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-9-settings-team`, solo and team instances: `PARITY_APP_MODE`); each ticked epic checklist line names its passing test id. Includes `found.buttons` and `found.secret`, moved here from UI-2 (their tests use Settings → Agents with its token table, Revoke confirm and MCP endpoint, which need R6, and Settings → Vault "Snapshot now"): build them from the UI-2 `Button`, `ConfirmDialog` and `SecretBox`. `settings.layout` opens a team page and a solo page in one test, which no single app instance runs (`e2e/parity/README.md` § Targets): split it into a team part and a solo part under the same item id, each running on its own instance (owner decision 2026-12-08, as `settings.vault` was split admin/member in #186). The meta check "every status.json item has exactly one test" then allows one test per shape. No change to the prototype. `settings.vault` runs its admin part as Ada and its member part (owner-only notice on Archive) as Linus.
- [x] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.

## Implementation notes (2026-12-08)

PR: https://github.com/chatondearu/fluffmind/pull/195

- **Server routes were needed after all** (orchestrator OK 2026-12-08, constraints in the PR): the
  prototype's sessions table, pending invitations, own password, per-user reset link / sign-out
  and the solo lock dialog had no route. Added: `GET /api/sessions`, `DELETE /api/sessions/{id}`
  (a random `public_id`), `POST /api/sessions/revoke-all`, `POST /api/account/password` (current
  password, `/login` limiter, other sessions end), `GET|DELETE /api/admin/invitations[/{id}]`
  (pending, no link), `POST /api/admin/users/{id}/password-link|sign-out`, `PUT /api/lock`
  (current secret, PIN on loopback only, applies at once; "No lock" stays CLI-only), and
  `loopback` / `lockEditable` / `pinLength` in `GET /api/session`. Root `AGENTS.md` lists them.
- **PIN length** (UI-8 note): PINs stay 6+ digits (the prototype's "New PIN (6+ digits)");
  `set-pin` and `PUT /api/lock` write `[auth] pin_length`, the lock page renders that many
  fields (6–12).
- **Invitation links stay hashed**: a pending row has Revoke, no Copy link; the link is copied in
  the Invite people dialog (owner decision, epic § Deferred work, README known gaps).
- UI-8 review nits: the lockout countdown is announced once (the live region goes quiet while it
  ticks), an autofilled PIN in one field fills them all, and the lock / sign-in / invitation /
  set-password pages send `Referrer-Policy: no-referrer`.
- Toasts: the Toaster's live regions carry an explicit `aria-live`, so a modal dialog (Reka's
  `aria-hidden` on the rest of the page) no longer hides the "Copied" toast of a copy button
  inside it.
- Agents: the R6 agent access switch (not in the prototype) lives in Settings → Vault, with the
  CLI's `FLUFFMIND_URL` / `FLUFFMIND_TOKEN` hint; Agents links there when access is off. The MCP
  endpoint reads `/api/mcp?vault=<id>` like the prototype (the binary ignores the query: tested).
- Parity: `settings.layout` (team / solo) and `settings.security-solo` (none / pin) are split per
  instance shape; `settings.agents` runs on its own instance (it revokes and creates tokens).
