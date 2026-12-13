---
title: "feat(server): WebDAV sync module (hand-rolled on reqwest)"
status: backlog
priority: P1
updated: 2026-12-13
blocked_by: [sync-1-engine]
---

Epic: [[epic-sync-modules]] · PRD [[../../prd/PRD-050-sync-backends|PRD-050]] (B4a) · ADR
[[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 2.2 · Plan
[[../../plans/PLAN-050-sync-backends|PLAN-050]] (sync-2). Size M.

## Goal

A vault backs up to or syncs with a WebDAV folder (Nextcloud, ownCloud, a NAS, Apache `mod_dav`).

## Scope

- `sync/webdav.rs`: `SyncBackend` over the shared `reqwest` client (rustls ring, OS trust store,
  no redirect, no proxy, limits): `PROPFIND` (`Depth: infinity`, `Depth: 1` per folder fallback),
  `GET`, `PUT` with `If-Match`, `DELETE` with `If-Match`, `MKCOL`, `MOVE`; `quick-xml` for multistatus;
  `getetag` as tag, else `getlastmodified` + size; `probe` for Test connection.
- Module `webdav` (`scope = vault`, `network = true`) with its schema: `url`, `folder`, `user`,
  `password` (secret), `mode`, `interval`; i18n EN/FR keys.
- Origins: `https`, or `http` to a literal loopback IP only (as remote servers).
- Binary size measured before/after (release musl build); written in the PR and PRD-050.
- CI: a WebDAV server container (Apache `mod_dav` or a small WebDAV server; a Nextcloud container
  if CI time allows), integration tests behind an env var so `cargo test` without it still passes.

## Acceptance

- [ ] Against the CI WebDAV server: first sync, edit on each side, a conflict copy, a delete, a move,
      a folder with `Depth: infinity` refused (fallback used).
- [ ] 401 stops the target as `signed-out`, 403 as `forbidden`; no retry loop; password never answered
      or logged.
- [ ] Binary growth measured and under PRD-050's 2 MB budget together with sync-3 (or the PR says why).
- [ ] `cargo fmt --check`, `clippy -D warnings`, `cargo test` green.

## Guard tests

- Unit: multistatus parsing (Nextcloud and Apache samples, encoded names, collections), tag rules.
- Integration (CI container): the engine's scenarios on a real server.
