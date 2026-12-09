---
title: "feat(web): remote vaults in the switcher, Settings → Servers, offline vault page"
status: in-progress
priority: P1
updated: 2026-12-09
blocked_by: [remote-servers-4-event-relay]
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 3, 6 ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]]. UI work: follows root `DESIGN.md`
(tokens only, mobile primary controls at the bottom), i18n EN/FR, `cda-design-loop` before done.

## Goal

The owner adds a server from Settings and finds its vaults in the switcher, grouped and labelled,
with their status; an offline or signed-out vault says so instead of failing.

## Scope

- `useVaults`: `VaultInfo` gains optional `server: { id, name }` and `status`; the switcher
  (TopBar / VaultSidebar menu, command palette "switch vault") groups "This computer" then one
  group per server, each with a status dot (online / offline / signed out / needs update).
- Settings → Servers (only when `/api/remotes` exists: solo, loopback, not `ALLOW_OPEN`;
  hidden otherwise): list; Add (URL, email when
  `/health` says `email-password`, password or PIN; errors from the remote shown as on the lock
  card: attempts left, countdown); rename; Sign in again; Remove (confirm). **A wrong secret on
  `POST /api/remotes` or `…/sign-in` answers a local `401` (`attemptsLeft`, RS2): the web app
  must not treat it as its own session ending (no redirect to the lock page) — tell it apart by
  the route, or by a `401` that a session check (`GET /api/session`) does not confirm.** A hint to set a local
  PIN when the instance is open (PRD-045 Q5), and one line that the data dir now holds the
  server credentials (a backup opens those servers until the device is revoked there).
- A remote vault hides the vault settings it cannot manage (grants, agents, GitHub, snapshot
  mode) and shows "Manage on <server>" (opens the remote origin in a new tab).
- Offline / signed-out / incompatible vault page: what happened, Retry, Sign in again or the
  update hint; never a blank page or the local lock page.
- `useVaultRoute.test.ts`: `<server>~<vault>` ids in `notePath`, `tagPath`, `vaultApi`.

## Acceptance

- [ ] Add a server, see its vaults grouped in the switcher, open one, remove the server: its
      vaults leave the switcher and the "last vault" falls back to a local one.
- [ ] A `read` remote vault opens read-only (same as a local `read` grant).
- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build` green; no hard-coded string.

## Guard tests

- Unit: switcher grouping and status labels; `useVaults` never treats a 502 `signed-out` as the
  local lock (no reload to `/login`).
- App-only e2e `e2e/parity/remote.spec.ts` (two instances from `instances.mjs`: a team remote and
  a solo local; not a prototype checklist item, like `github.spec.ts`): add server → vault listed
  under its name → note opens → remote stopped → "offline" page.
