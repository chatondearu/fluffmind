---
title: "feat(core): opt-in forward-auth header from trusted proxies"
status: in-progress
priority: P2
updated: 2026-12-07
blocked_by: [rust-core-r4b-solo-lock]
---

Slice R5b of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **S**). Epic: [[epic-rust-core]].

## Goal

Behind Coolify, Authelia or Tailscale, FluffMind trusts a configured identity header from configured proxy addresses only (owner D3).

## Acceptance

- [ ] Config: header name, trusted CIDRs, auto-create users on/off; works with `users` (maps to a user) and the solo lock (maps to the owner).
- [ ] Test: header from a trusted address → logged in; same header from another address → stripped, 401.
- [ ] Test: auto-create off + unknown user → 403 with a clear message.
