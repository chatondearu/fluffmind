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
- [ ] Cargo feature `plugins` (wasmtime pinned, trimmed features): on in the desktop builds (macOS, Windows,
      `linux-x64-desktop`) and the Docker image, off in the minimal musl archive `fluffmind-linux-x64` (owner P1,
      2026-12-14). Each artefact's size measured; the musl archive stays within PRD-043's budget (no new number set
      for the others).
- [ ] Install from a local file or a URL (SHA-256 pinned, admin; owner P5, 2026-12-14), install screen with origins
      and secrets; compiled form cached in the data dir and rebuilt on an engine key change. The curated GitHub list
      is a later phase.
- [ ] `http-fetch` with exact-origin grants from both the manifest and the user-entered location URL, each accepted
      by the owner (owner P2, 2026-12-14), plus ADR-031's allowed-origins rules; `secret`, `config`, `log`; empty
      `WasiCtx`; memory and epoch limits. Tests port the spike's six escape probes.
- [ ] The host supports WIT world versions N and N-1 (owner P3, 2026-12-14).
- [ ] Uninstalling a plugin deletes its secrets and settings (owner P4, 2026-12-14).
- [ ] A plugin registers a module (same Modules pages, schema forms) and a sync target kind through a
      `SyncBackend` adapter.
- [ ] The image's musl build and a notarised macOS build verified (JIT entitlement, or Pulley).
- [ ] Rust plugin template and a guide in `apps/docs`.
