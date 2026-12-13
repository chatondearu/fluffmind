---
title: "feat(server, web): relay attachment upload, move and delete to a remote server's vault"
status: in-review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-remote-servers]] (deferred by RS6) and [[epic-media]] § Deferred work · ADR
[[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 6 · ADR
[[../decisions/ADR-026-vault-attachments|ADR-026]] § 8 · ADR
[[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] · PRD-046 Q5 · PRD
[[../../prd/PRD-048-media-rework|PRD-048]] § 13 D9. Size L. Release: 2.0.0-beta.7.

## Goal

Upload, move / rename and delete an attachment of a remote server's vault (`<server>~<vault>`) from
the local app, as on a local vault.

## Today

- `remote::proxy` relays attachments read-only. `POST /api/attachments` (A1b, with MR1's
  `folder=`), `PATCH /api/attachments/{*path}` (MR1 move / rename) and `DELETE
  /api/attachments/{*path}` answer 405 on a remote vault (`remote.rs`; test in
  `crates/fluffmind-server/tests/remote_proxy.rs`).
- The relay buffers a request body up to 16 MiB and gives every call 30 s in total (`LIMITS.call`).
- The SPA hides writes on a remote vault in three places: the editor's upload / attach / delete
  (`NoteEditor.vue`, `isRemoteVault`), the tree file menu and file drag (`rights.files` in
  `utils/tree-menu.ts`, `VaultTreeItem.vue`), and the media page actions (`MediaActions.vue`).
- `/health` advertises `relink: true` only; a remote with `relink` may predate MR1 (no `PATCH`) or
  MR3 (ignores `folder=` and files the upload in `attachments/`).
- Docs: `apps/docs/guide/remote-servers.md` § Not available ("uploading or deleting").

## Decisions (owner, 2026-12-13)

- **C2.1 (a)** Upload (with `folder=`), move / rename and delete are relayed together.
- **C2.2 (a)** A new `/health` flag `attachmentWrites: true`, kept from the probe like `relink`
  (table `remote`, a migration; `/api/vaults` `server.attachmentWrites`); without it the SPA keeps
  hiding the writes and the proxy keeps answering 405.
- **C2.3 (a)** A relayed upload ends after 30 s without a byte (as A1b), not after 30 s in total.

## Scope

- `remote::proxy`: relay `POST /api/attachments?name=&folder=` as a **streamed**
  `application/octet-stream` body (25 MiB cap of A1b, counted while streaming, 413 past it, the
  upstream request cut), `PATCH` (JSON `{ newPath }`) and `DELETE` (JSON `{}`); the remote's 201,
  400 (`hidden`, `extension`, …), 404, 409, 413, 415, 503 `too-slow`, 507 pass through;
  `Sec-Fetch-Site: cross-site` stays 403; a remote without `attachmentWrites` stays 405.
- SPA: the three places show writes on a remote vault with a `write` role and
  `server.attachmentWrites`; a relayed refusal reads as on a local vault, an offline remote as RS6.
- Docs: remote-servers guide § Not available, root `AGENTS.md` (RS3 paragraph, `/health`).

## Acceptance

- [ ] Upload (into the note's folder), move, rename and delete on a remote vault behave as on a
      local one (e2e in `remote.spec.ts`, app target); hidden on a remote without the flag (unit).
- [x] Guard tests in `crates/fluffmind-server/tests/remote_proxy.rs`: a body over 25 MiB is cut at
      25 MiB (413, nothing kept upstream), a stalled upload ends after 30 s idle, a
      non-octet-stream upload is refused, a `..` path is a 400, no flag → 405; route rows kept in
      `solo_lock.rs` / `team_mode.rs`. (The idle end is the unit test
      `remote::tests::a_relayed_upload_ends_once_idle`, with a 300 ms `Limits::upload_idle`; no
      new route, so the route tables are unchanged.)
- [ ] `cargo fmt`, `clippy -D warnings`, `cargo test`, `pnpm lint`, `typecheck`, `test` green.

## Overlaps

`tree-menu.ts` with [[media-6-split-pane-files]]; `NoteEditor.vue` with
[[markdown-source-wikilink-autocomplete]] and [[note-frontmatter-source-fidelity]];
`remote.spec.ts` with [[tree-move-2b-remote-e2e]] (which runs after this card).
