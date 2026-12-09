---
title: "feat(server, web): relay remote live events and reconnect SSE after an outage"
status: in-review
priority: P1
updated: 2026-12-09
blocked_by: [remote-servers-3-proxy]
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 6 ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 2, 6–7. Split out of RS3
(review of #205).

## Goal

A remote vault updates live like a local one, and live updates come back by themselves after the
remote, the network or the local binary drops.

## Scope

- Local `/api/events?vault=<server>~<vault>`: same interception and checks as RS3 (loopback
  `Host`, `Sec-Fetch-Site`, local session). Opens one upstream `GET <origin>/api/events?vault=<v>`
  per local subscriber with the device bearer, rewrites `workspaceId` to the local id, and closes
  the local stream on upstream end, idle 90 s, or an event over 64 KiB. Event streams do **not**
  count in the 8 calls in flight; ≤ 16 streams per remote (the 17th → 503, the SPA retries
  later). Upstream 401 → status `signed-out`, stream closed.
- `useVaultInvalidate.ts` (applies to local vaults too): an `EventSource` stops for good after an
  HTTP error or a non-`text/event-stream` answer (it only retries a dropped 200 stream), and the
  current code has no `onerror`. Add: on `error` with `readyState === CLOSED`, reconnect with
  backoff (1 s, doubling to 30 s, reset after a message), stop on unmount or vault change; on
  reconnect, call `onInvalidate({ reason: "index" })` once so the page refetches what it missed.

## Acceptance

- [x] A save on the remote appears as an event on the local stream with the local id (server test
      against a second in-process instance).
- [x] Remote stopped then restarted: the SPA's stream reconnects and the next remote save
      refreshes the page (unit test with a fake `EventSource`; e2e in RS6).
- [x] Clippy, fmt, `cargo test`, `pnpm lint`, `pnpm test` green.

PR: https://github.com/chatondearu/fluffmind/pull/221

Notes: `remote::stream` / `remote::pump` (tests in `tests/remote_proxy.rs` and `remote.rs`);
`useVaultInvalidate` keeps its API, its reconnecting core is `vaultEvents`
(`useVaultInvalidate.test.ts`). The relayed stream also ends with the local session (like a
local stream), and the `index` refresh also follows the browser's own retry of a dropped 200
stream (events may have been missed there too). Only `GET` opens a stream (405 otherwise).
Review of #221: events are cut in linear time (`Blocks`, byte-by-byte test); a stream the
remote ends within 10 s makes the next one wait (`Backoff`, 503 + `Retry-After`, 2 s → 30 s);
the SPA's delay goes back to 1 s on `open` and its `index` refresh runs at most once per 10 s
(deferred, never dropped); an app that stops reading is let go after 90 s, the other ends still
checked meanwhile; removing a remote ends its streams.

## Guard tests

- Server: `workspaceId` rewritten; a 64 KiB+ event closes the stream; 17th stream → 503 while 8
  plain calls still pass; upstream 401 → stream closed and status `signed-out`; the device revoked
  on the remote (RS1) → the local stream ends.
- Unit (`useVaultInvalidate`): a closed source reconnects with growing delays; a message resets
  the delay; unmount stops retries; reconnect triggers one `index` invalidate.
