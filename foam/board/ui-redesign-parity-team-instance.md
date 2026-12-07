---
title: "ci(parity-ui): team-shape app instance (Archive read-only grant)"
status: in-progress
priority: P1
updated: 2026-12-08
blocked_by: [ui-redesign-1-tokens]
---

Deferred from [[ui-redesign-1-tokens|UI-1]] (epic [[epic-ui-redesign]] § Deferred work). Needed by the first card that sets a **team-shape** parity item `done` (`PARITY_APP_MODE=team`): UI-3 (`shell.vault-menu` read-only / role hints) at the latest.

## Why deferred

UI-1 wires the `app` target with one solo instance (no lock) on the test vault (`e2e/parity/test-vault.mjs`). In the prototype, Archive is read-only for the team member; on the binary that is a `read` grant (R5a, `PUT /api/vaults/archive/grants/…`), which `fluffmind.toml` cannot express. No UI-1 item needs the team shape, so the instance that sets the grant is not started yet.

## Acceptance

- [ ] `parity-ui` starts a second instance in team mode on a copy of the test vault (`FLUFFMIND_ADMIN_EMAIL` / `FLUFFMIND_ADMIN_PASSWORD`, the data.js users / teams / grants through the R5a API: Archive `read` for the `core` team, neomind owned by Ada), with its own port and readiness wait.
- [ ] The team-shape tests run against it (`PARITY_APP_MODE=team`, `PARITY_APP_LOCK=users`), sign-in handled in `parity.ts` `open()`.
- [ ] `e2e/parity/README.md` § Targets lists both instances.
