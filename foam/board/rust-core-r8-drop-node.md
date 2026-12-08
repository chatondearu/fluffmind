---
title: "refactor: drop the Node server, ship one image and one binary per OS"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r3-git-snapshot, rust-core-r5a-team-mode, rust-core-r5b-forward-auth, rust-core-r6-mcp-agent-api, rust-core-r7-migrate-from-v1]
---

Slice R8 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**, mostly deletion). Epic: [[epic-rust-core]].

## Goal

`main` has no Node server: `apps/web` is the SPA source only, the VPS runs one container and the laptop one file. `crates/fluffmind-daemon` stays, frozen (D4).

## Acceptance

- [x] Deleted: `apps/web/server`, `packages/db`, `packages/integrations`, Better Auth, the `/__daemon` proxy, portable Node launchers. Also the binary's `FLUFFMIND_LEGACY_URL` proxy (no Node left to reach), and the SPA screens that only worked against Node (sign-in/sign-up/invitation pages, v1 workspace/GitHub/admin settings).
- [x] `Dockerfile` (SPA build → Rust build → small runtime, `runner` last); compose and Coolify files with one service and **two** volumes (`/data`, `/vaults`: R5a forbids a vault inside the data dir); `release-portable.yml` builds `fluffmind-server` per OS with the SPA embedded and a start → save → snapshot → MCP → stop smoke (`scripts/portable-smoke.mjs`).
- [x] `.env.example` ≤ 6 variables (5); README, `apps/docs`, AGENTS.md and `foam/architecture/monorepo.md` match the tree.
- [x] `pnpm lint typecheck test build` and `cargo fmt/clippy/test` green (local and CI, PR #187).
- [x] Image and binary sizes measured and written in PRD-043 (image 39.0 MB, darwin-arm64 binary 15.9 MB); PRD-043 → shipped.

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/187
- Parity: Node is gone, so `scripts/parity/run.mjs` diffs the binary with `expected.json`, the Node answers recorded on the fixture just before deletion (that side-by-side run was clean); `--update` for deliberate changes.
- Image proof without Docker in the worker (orchestrator decision): CI job `image` builds the image with `docker-compose.yml`, runs it in team mode and smokes sign-in → vault under `/vaults` with a Git snapshot → save → snapshot → MCP read (`scripts/image-smoke.mjs`), then prints the size. Local repro: README § Releasing.
- Docs walk-through from a blank dir: the laptop flow (`fluffmind serve --vault` on an empty folder, clean `HOME`) is what `portable-smoke.mjs` runs; the VPS flow is what `image-smoke.mjs` runs. Not done: unpacking the release archive by hand (`tar` not allowed in the worker), a run on a real blank Coolify.
- Deferred: OS app-data default data dir → [[rust-core-os-data-dir]]; i18n keys of the deleted v1 screens stay until UI-10's cleanup; the new settings/sign-in screens are UI-8/UI-9.
- Gotcha found by CI: `auth.rs` embeds `prototypes/ui-redesign/tokens.css`, so the Docker build stage copies it; UI-10 must move it before deleting the prototype.
