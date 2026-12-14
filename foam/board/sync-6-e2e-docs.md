---
title: "test(e2e),docs: WebDAV and S3 sync end to end, user guide, Syncthing and rclone interop"
status: review
priority: P1
updated: 2026-12-14
blocked_by: [sync-2-webdav, sync-3-s3, sync-4-ui, sync-5-age-encryption]
---

Epic: [[epic-sync-modules]] · PRD [[../prd/PRD-050-sync-backends|PRD-050]] § Success metrics (B10d) ·
Plan [[../plans/PLAN-050-sync-backends|PLAN-050]] (sync-6). Size M.

## Goal

Sync is proven in a browser against real WebDAV and S3 servers, measured, and documented, including
how Syncthing and rclone work alongside FluffMind.

## Scope

- Playwright app-only spec `e2e/parity/sync.spec.ts` (not a parity checklist item: the prototype has
  no sync tab; target guard as AGENTS.md describes): enable the module for the instance then the
  vault (its settings show; turned off, they disappear), add a WebDAV target, two
  instances edit the same note offline then sync (one original + one conflict copy, bytes read from
  disk), a delete, Sync now, an S3 backup target, an encrypted target, a `read` member (no status or
  conflicts, Q6a).
- CI: the WebDAV and MinIO containers for the `parity-ui` (or a new) job.
- Measure PRD-050 § Success metrics (5 000-note first sync, idle run under 10 s with no write,
  binary growth, image size) and write them in the PRD.
- Docs: `apps/docs/guide/sync.md` (modules, targets, modes, conflicts, encryption, team roles),
  `apps/docs/guide/sync-interop.md` (Syncthing on the vault folder, `rclone bisync`, and not running
  them on the same vault as a two-way target); root `AGENTS.md` (modules + sync paragraph: tables,
  routes, rules), `apps/web/AGENTS.md`; `CHANGELOG.md`.
- PRD-050 `shipped`; ADR-031 `accepted`; epic acceptance ticked.

## Acceptance

- [x] `sync.spec.ts` passes on the `app` target in CI.
- [x] Success metrics written in PRD-050 (image size not measured).
- [x] Guides published in `apps/docs`; AGENTS.md files updated (CHANGELOG: in the PR body).

## Guard tests

- The spec above; `pnpm run test:parity` stays green for the existing items.
