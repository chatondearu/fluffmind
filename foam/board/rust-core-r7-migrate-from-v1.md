---
title: "feat(core): migrate-from-v1 command with dry run"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r5a-team-mode, rust-core-r6-mcp-agent-api]
---

Slice R7 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]]. PR: [#185](https://github.com/chatondearu/fluffmind/pull/185).

## Goal

`fluffmind migrate-from-v1` moves a v1 install (Postgres + `VAULT_PATH`/`WORKSPACES_ROOT`) to `fluffmind.toml` + `fluffmind.db` without losing a file.

## Acceptance

- [x] Writes vault entries (id = org slug, path unchanged, content roots, Git mode, remote without credentials), users, one team per org, grants with mapped roles.
- [x] Report lists set-password links, vaults needing a Git credential, vaults whose agent tokens must be re-issued.
- [x] Fixture test (Postgres dump + folders): dry-run report == apply result; a second apply changes nothing.
- [x] Draft flatten: canonical missing → moved; both exist and differ → `.conflict-<writer>.md` kept; no file removed (test).
- [x] No path for other mesh users: only the owner used mesh-live (owner decision 6); daemon state is ignored.
- [ ] Dry run on the owner's real data, reviewed by the owner before apply.

## Notes (as built)

- Input is a plain `pg_dump --data-only` file (`--dump`), not `DATABASE_URL`: no Postgres client in the binary, and the dry run and apply read the same rows (fixture `crates/fluffmind-server/tests/fixtures/v1-dump.sql`).
- Set-password links: new table `password_link` and public route `/password/{token}` (team mode only, single use, 30 days, ends the account's sessions).
- Grants are per user with the member's v1 role; the v1 `member`/`admin` org roles had no note access, so they get no grant (reported). The org team holds the members, no grant. Grants only go to a vault the run writes (or one already there for the same folder); an existing id on another folder, a missing folder or a refused root gets none, and a re-run adds them once fixed.
- An existing `fluffmind.toml` is kept: relative paths are rewritten absolute, an entry inside the data dir is reported with what to do, a PIN or password lock gives way to `users` when v1 had accounts (reported). An existing vault id, account, team or grant is never changed.
- Owner step: run `fluffmind migrate-from-v1 --dump v1.sql --dry-run` on the real data and review before apply.
- Release packaging of the binary is R8's (noted on [[rust-core-r8-drop-node]]).
