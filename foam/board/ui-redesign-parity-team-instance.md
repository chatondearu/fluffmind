---
title: "ci(parity-ui): team-shape app instance (Archive read-only grant)"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [ui-redesign-1-tokens]
---

PR: https://github.com/chatondearu/fluffmind/pull/186

Deferred from [[ui-redesign-1-tokens|UI-1]] (epic [[epic-ui-redesign]] § Deferred work). Needed by the first card that sets a **team-shape** parity item `done` (`PARITY_APP_MODE=team`): UI-3 (`shell.vault-menu` read-only / role hints) at the latest.

## Why deferred

UI-1 wires the `app` target with one solo instance (no lock) on the test vault (`e2e/parity/test-vault.mjs`). In the prototype, Archive is read-only for the team member; on the binary that is a `read` grant (R5a, `PUT /api/vaults/archive/grants/…`), which `fluffmind.toml` cannot express. No UI-1 item needs the team shape, so the instance that sets the grant is not started yet.

## Acceptance

- [x] `parity-ui` starts a second instance in team mode on a copy of the test vault (`FLUFFMIND_ADMIN_EMAIL` / `FLUFFMIND_ADMIN_PASSWORD`, the data.js users / teams / grants through the R5a API: Archive `read` for the `core` team, neomind owned by Ada), with its own port and readiness wait. — `e2e/parity/team-instance.mjs` (port 8789, `pnpm run parity:team`), CI step "Serve app (team)"; it checks the teams, grants and disabled account back.
- [x] The team-shape tests run against it (`PARITY_APP_MODE=team`, `PARITY_APP_LOCK=users`), sign-in handled in `parity.ts` `open()`. — Project `app-team` (`PARITY_APP_TEAM_URL`, shape `team` / `users` in its metadata); `shapeGate` sends each test to the instance of its shape (guard tests in `meta.spec.ts`); a `{ mode: 'team' }` test signs in as Ada.
- [x] `e2e/parity/README.md` § Targets lists both instances.

Also folded in (UI-2 review nits): `meta.spec.ts` checks each item's card against the checklist's `→ UI-N`; the agent token copy toast no longer reads the token out (`role="status"`); `ConfirmDialog`'s type-to-confirm field falls back to the title as its label.

Open for UI-3: Ada is an admin, and admins own every vault (R5a), so she does not see Archive read-only; the read-only checks of `shell.vault-menu` / `shell.sidebar-rows` need a member account (Linus: Handbook owner, Archive read) or a product call. Tests that mix a solo and a team page (`settings.layout`, `palette.commands`) cannot run whole on one instance (README § Targets).
