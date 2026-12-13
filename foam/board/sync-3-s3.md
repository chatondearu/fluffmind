---
title: "feat(server): S3 sync module (SigV4 hand-rolled on reqwest)"
status: backlog
priority: P1
updated: 2026-12-13
blocked_by: [sync-1-engine]
---

Epic: [[epic-sync-modules]] · PRD [[../../prd/PRD-050-sync-backends|PRD-050]] (B4a) · ADR
[[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 2.2 · Plan
[[../../plans/PLAN-050-sync-backends|PLAN-050]] (sync-3). Size M.

## Goal

A vault backs up to or syncs with an S3 bucket prefix (AWS, Backblaze B2, Cloudflare R2, Wasabi,
MinIO, Garage, Hetzner).

## Scope

- `sync/s3.rs`: SigV4 (`sha2` + an HMAC crate), `ListObjectsV2` (pages of 1 000), `GetObject`,
  `PutObject` (multipart above 16 MiB), `DeleteObject`, `CopyObject` + delete for moves, `If-Match`
  / `If-None-Match` conditional writes when `probe` finds the provider answers them (`Caps`);
  path-style and virtual-hosted addressing; ETag as opaque tag.
- Module `s3` (`scope = vault`, `network = true`) with its schema: `endpoint`, `region`, `bucket`,
  `prefix`, `access_key_id`, `secret_access_key` (secret), `path_style`, `mode`, `interval`; i18n
  EN/FR keys.
- SigV4 checked against AWS's published test vectors.
- Binary size measured before/after (release musl build).
- CI: a MinIO container; integration tests behind an env var.

## Acceptance

- [ ] SigV4 test vectors pass.
- [ ] Against MinIO: first sync, edits both sides, a conflict copy, a delete, a move, a file over
      16 MiB (multipart), a listing over 1 000 keys.
- [ ] Without conditional writes (forced off in a test), a race becomes a conflict copy, never a
      lost byte.
- [ ] Secret key never answered or logged; 403 stops the target as `forbidden`.
- [ ] `cargo fmt --check`, `clippy -D warnings`, `cargo test` green.

## Guard tests

- Unit: SigV4 vectors, `ListObjectsV2` XML parsing (continuation tokens, encoded keys).
- Integration (CI MinIO): the engine's scenarios on a real store.
