---
title: "feat(server): proxy remote vaults (<server>~<vault>) and relay their live events"
status: backlog
priority: P1
updated: 2026-12-08
blocked_by: [remote-servers-2-registry]
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 6, 7 c, e ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 1–2, 6–7. Server only: the SPA
already works on any vault id, so remote vaults are usable by URL at the end of this card.

## Goal

Every UI vault call on `<server>~<vault>` reaches the remote with its device credential and comes
back unchanged, writes and SSE included; failures map to `offline` / `signed-out`.

## Scope

- Local `GET /api/vaults` appends each remote's vaults:
  `{ id: "<server>~<vault>", name, role, server: { id, name }, status }` from the cached status
  (never waits > 2 s; a background probe refreshes stale entries in parallel).
- Interception after the local `gate` (local lock and loopback rules first): a request whose
  `?vault=` (or the `/api/vaults/{v}/prefs/pins` path segment) contains `~` goes to the proxy,
  never to the local handlers. Split on the first `~`, both halves pass `is_valid_id`, unknown
  server → 404.
- Allowlist (the ADR-025 contract, next to `REMOTE_API`): `/api/notes[/…]`, `/api/folders[/…]`,
  `/api/graph`, `/api/search`, `/api/daily-template`, `/api/sync-status`, `/api/sync/snapshot`,
  `/api/events`, `/api/vaults/{v}/prefs/pins`. Anything else with a remote vault → 404.
- Upstream `<origin>/api/<path>?<query with vault=<remote id>>`, method and JSON body kept;
  headers forwarded: `Content-Type`, `Accept`, `Authorization: Bearer <device>`, a fixed
  `User-Agent`; answered: status, `Content-Type`, `Retry-After`, body (≤ 32 MiB).
- Status mapping: remote 401 → `502 { error, reason: "signed-out", server }` + token dropped;
  connect error / timeout / 502–504 → `502 { reason: "offline", server }`; 403 and 409 and 4xx
  pass through.
- SSE: `/api/events?vault=<server>~<vault>` opens one upstream stream per local subscriber,
  rewrites `workspaceId` to the local id, closes on upstream end, idle 90 s or an event over
  64 KiB (the SPA's `EventSource` reconnects).

## Acceptance

- [ ] Against a second in-process instance (team mode, a `write` and a `read` grant): list, read,
      create, save (with `expectedContentHash`), rename, delete notes and folders, graph, search,
      tags, daily template, pins, snapshot status — same JSON as calling the remote directly.
- [ ] A save on the remote appears as an SSE event on the local stream with the local id.
- [ ] Clippy, fmt, `cargo test`, `pnpm run parity` clean.

## Guard tests

- A path outside the allowlist with a remote vault → 404, no upstream request.
- `?vault=a~b~c`, `?vault=~b`, `?vault=a~`, `?vault=a%7Eb`, a note id with `..` → refused or kept
  inside the remote vault (the remote answers its own 400).
- The local `Cookie` and the local bearer never reach the remote; a remote `Set-Cookie` never
  reaches the browser.
- Remote 401 → local 502 `signed-out` (never 401), status flips, the next call sends no token.
- Remote stopped → 502 `offline` within the connect timeout; local vaults keep answering.
- `read` grant: a save → 403 passed through; stale hash → 409 passed through.
- A locked local instance: the proxy needs the local session like any UI call.
