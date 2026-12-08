---
title: "epic: remote servers in the local app (proxy + per-device sign-in)"
status: in-progress
priority: P1
updated: 2026-12-08
---

PRD: [[../../prd/PRD-045-remote-servers|PRD-045]] · ADR: [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] (accepted)

## Goal

The local app (solo, loopback) shows the vaults of one or more remote FluffMind servers in its
vault switcher, labelled per server, read and written live through the local binary, signed in
with the remote password; an unreachable server shows "offline" (owner R1a, R2b, R3a, R4).

## Gate

Passed 2026-12-08: the owner answered PRD-045 § 9 (Q1–Q8 = yes, every recommendation) and
accepted ADR-025. RS1 is `ready`.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks. One slice in progress at a time.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| RS1 | [[remote-servers-1-device-login]] | M–L | — | remote server |
| RS2 | [[remote-servers-2-registry]] | M | RS1 | local server |
| RS3 | [[remote-servers-3-proxy]] | M | RS2 | local server |
| RS4 | [[remote-servers-4-event-relay]] | S–M | RS3 | local server + SPA SSE reconnect |
| RS5 | [[remote-servers-5-switcher-ui]] | M | RS4 | SPA |
| RS6 | [[remote-servers-6-offline-edits-e2e]] | M | RS5 | SPA + e2e + docs |

RS1 ships alone in a release first: the owner's Dedibox must run it before RS2 can be tried
against it. Independent of the in-flight desktop-mode work (everything runs under
`fluffmind serve` on loopback).

## Acceptance

- [ ] RS1–RS6 `done`.
- [ ] PRD-045 success metrics checked on the owner's laptop against the Dedibox, written in the PRD.
- [x] ADR-025 `accepted` (owner 2026-12-08).
- [ ] AGENTS.md describes the remote registry, the proxy and the
      device credential.
