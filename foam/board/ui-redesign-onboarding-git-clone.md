---
title: "feat(server, web): add a vault by cloning a Git remote (onboarding)"
status: in-review
priority: P2
updated: 2026-12-08
blocked_by: [ui-redesign-8-lock-onboarding]
---

> Taken over by [[rust-core-github-vault]] (owner decisions 2026-12-08: GitHub only, per-vault deploy
> keys, auto / notify updates). Its acceptance replaces the one below.

Deferred from [[ui-redesign-8-lock-onboarding|UI-8]] (epic [[epic-ui-redesign]] § Deferred work).

## Why deferred

The prototype's onboarding has three sources: existing folder, new empty folder and **Git remote** ("Clone a repository, then snapshot and push"; PRD-044 § Onboarding: "Git remote for `sync`"). The binary has no clone: `PUT /api/admin/vaults/{id}` writes an entry for a folder and `snapshot.rs` only commits and pushes a repository that already exists. A clone is a new server feature with its own risks (a URL the server fetches, credentials, `file://` and `ext::` transports, a long download inside a request), so UI-8 ships the card **disabled**, its caption saying "Cloning a repository: not available yet".

## Acceptance

- [ ] The binary clones a remote into a new vault folder (`remote` on `PUT /api/admin/vaults/{id}`, or its own route): `https://` and `ssh` only, no `file://` / `ext::`, no credential prompt, a timeout, hooks off (as `snapshot.rs`), the folder removed again when the clone fails; a test per refused transport.
- [ ] The onboarding's Git remote card is enabled: a Remote URL field, snapshots default to "Commit and push", "Open vault" clones then opens the vault.
- [ ] `lock.onboarding` (or a new parity item) covers the Git remote path on the `app` target.
