---
title: "epic: Rust core — one binary for VPS and laptop"
status: backlog
priority: P1
updated: 2026-12-07
---

PRD: [[../../prd/PRD-043-rust-core|PRD-043]] · Plan: [[../../plans/PLAN-043-rust-core|PLAN-043]] · ADR: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] · Decision: [[refactor-direction]]

## Goal

Replace the Node server, Postgres and the daemon sidecar with one Rust binary that serves the SPA, vaults, index/graph, MCP and auth, on a VPS (≤ 3 steps, 1 container) and a laptop (≤ 2 steps, 1 file).

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks. Total about 7–9 weeks.

| # | Card | Size | Blocked by | Phase |
| - | ---- | ---- | ---------- | ----- |
| R0 | [[rust-core-r0-no-nested-git-init]] | S | — | Node safety |
| R1 | [[rust-core-r1-vault-file-api]] | M | — | 1: Node front, Rust back |
| R2a | [[rust-core-r2a-index-read-api]] | M | R1 | 1 |
| R2b | [[rust-core-r2b-links-graph-search]] | M | R2a | 1 (kill-criterion check) |
| R3 | [[rust-core-r3-git-snapshot]] | M | R1 | 1 |
| R4a | [[rust-core-r4a-spa-front-door]] | M | R2b | 2: Rust front (solo) |
| R4b | [[rust-core-r4b-solo-lock]] | S | R4a | 2 |
| R5a | [[rust-core-r5a-team-mode]] | L | R4b | 2 (team instances switch) |
| R5b | [[rust-core-r5b-forward-auth]] | S | R4b | 2 |
| R6 | [[rust-core-r6-mcp-agent-api]] | M | R2b, R4b | 2 |
| R7 | [[rust-core-r7-migrate-from-v1]] | M | R5a, R6 | 2 |
| R8 | [[rust-core-r8-drop-node]] | M | R3, R5a, R5b, R6, R7 | 3: Rust only |

Rules (PLAN-043 § Avoiding a stall): one Rust slice in progress at a time; Node server feature-frozen (bug and security fixes only); each area moves to Rust only with a clean parity run; re-decide with the owner if R1 → R2b take more than about 4 weeks.

## Acceptance

- [ ] Every slice card above is `done`.
- [ ] PRD-043 success metrics measured and written in the PRD.
