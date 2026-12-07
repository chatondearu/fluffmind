---
title: "Decide: refactor direction — simpler setup for VPS + laptop"
status: backlog
priority: P1
updated: 2026-12-07
---

## Goal

Pick the direction that makes FluffMind simpler to set up and run, both on a VPS and on a single laptop. Full audit and options: [[../architecture/refactor-direction-2026-12|Refactor direction 2026-12]]. Draft ADR: [[../decisions/ADR-021-lean-core-files-first|ADR-021]] (proposed).

Baseline today: a hosted multi-user install takes about 20 steps, 3–4 containers and 5 secrets. The laptop takes 3 steps, but its edits fork into `writers/device/solo/`.

## Owner decision (answer each with a number)

**D1 — Direction**

1. **A — Lean core** (recommended). One Node process, N vaults from config, a save writes only the file, Git is an optional snapshot. Postgres, the GitHub App, admin and mesh are parked. Size M.
2. B — Rust core. A single native binary serves an SPA, the API and MCP. Size L–XL.
3. C — Prune in place. Keep Nuxt + auth + daemon, finish mesh-live, drop git-live. Size M.

**D2 — Other humans log in on the VPS?**

1. No, owner + agents only (recommended; matches A as written).
2. Yes, a few. Add a "users in config" slice (hashed passwords, no orgs or invitations).
3. Yes, real teams. Keep Better Auth (this points to C).

**D3 — VPS auth mechanism under A**

1. Owner secret + session cookie (recommended).
2. Trust a forward-auth header from a reverse proxy (Coolify, Authelia, Tailscale).
3. Both.

**D4 — Rust daemon + iroh**

1. Park on tag `archive/mesh-2026-11`, delete from `main` in S5b (recommended).
2. Keep it in the tree, frozen, outside CI.
3. Keep it as an optional sidecar from day one (adds back a service and enrolment).

**D5 — Ship S0 safety fixes now, before D1?**

1. Yes (recommended). These are fail-fast on an open public bind, no nested `git init`, and portable `--no-daemon` by default.
2. No, fold them into the chosen direction.

## Acceptance

- [ ] Owner answered D1–D5 on this card.
- [ ] If D1 = A: ADR-021 is accepted, the superseded ADRs are marked, and a PRD with plan cards for slices S0–S5b is created.
- [ ] If D1 = B or C: ADR-021 is rejected and a new ADR is drafted for the chosen option.
