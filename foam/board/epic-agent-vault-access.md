---
title: "epic: coding agents read and write project docs through Fluffmind, the single Git writer"
status: backlog
priority: P1
updated: 2026-12-15
---

PRD: [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] · ADR:
[[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] (proposed) · Owner
decisions D1–D4 (2026-12-15) in PRD-052 § Decisions; refinements R1–R2 and proposals P1–P2 there.

## Goal

Agents (any CLI with a shell, or MCP) read and write a project's PRDs, plans, ADRs and cards
through Fluffmind instead of editing `foam/` in a worktree; Fluffmind is the only writer and syncs
to Git, so owner and agent edits never conflict. Local desktop (an opt-in agent service) and server
alike.

## Gate

Q2–Q3, R1–R2 and P1–P2 in PRD-052. Q2 gates A10, Q3 gates A9's push to the default branch, R1–R2
shape A7's fallbacks, P1 A5's Homebrew handling, P2 A6's permission errors. A1 and A2 start
without them.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| A1 | [[agents-1-single-writer]] | M | — | server: process lock on the canonical vault root, `mcp` stdio refusal, owner-claimed writer marker (closes today's `serve` + `mcp` race) |
| A2 | [[agents-2-api-gaps]] | M | note-frontmatter-patch-style | server: hash, create (template), strict frontmatter patch, query, move on REST + MCP |
| A3 | [[agents-3-cli-commands]] | M | A2 | binary: `fluffmind note` and `fluffmind agent login` against an explicit server; Node CLI removed |
| A4 | [[agents-4-settings-page]] | M | A3 | SPA + server: app-wide Settings → Agents, every vault with its access switch (off by default); desktop switch writes the CLI credential |
| A5 | [[agents-5-desktop-service]] | M–L | A1, A4, P1 | desktop: opt-in always-on agent service (LaunchAgent, logon task, systemd user unit), window reuses it, Homebrew coexistence |
| A6 | [[agents-6-cli-resolution]] | M | A3, A5, P2 | binary: `.fluffmind.toml`, D1 resolution (server, else the local service), permission state vs outage |
| A7 | [[agents-7-outbox]] | M | A6, A1, R1–R2 | binary: outbox (outages only), retry, fallbacks `--git` / `--local`, reconciliation, settle |
| A8 | [[agents-8-desktop-cli-path]] | S–M | A3 | server + SPA: "Install the `fluffmind` command" (macOS, Windows) on the same page |
| A9 | [[agents-9-pilot-docs]] | S | A7, A8, Q3, kit K1–K3, K5 | this repo's `foam/` through Fluffmind; `mapped-folder` PR check; docs, skill, AGENTS.md |
| A10 | [[agents-10-remote-vault-relay]] | M | A6, Q2 | server: desktop relays `/api/agent/*` for `<server>~<vault>` |

Kit side (other repo): [[agents-kit-brief]]. A9 needs its K1–K3 and K5.

## Acceptance

- [ ] A1–A9 `done`; A10 `done` or dropped by Q2 (b).
- [ ] ADR-034 `accepted` after the pilot (A9), once its four weeks confirm the rules.
- [ ] PRD-052 success metrics measured after the pilot's 4 weeks.

## Deferred work

- Per-OS installers, signing: [[desktop-installers]] (D3, later).
- Browser-approval CLI login, agent delete, two-writer detection on WebDAV/S3 `sync`: PRD-052
  non-goals, no card.
