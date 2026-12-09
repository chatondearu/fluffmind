---
title: "test(e2e): tree row menu on a remote vault, a read member, and an axe pass"
status: backlog
priority: P2
updated: 2026-12-09
blocked_by: [tree-move-2-context-menu]
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 · split out of
[[tree-move-2-context-menu]] (M2 shipped the behaviour, pinned by vitest only).

## Goal

The browser checks M2 left: the row menu on a remote vault and for a `read` member, and an
accessibility scan of the menus and dialogs.

## Acceptance

- [ ] `e2e/parity/tree-move.spec.ts` (or `remote.spec.ts`): Move to… a note and a folder on the
      remote instance (`server~vault`), links rewritten there, tabs and URL follow.
- [ ] A remote whose `/health` has no `relink` shows no Move to… or Rename (New here, Delete stay);
      an offline remote's write shows the RS6 sentence.
- [ ] A `read` member (team instance) sees no writing item and no folder menu.
- [ ] An axe scan (a dev dependency the parity suite runs) of the row menu, Move to…, Rename…,
      Delete… at 375 / 1440, both themes: no violation.
