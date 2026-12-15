---
title: "feat(web, server): app-wide Settings → Agents lists every vault with its agent-access switch"
status: in-review
priority: P1
updated: 2026-12-15
blocked_by: [agents-3-cli-commands]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 5
(owner D4, 2026-12-15) · ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 8.
Size **M**. The service switch on the same page is [[agents-5-desktop-service]].

## Goal

One app-wide page says which vaults agents may use: every vault listed, each with its own switch,
all off by default; on a desktop, switching a vault on also connects the command line to it.

## Scope

- `pages/settings/agents.vue` becomes app-wide (not the current vault's page): one row per vault
  the user owns (local vaults; a remote `<server>~<vault>` row only once A10 ships), a switch per
  row on the existing per-vault opt-in (ADR-010 `agent_vault`, R6 owner API `GET|PATCH
  /api/vaults/{vault}/agent`), off by default (unchanged default). The MCP endpoint and the token
  list per vault stay, under each row. Team mode: rows for the vaults the member owns.
- New `GET /api/agent/vaults` (`Need::Signed`): `[{ id, name, agentEnabled, role }]` for the
  vaults the caller owns, so the page needs no N calls.
- **Desktop: switch on = connect the CLI.** On a desktop install (solo, loopback, not in a
  container, not `FLUFFMIND_ALLOW_OPEN`), turning a vault on also issues `cli@<hostname>` (write
  scope, `agent::issue`) and writes it to the user's `<config dir>/fluffmind/credentials.toml` for
  the loopback origin; turning it off revokes that token and removes the entry. Elsewhere the
  switch only sets `agent_vault`; tokens stay manual (copy once, `fluffmind agent login`).
  `fluffmind agent login --desktop` (typed by the user) does the same for one vault.
- Per-vault pages (`settings/vault.vue`) link to this page instead of holding agent settings.
- Parity: the prototype's agents screen is per vault; update `prototypes/ui-redesign` and its
  parity item in the same PR, or record the deviation on [[epic-ui-redesign]] (AGENTS.md § UI).
- i18n EN/FR, `DESIGN.md` tokens; the vault menu's agents hint ([[ui-redesign-vault-menu-agents-hint]])
  points here.

## Acceptance

- [x] Page lists every owned vault, all off on a fresh data dir; a switch round-trips.
- [x] Desktop: switch on writes one `credentials.toml` entry (0600), switch off revokes and removes it.
- [x] Route rows in `tests/solo_lock.rs` / `tests/team_mode.rs`; parity suite green on `app`
  (the prototype's Agents screen changed with the app; its `settings-agents` baselines are
  re-rendered in CI).
- [x] `apps/docs/guide/agents.md` § Settings → Agents.

PR: https://github.com/chatondearu/fluffmind/pull/353

Shipped: `GET /api/agent/vaults` answers `{ desktop, vaults }` (the page needs `desktop`);
`FLUFFMIND_NO_OPEN` also marks a server (no CLI link), so the parity instances never write the
runner's `credentials.toml`. Tests: `tests/agent_settings.rs`, `tests/cli.rs`
(`agent_login_desktop_*`).

## Guard tests

- Fresh data dir: every vault `agentEnabled: false`; a token presented for it → 403.
- Team mode: a `write` member sees no row for a vault they do not own; `PATCH` → 403.
- Server install (non-loopback bind): switch on writes no file outside the data dir.
- Desktop switch off: the `cli@<hostname>` token is revoked (its next call 401) and its
  `credentials.toml` entry is gone, other entries untouched.
