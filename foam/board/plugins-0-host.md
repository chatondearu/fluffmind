---
title: "feat(server): plugin host for WASM components (sync-backend world)"
status: backlog
priority: P2
updated: 2026-12-14
blocked_by: [modules-0-registry]
---

**Gated: start only when a concrete third-party plugin is wanted** (owner T7a, 2026-12-14). Design:
[[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]]; registry and sync engine:
[[../decisions/ADR-031-modules-and-sync-engine|ADR-031]].

## Goal

Run a third-party sync backend, written in Rust as a WASM component, as a module of the registry, with no ambient
file, env or network access.

## Acceptance

- [ ] The concrete plugin that triggered the card is named here, and ADR-032's draft WIT world is reviewed against
      it before code.
- [ ] ADR-032's open questions P1–P5 answered by the owner (P1, the size budget, before any code).
- [ ] Cargo feature `plugins` (wasmtime pinned, trimmed features), on in every release build; binary growth measured.
- [ ] Local install only (SHA-256 pinned, admin; file or URL per P5), install screen with origins and secrets; compiled
      form cached in the data dir and rebuilt on an engine key change.
- [ ] `http-fetch` with exact-origin grants (source per P2) plus ADR-031's allowed-origins rules; `secret`, `config`, `log`;
      empty `WasiCtx`; memory and epoch limits. Tests port the spike's six escape probes.
- [ ] A plugin registers a module (same Modules pages, schema forms) and a sync target kind through a
      `SyncBackend` adapter.
- [ ] musl release build and a notarised macOS build verified (JIT entitlement, or Pulley).
- [ ] Rust plugin template and a guide in `apps/docs`.
