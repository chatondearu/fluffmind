---
title: "feat(core): migrate-from-v1 command with dry run"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r5a-team-mode, rust-core-r6-mcp-agent-api]
---

Slice R7 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

`fluffmind migrate-from-v1` moves a v1 install (Postgres + `VAULT_PATH`/`WORKSPACES_ROOT`) to `fluffmind.toml` + `fluffmind.db` without losing a file.

## Acceptance

- [ ] Writes vault entries (id = org slug, path unchanged, content roots, Git mode, remote without credentials), users, one team per org, grants with mapped roles.
- [ ] Report lists set-password links, vaults needing a Git credential, vaults whose agent tokens must be re-issued.
- [ ] Fixture test (Postgres dump + folders): dry-run report == apply result; a second apply changes nothing.
- [ ] Draft flatten: canonical missing → moved; both exist and differ → `.conflict-<writer>.md` kept; no file removed (test).
- [ ] No path for other mesh users: only the owner used mesh-live (owner decision 6); daemon state is ignored.
- [ ] Dry run on the owner's real data, reviewed by the owner before apply.
