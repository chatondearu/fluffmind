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

- [x] `parity-ui` starts a second instance in team mode on a copy of the test vault (`FLUFFMIND_ADMIN_EMAIL` / `FLUFFMIND_ADMIN_PASSWORD`, the data.js users / teams / grants through the R5a API: Archive `read` for the `core` team, neomind owned by Ada), with its own port and readiness wait. — `e2e/parity/instances.mjs` (port 8789; it checks the teams, grants, disabled account and Linus's roles back), started with the solo one by the Playwright `global-setup.ts` when `PARITY_APP_BIN` is set (CI, `pnpm run test:parity:app`); its teardown always stops both, also when a start or the seed fails, and a port that already answers `/health` fails the run up front.
- [x] The team-shape tests run against it (`PARITY_APP_MODE=team`, `PARITY_APP_LOCK=users`), sign-in handled in `parity.ts` `open()`. — Project `app-team` (`PARITY_APP_TEAM_URL`, shape `team` / `users` in its metadata); `shapeGate` sends each test to the instance of its shape (guard tests in `meta.spec.ts`); a `{ mode: 'team' }` test signs in as `OpenOptions.user`: Ada (admin, default) or Linus (`core` member: Handbook owner, Archive read) for `shell.sidebar-rows`, `shell.pane-header`, `note.read-only` (orchestrator, 2026-12-08; README § Targets lists who runs what).
- [x] `e2e/parity/README.md` § Targets lists both instances.

Also folded in (UI-2 review nits): `meta.spec.ts` checks each item's card against the checklist's `→ UI-N`; the agent token copy toast no longer reads the token out (`role="status"`); `ConfirmDialog`'s type-to-confirm field falls back to the title as its label.

Prototype/app divergence (R5a unchanged: admins own every vault), owner decision 2026-12-08: `shell.vault-menu` and `settings.vault` are each one test in two parts, an admin part as Ada and a member part as Linus (Archive "read-only" hint; owner-only notice on Archive). Tests that mix a solo and a team page (`settings.layout`, `palette.commands`) are to be split solo/team the same way by their cards (notes in [[ui-redesign-4-command-palette]] and [[ui-redesign-9-settings-team]]).
