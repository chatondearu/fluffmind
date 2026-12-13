---
title: "feat(core): create a default vault on a fresh install"
status: done
priority: P1
updated: 2026-12-13
---

Shipped: PR #194 (merged 2026-12-08). Board status reconciled on 2026-12-13.

Follow-up of [[rust-core-r8-drop-node]] (size **S**). Epic: [[epic-rust-core]].

## Goal

A fresh install (Coolify, `docker compose up`, a laptop) is usable at once: `fluffmind serve` with no vault ever configured creates vault `notes` instead of exiting (solo) or serving nothing (team) until someone calls `PUT /api/admin/vaults/{id}` or UI-8 ships.

## Decisions (owner, 2026-12-08)

- Path: `FLUFFMIND_DEFAULT_VAULT` when set (explicit; an empty value turns the feature off); else (implicit) `/vaults/notes` when `/vaults` exists (the image's volume), else `~/Documents/FluffMind/notes` when `~/Documents` exists, else `~/FluffMind/notes`.
- Written to `fluffmind.toml` as the admin API would (`with_vault`, comments kept), checked by `config::check_roots` (canonical path, not in or above the data dir, no overlap, no system folder). An explicit path that fails refuses to start, with a message naming the variable; an implicit one that fails (a root-owned `/vaults` bind mount) logs a warning and starts with no vault, solo included (review of #194).
- Once only: `[setup] default_vault = false` in `fluffmind.toml` is written with the default vault and on every vault edit Fluffmind makes (admin API, `migrate-from-v1`), so removing every vault later never brings `notes` back. A hand-written key does the same. A config whose vaults were all written by hand (no flag) and then all removed by hand gets `notes` again on the next start.
- Team mode: nothing to grant, an admin owns every vault (R5a). `serve --vault` never creates it.
- `docker-compose.coolify-from-v1.yml` sets `FLUFFMIND_DEFAULT_VAULT=` (empty): `migrate-from-v1` writes the vaults, and an empty `notes` listed first would become the UI's default vault.

## Acceptance

- [x] A fresh start creates `notes` at the default path, logs `created default vault notes at …` (`tests/default_vault.rs`).
- [x] An existing vault → no default; `FLUFFMIND_DEFAULT_VAULT=""` → none; an invalid explicit path → refuses to start with a clear message; an implicit path that cannot be created → warning, starts empty; after the flag, removing every vault does not bring it back (`config.rs` tests, `tests/default_vault.rs`).
- [x] README (§ VPS, laptop), `apps/docs` self-hosting, `docker-compose*.yml`, `.env.example`, `Dockerfile`, AGENTS.md say the curl step is optional; the onboarding change is follow-up [[ui-redesign-onboarding-default-vault]] (UI-8 merged first); `scripts/image-smoke.mjs` checks the default vault.
- [x] `cargo fmt/clippy/test`, `pnpm run parity` clean.
