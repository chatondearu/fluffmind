---
title: "Decide: refactor direction — simpler setup for VPS + laptop"
status: done
priority: P1
updated: 2026-12-07
---

## Goal

Pick the direction that makes FluffMind simpler to set up and run, both on a VPS and on a single laptop. Full audit and options: [[../architecture/refactor-direction-2026-12|Refactor direction 2026-12]].

Baseline today: a hosted multi-user install takes about 20 steps, 3–4 containers and 5 secrets. The laptop takes 3 steps, but its edits fork into `writers/device/solo/`.

**Decision taken 2026-12-07 → option B (Rust core).** ADR: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] (accepted). PRD: [[../../prd/PRD-043-rust-core|PRD-043]]. Plan: [[../../plans/PLAN-043-rust-core|PLAN-043]]. Execution: [[epic-rust-core]].

## Owner decisions 2026-12-07 (paraphrased in English from the owner's chat answers)

- **D1 = B, full**: Rust core — one native binary (axum) serving the SPA (Nuxt generate), vault API, index/graph, MCP (`rmcp`) and auth, for both shapes (VPS and standalone laptop).
- **D2 = 3 + solo**: team management must be possible (users, teams/orgs, invitations) on a VPS, AND a solo mode. In solo/app mode **no account is required**; the user may optionally protect access to their vault(s) with a **master password or a PIN**.
  Owner's exact words: « gestion d'équipe possible et mode solo aussi. si solo app pas de compte obligatoire mais au moins un mdp maître ou un code pin si l'utilisateur veut sécuriser l'accès à son ou ses vault »
- **D3 = 3**: both auth mechanisms — owner/user secret + session cookie, and trusted forward-auth header from a reverse proxy (Coolify/Authelia/Tailscale), each opt-in by config.
- **D4 = 2**: the Rust daemon + iroh stay in the tree, **frozen** (outside CI if needed) for now — not deleted, not parked on a tag only. Under B the Rust crate becomes the server base; mesh sync stays a later optional module.
- **D5 = 1**: S0 done (#162).

Follow-up answers on the PRD's seven questions (same day) are recorded in [[../../prd/PRD-043-rust-core|PRD-043]] § Decisions: Node feature freeze; new crate `crates/fluffmind-server`; no kill criterion; no OIDC; PIN on loopback only; only the owner used mesh-live; laptop Git from the host only.

## Options that were offered

**D1 — Direction**

1. A — Lean core (the audit's recommendation). One Node process, N vaults from config, a save writes only the file, Git is an optional snapshot. Postgres, the GitHub App, admin and mesh are parked. Size M.
2. **B — Rust core (chosen).** A single native binary serves an SPA, the API and MCP. Size L–XL.
3. C — Prune in place. Keep Nuxt + auth + daemon, finish mesh-live, drop git-live. Size M.

**D2 — Other humans log in on the VPS?**

1. No, owner + agents only.
2. Yes, a few. Add a "users in config" slice (hashed passwords, no orgs or invitations).
3. **Yes, real teams (chosen, plus a no-account solo mode).**

**D3 — VPS auth mechanism**

1. Owner secret + session cookie.
2. Trust a forward-auth header from a reverse proxy (Coolify, Authelia, Tailscale).
3. **Both (chosen).**

**D4 — Rust daemon + iroh**

1. Park on tag `archive/mesh-2026-11`, delete from `main`.
2. **Keep it in the tree, frozen, outside CI if needed (chosen).**
3. Keep it as an optional sidecar from day one.

**D5 — Ship S0 safety fixes now, before D1?**

1. **Yes (chosen; shipped in #162).**
2. No, fold them into the chosen direction.

## Acceptance

- [x] Owner answered D1–D5 on this card.
- [x] D1 = B: ADR-021 is rewritten for option B and accepted; superseded, amended and frozen ADRs are marked.
- [x] A PRD (PRD-043), a plan (PLAN-043) and one board card per slice (R0–R8) plus an epic card exist.
