---
title: "feat(server): relay attachment upload and delete to a remote server's vault"
status: backlog
priority: P2
updated: 2026-12-09
blocked_by: [attachments-2-editor-upload-images]
---

Epic: [[epic-remote-servers]] (deferred by RS6) · ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] §
6 · ADR [[../decisions/ADR-026-vault-attachments|ADR-026]] § 8 · PRD-046 Q5.

## Goal

Upload and delete an attachment of a remote server's vault (`<server>~<vault>`) from the local app,
as on a local vault.

## Context

RS3 relays attachments read-only (list and serve); `POST /api/attachments` and `DELETE
/api/attachments/{*path}` on a remote vault answer 405. RS6 (2026-12-09) recorded the gap instead of
relaying them: A2 hides upload and "Delete file" on a remote vault (`isRemoteVault`,
`apps/web/app/utils/attachments.ts`). Documented in `apps/docs/guide/remote-servers.md` § Not available.

## Scope

- `remote::proxy`: relay `POST /api/attachments?name=` as a **streamed** `application/octet-stream`
  body (the 25 MiB cap of A1b, not the 16 MiB `BODY_LIMIT` of other calls; counted while streaming,
  413 past it), and `DELETE /api/attachments/{*path}` (JSON `{}`); the remote's 201, 409, 413, 415,
  507 pass through; `Sec-Fetch-Site: cross-site` stays 403.
- A2's upload and "Delete file" show again on a remote vault with a `write` role.

## Acceptance

- [ ] Upload and delete on a remote vault behave as on a local one (e2e in `remote.spec.ts`).
- [ ] Guard tests in `tests/remote_proxy.rs`: a body over 25 MiB is cut at 25 MiB (413, nothing
      kept upstream), a non-octet-stream upload is refused, a `..` path is a 400.
