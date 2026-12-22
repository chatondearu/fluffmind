---
title: "epic: note version history, restore and Recently deleted"
status: ready
priority: P1
updated: 2026-12-16
github_issue: 368
blocked_by:
  - 364
---

PRD: [[../prd/PRD-054-note-history-and-trash|PRD-054]] · Plan:
[[../plans/PLAN-054-note-history-and-trash|PLAN-054]] · ADR:
[[../decisions/ADR-036-version-store|ADR-036]] (proposed; amends ADR-021 § 6).

## Goal

Notion-like history on every vault, Git or not: one version per author editing session, a History
panel per note (preview, diff, restore), a per-vault Recently deleted view, retention per vault
(30 days with Git, unlimited without).

## Gate

Maintainer decisions QH1 b, QH2 a, QH3 a, QH4 a, QH5 a+c, QH5-bis a (2026-12-16) and planner
gaps H1 a, H2 a, H3 b, H4 b', H5 a, H6 a, H7 b, H8 b (2026-12-17; PRD-054 § Decisions). Shares the session clock, actor and
identity of [[epic-git-attribution]] (PRD-053): hist-1 waits for snap-1 (#364).

## Slices, in order

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| H1 | [[history-1-store]] (#369) | L | #364 | server: `history.db`, shared session clock, capture, retention |
| H2 | [[history-2-api-restore]] (#370) | M | H1 | server: history routes, restore, delete / clear |
| H3 | [[history-3-trash-api]] (#371) | L | H1 | server: trash on every delete, trash routes |
| H4 | [[history-4-history-ui]] (#372) | L | H2, H3 (`history` flag) | SPA: History panel, diff, retention setting |
| H5 | [[history-5-trash-ui]] (#373) | M | H3, H4 | SPA: Recently deleted; docs, ADR accepted |
| H6 | [[history-6-agent-tools]] (#375) | M | H2 | agents: `list_versions` / `restore_version` (MCP, REST, CLI) |

H2, H3 and H6 (after H2) may run in parallel; H4 before H5 keeps the note page and Settings files
out of two PRs.

## Acceptance

- [ ] H1–H6 `done`.
- [ ] ADR-036 `accepted`, PRD-054 `shipped`; root `AGENTS.md`, user guide, `CHANGELOG.md` updated.

## Deferred work

- [[history-4b-history-read-member-e2e]]: the `read` / `write` member browser check of the History
  panel (needs a team-mode instance; the owner path is covered by `e2e/parity/history.spec.ts`).
- [[history-5b-editor-file-delete-trash-copy]]: the editor's own "Delete file" confirm (image block,
  file chip) still has the old wording and no "Delete permanently" second confirm; the tree's and
  media page's delete confirms are done in H5.
