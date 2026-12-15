---
title: "epic: coding agents read and write project docs through Fluffmind, the single Git writer"
status: backlog
priority: P1
updated: 2026-12-15
---

PRD: [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] · ADR:
[[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] (proposed) · Owner
decisions D1–D3 (2026-12-15) in PRD-052 § Decisions.

## Goal

Agents (any CLI with a shell, or MCP) read and write a project's PRDs, plans, ADRs and cards
through Fluffmind instead of editing `foam/` in a worktree; Fluffmind is the only writer and syncs
to Git, so owner and agent edits never conflict. Local desktop and server alike.

## Gate

Q1–Q3 in PRD-052 § Open questions. Q1 changes A2's desktop step, Q2 gates A7, Q3 gates A6's
push to the default branch. A1 starts without them.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| A1 | [[agents-1-api-gaps]] | M | — | server: hash, create (template), patch, query, move on REST + MCP |
| A2 | [[agents-2-cli]] | M–L | A1, Q1 | binary: `fluffmind note` and `fluffmind agent`, resolution D1, mapping file, tokens; Node CLI removed |
| A3 | [[agents-3-single-writer]] | M | A2 | binary: per-vault process lock, `mcp` stdio refusal, GitHub writer marker |
| A4 | [[agents-4-outbox]] | M | A2, A3 | binary: outbox, retry, fallbacks `--git` / `--local`, reconciliation |
| A5 | [[agents-5-desktop-cli-path]] | S–M | A2 | server + SPA: "Install the `fluffmind` command" (macOS, Windows) |
| A6 | [[agents-6-pilot-docs]] | S | A4, A5, Q3, kit K1–K3 | this repo's `foam/` through Fluffmind; docs, skill, AGENTS.md |
| A7 | [[agents-7-remote-vault-relay]] | M | A2, Q2 | server: desktop relays `/api/agent/*` for `<server>~<vault>` |

Kit side (other repo, not cards of this board's code): [[agents-kit-brief]]. A6 needs its K1–K3.

## Acceptance

- [ ] A1–A6 `done`; A7 `done` or dropped by Q2 (b).
- [ ] ADR-034 `accepted` once A3 ships its rules.
- [ ] PRD-052 success metrics measured after the pilot's 4 weeks.

## Deferred work

- Per-OS installers, signing: [[desktop-installers]] (D3, later).
- Browser-approval CLI login, agent delete, two-writer detection on WebDAV/S3 `sync`: PRD-052
  non-goals, no card.
