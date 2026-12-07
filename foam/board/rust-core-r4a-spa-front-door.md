---
title: "feat(core): embedded SPA and Rust front door for solo instances"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r2b-links-graph-search]
---

Slice R4a of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **L**). Epic: [[epic-rust-core]].

## Goal

Nuxt builds as an SPA embedded in the binary; `fluffmind serve --vault <dir>` runs the whole solo editing experience with no Node process (auth mode `none`).

## Acceptance

- [ ] Nuxt `ssr: false` + `nuxi generate`; SSR-only code removed (`auth.global.ts` server branch, `useAuth` cookie forwarding); `/ws/vault` → `EventSource`; note HTML rendered in the browser.
- [ ] With no Node running: open, edit, create, rename, delete notes and folders; graph, backlinks, search and boards work.
- [ ] Unported `/api/*` is proxied to `FLUFFMIND_LEGACY_URL` when set, else 404.
- [ ] `--host 0.0.0.0` in mode `none` exits with the S0 message unless `FLUFFMIND_ALLOW_OPEN=1`.
- [ ] `pnpm typecheck` and the SPA build green.
