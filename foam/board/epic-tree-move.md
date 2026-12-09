---
title: "epic: reorganise the file tree (context menu, drag and drop, links that follow)"
status: backlog
priority: P1
updated: 2026-12-09
---

PRD: [[../../prd/PRD-047-tree-move|PRD-047]] · ADR: [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] (proposed)

## Goal

Like Obsidian / Notion: right-click (or `⋯`, or long press) a note or folder row for Move to…,
Rename, New note / folder here, Open in split, Copy link, Delete; drag a row onto a folder or the
vault root; and every link that pointed to the moved item still works, with no other byte changed
and one commit per move (owner D1a–D5a, 2026-12-09).

## Gate

Owner decisions D1a–D5a recorded in PRD-047 § 2 (2026-12-09). Open questions PRD-047 § 9 Q1–Q3
have recommendations; M1 does not depend on them (Q1 and Q3 are SPA behaviour in M2, Q2 a
non-goal unless the owner says otherwise). ADR-028 goes `accepted` with the owner's review of
this PR.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks. One slice in progress at a time.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| M1 | [[tree-move-1-server-links]] | L | — | server (rewrite, guards, `PUT` 409, events, relay test) |
| M2 | [[tree-move-2-context-menu]] | M | M1 | SPA (row menu, Move to…, Rename, New here, Delete, tabs follow) |
| M3 | [[tree-move-3-drag-drop]] | M | M2 | SPA (drag and drop) + e2e + docs |

Supersedes [[ui-redesign-tree-folder-actions]] (D1a).

## Acceptance

- [ ] M1–M3 `done`.
- [ ] PRD-047 § 10 metrics measured and written in the PRD (M3; PRD `shipped`).
- [ ] ADR-028 `accepted`.
- [ ] Root `AGENTS.md` (move routes, rewrite, refusals, `PUT` rule, events), `apps/web/AGENTS.md`
      (§ App shell: the row menu, drag and drop), user guide, `CHANGELOG.md`.

## Deferred work

- (none yet)
