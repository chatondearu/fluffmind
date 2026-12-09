---
title: "feat(server): proxy remote vault calls (<server>~<vault>)"
status: in-review
priority: P1
updated: 2026-12-09
blocked_by: [remote-servers-2-registry]
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 6, 7 c, e ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 1–2, 5–7. Server only, plain
request/response calls; live events are [[remote-servers-4-event-relay]]. The SPA already works
on any vault id, so remote vaults are usable by URL (without live updates) at the end of this card.

## Goal

Every UI vault call on `<server>~<vault>` reaches the remote with its device credential and comes
back unchanged, writes included; failures map to `offline` / `signed-out`.

## Scope

- Local `GET /api/vaults` appends each remote's vaults:
  `{ id: "<server>~<vault>", name, role, server: { id, name }, status }` from the cached status
  (never waits > 2 s; a background probe refreshes stale entries in parallel). An unreachable
  server lists its remembered vaults (RS2's `vaults`, PRD-045 Q1) as `offline`.
- Interception after the local `gate` (local lock and loopback rules first): a request whose
  `?vault=` (or the `/api/vaults/{v}/prefs/pins` path segment) contains `~` goes to the proxy,
  never to the local handlers. Split on the first `~`, both halves pass `is_valid_id`, unknown
  server → 404. Like `/api/remotes*`: 403 to a non-loopback `Host` (whatever the lock) and to
  `Sec-Fetch-Site: cross-site`.
- Allowlist (the ADR-025 contract, next to `REMOTE_API`): `/api/notes[/…]`, `/api/folders[/…]`,
  `/api/graph`, `/api/search`, `/api/daily-template`, `/api/sync-status`, `/api/sync/snapshot`,
  `/api/vaults/{v}/prefs/pins` (and `/api/events`, served by RS4). Anything else with a remote
  vault → 404. If [[attachments-1a-serve-list]] / [[attachments-1b-upload]] are done first: also `/api/attachments[/…]`
  (ADR-026 § 8: answer headers `Content-Disposition` and `ETag` kept, local `nosniff` / CSP /
  CORP set on the answer). Read-only here (list and serve); relaying the upload (streamed,
  25 MiB cap, `application/octet-stream`) and the `DELETE` of PRD-046 Q5 is on
  [[remote-servers-6-offline-edits-e2e]].
- Upstream `<origin>/api/<path>?<query with vault=<remote id>>`, method and JSON body kept;
  headers forwarded: `Content-Type`, `Accept`, `Authorization: Bearer <device>`, a fixed
  `User-Agent`; answered: status, `Content-Type`, `Retry-After`, body (≤ 32 MiB). ≤ 8 calls in
  flight per remote (a 9th waits up to the call timeout, then `offline`).
- Status mapping: remote 401 → `502 { error, reason: "signed-out", server }` + token dropped;
  connect error / timeout / 502–504 → `502 { reason: "offline", server }`; 403 and 409 and 4xx
  pass through.

## Acceptance

- [x] Against a second in-process instance (team mode, a `write` and a `read` grant): list, read,
      create, save (with `expectedContentHash`), rename, delete notes and folders, graph, search,
      tags, daily template, pins, snapshot status — same JSON as calling the remote directly.
- [x] Clippy, fmt, `cargo test`, `pnpm run parity` clean.

PR: https://github.com/chatondearu/fluffmind/pull/216

Notes: tags have no route of their own (they come in the note list's frontmatter, compared with
it). Attachments (A1a merged first): list and file relayed read-only, `Content-Disposition` and
`ETag` kept, the local `attachments::safe_headers` set, `If-None-Match` passed (a 304 comes
back); A1b's upload and delete answer 405 on a remote vault, relaying them is
[[remote-servers-6-offline-edits-e2e]]'s (ADR-026 § 8: streamed, 25 MiB). Review
of #216: 502 reasons `timeout`, `too-large`, `redirect` leave the stored status alone. The
error's `server` is `{ id, name }`, as in `GET /api/vaults`.

## Guard tests

- A path outside the allowlist with a remote vault → 404, no upstream request.
- `?vault=a~b~c`, `?vault=~b`, `?vault=a~`, `?vault=a%7Eb`, a note id with `..` → refused or kept
  inside the remote vault (the remote answers its own 400).
- The local `Cookie` and the local bearer never reach the remote; a remote `Set-Cookie` never
  reaches the browser.
- Remote 401 → local 502 `signed-out` (never 401), status flips, the next call sends no token.
- Remote stopped → 502 `offline` within the connect timeout; local vaults keep answering.
- `read` grant: a save → 403 passed through; stale hash → 409 passed through.
- A locked local instance: the proxy needs the local session like any UI call; `Host:
  evil.example` with that session → 403; `Sec-Fetch-Site: cross-site` → 403.
