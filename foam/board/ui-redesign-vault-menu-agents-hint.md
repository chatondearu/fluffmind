---
title: "feat(web): \"agents\" hint on vaults with agent access in the vault menu"
status: backlog
priority: P2
updated: 2026-12-08
blocked_by: [ui-redesign-9-settings-team]
---

Deferred from [[ui-redesign-3-app-shell|UI-3]] (epic [[epic-ui-redesign]] § Deferred work, item `shell.vault-menu`).

## Why deferred

The prototype's vault menu marks neomind "agents" (data.js `note`). On the binary that means "agent access is on" (R6), which only a vault owner can read (`GET /api/vaults/<vault>/agent`); `GET /api/vaults` does not say it. UI-3 ships the read-only / role hints, not this one. The parity test does not check it.

## Acceptance

- [ ] `GET /api/vaults` says whether agent access is on for each vault the caller can read (a field, no token data), with a Rust test.
- [ ] The vault menu shows the "agents" hint (EN/FR) on those vaults, as the prototype does; it
  links to the app-wide Settings → Agents ([[agents-4-settings-page]]), where agent access is set.
