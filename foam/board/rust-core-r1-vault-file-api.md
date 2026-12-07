---
title: "feat(core): Rust core skeleton and vault file API behind Node"
status: in-review
priority: P1
updated: 2026-12-07
---

Slice R1 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]]. Carries audit S1 part 1 (Git off the save path).

## Goal

A new crate `crates/fluffmind-server` (binary `fluffmind`, owner decision 2) serves note and folder writes from vaults listed in `fluffmind.toml`; Node forwards to it when `FLUFFMIND_CORE_URL` is set, and a save makes no Git call.

## Acceptance

- [x] `fluffmind serve` reads `fluffmind.toml` or `--vault`; refuses a non-loopback bind without a token.
- [x] Reuses the daemon's modules by copying them in (axum skeleton, bearer / loopback Host / JSON content-type guards, `fsio` atomic write). `crates/fluffmind-daemon` is not changed (frozen, D4) and iroh is not a dependency of the new crate.
- [x] `cargo test`: write/read/delete/rename round-trip; concurrent writes to one note serialize; `..`, absolute paths and symlinks out of the vault are rejected.
- [x] With `FLUFFMIND_CORE_URL` set, editing a note in the existing UI changes the file and creates no Git commit. (Checked through the UI's save API `PUT /api/notes/:id` on a Git vault, not by clicking in a browser.)
- [x] Without it, behavior is unchanged (existing suites green).

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/165

- Route added beyond the plan's list: `PATCH …/notes/{id}` (`{ newId }`), needed for the rename round-trip.
- Deferred: content-root enforcement in Rust (Node still enforces it before forwarding), publish (`POST /api/notes/publish`, mesh-only) still writes from Node, compose/packaging of the core (R7).
