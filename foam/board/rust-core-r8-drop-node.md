---
title: "refactor: drop the Node server, ship one image and one binary per OS"
status: in-progress
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r3-git-snapshot, rust-core-r5a-team-mode, rust-core-r5b-forward-auth, rust-core-r6-mcp-agent-api, rust-core-r7-migrate-from-v1]
---

Slice R8 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**, mostly deletion). Epic: [[epic-rust-core]].

## Goal

`main` has no Node server: `apps/web` is the SPA source only, the VPS runs one container and the laptop one file. `crates/fluffmind-daemon` stays, frozen (D4).

## Acceptance

- [ ] Deleted: `apps/web/server`, `packages/db`, `packages/integrations`, Better Auth, the `/__daemon` proxy, portable Node launchers.
- [ ] `Dockerfile` (SPA build → Rust build → small runtime, `runner` last); compose and Coolify files with one service and one volume; `release-portable.yml` builds one binary per OS with a start → save → stop smoke. Today it builds only the daemon, not `fluffmind-server` (R4a review, carried by R7): the binary ships with `migrate-from-v1`, so v1 operators need it in the release.
- [ ] `.env.example` ≤ 6 variables; README, `apps/docs`, AGENTS.md and `foam/architecture/monorepo.md` match the tree.
- [ ] `pnpm lint typecheck test build` and `cargo fmt/clippy/test` green.
- [ ] Image and binary sizes measured and written in PRD-043; PRD-043 → shipped.
