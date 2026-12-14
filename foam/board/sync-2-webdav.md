---
title: "feat(server): WebDAV sync module (hand-rolled on reqwest)"
status: in-progress
priority: P1
updated: 2026-12-14
blocked_by: [sync-1-engine]
---

Epic: [[epic-sync-modules]] · PRD [[../prd/PRD-050-sync-backends|PRD-050]] (B4a) · ADR
[[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 2.2 · Plan
[[../plans/PLAN-050-sync-backends|PLAN-050]] (sync-2). Size M. First shipped module: it also
carries the Modules pages' design-loop run that modules-0 cannot do (its test module is not in the
shipped binary).

## Goal

A vault backs up to or syncs with a WebDAV folder (Nextcloud, ownCloud, a NAS, Apache `mod_dav`).

## Scope

- `sync/webdav.rs`: `SyncBackend` over the shared `reqwest` client (rustls ring, OS trust store,
  no redirect, no proxy, limits): `PROPFIND` (`Depth: infinity`, `Depth: 1` per folder fallback),
  `GET`, `PUT` with `If-Match`, `DELETE` with `If-Match`, `MKCOL`, `MOVE` with `Overwrite: F`
  (a 412 on an existing destination is a failed `rename`, ADR-031 § 2.1); `quick-xml` for
  multistatus; `getetag` as tag, else `getlastmodified` + size; `probe` for Test connection.
- Module `webdav` (`scope = vault`, `network = true`) with its schema: `url`, `folder`, `user`,
  `password` (secret), `mode`, `interval`; i18n EN/FR keys.
- Origins: the by-mode rule of PRD-050 Q11a (ADR-031 § 3), not the remote-server rule; `url`,
  `folder` and `user` are `location` fields, and the password is bound to the URL's origin
  (ADR-031 § 2.3, § 3).
- Binary size measured before/after (release musl build); written in the PR and PRD-050.
- CI: a WebDAV server container (Apache `mod_dav` or a small WebDAV server; a Nextcloud container
  if CI time allows), integration tests behind an env var so `cargo test` without it still passes.
- `cda-design-loop` on Settings → Modules and Settings → Vault → Modules with `webdav` listed and
  its schema form (moved from modules-0).

## Acceptance

- [ ] `put` honours the sync-1 contract (PRD-050 § Change detection): `Put::Over(tag)` sends
      `If-Match`, `Put::Create` sends `If-None-Match: *` and never degrades to a plain PUT; a 412
      is `Precondition`; a server found to ignore `If-None-Match: *` (create-only PUT onto an
      existing file succeeds) is refused at probe, with a test.
- [ ] Against the CI WebDAV server: first sync, edit on each side, a conflict copy, a delete, a move,
      a folder with `Depth: infinity` refused (fallback used).
- [ ] A `PROPFIND` that fails on one folder of a `Depth: 1` walk aborts the run: nothing is deleted
      on either side.
- [ ] A move onto a path that exists on the server never overwrites it (`Overwrite: F`).
- [ ] 401 stops the target as `signed-out`, 403 as `forbidden`; no retry loop; password never answered
      or logged.
- [ ] Solo: `url` accepts `https` to any host (a LAN NAS included) and `http` to a literal loopback
      IP; any other `http` is refused.
- [ ] Team mode, non-admin owner: `https` only; a host resolving to an address ADR-031 § 3 refuses
      is refused, checked on the address actually connected to; an internal origin an admin listed
      in `fluffmind.toml` is accepted.
- [ ] A changed origin needs the password again.
- [ ] Binary growth measured and under PRD-050's 2 MB budget together with sync-3 (or the PR says why).
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes, on the two Modules pages with `webdav`.
- [ ] `cargo fmt --check`, `clippy -D warnings`, `cargo test` green.

## Guard tests

- Unit: multistatus parsing (Nextcloud and Apache samples, encoded names, collections), tag rules.
- Integration (CI container): the engine's scenarios on a real server.
