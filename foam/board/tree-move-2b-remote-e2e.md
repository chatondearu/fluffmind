---
title: "test(e2e): tree row menu on a remote vault, a read member, and an axe pass"
status: in-review
priority: P2
updated: 2026-12-13
blocked_by: [remote-servers-attachment-writes]
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6, § 9 Q7 · split out of
[[tree-move-2-context-menu]] (M2, shipped #234, pinned by vitest only). Size M. Release:
2.0.0-beta.7.

## Goal

The browser checks M2 left: the row menu on a remote vault and for a `read` member, and an
accessibility scan of the menus and dialogs.

## Today

- The SPA already hides Move to… and Rename on a remote without `relink` (`utils/tree-menu.ts`,
  unit-tested in `tree-menu.test.ts`); the real binary always sends `relink: true`.
- `remote.spec.ts` starts a team remote per test and covers RS6 offline edits, no tree-row Move.
  The team instance (project `app-team`, Linus `read` on Archive, `instances.mjs`) exists.
- No axe dependency in any `package.json`.
- Since media-2, file rows have a menu too.

## Decisions (owner, 2026-12-13)

- **C3.1 (a)** The no-`relink` case stays unit-tested only (no stub server).
- **C3.2 (a)** `@axe-core/playwright`, exact pin, dev dependency of the parity suite; scans the row
  menu, Move to…, Rename…, Delete… at 375 / 1440, both themes.
- **C3.3 (a)** Runs after [[remote-servers-attachment-writes]] and checks remote file rows' write
  items too.

## Acceptance

- [ ] `remote.spec.ts` (or `tree-move.spec.ts`): Move to… a note and a folder on the remote
      instance (`server~vault`), links rewritten there, tabs and URL follow; a file row's Move,
      Rename and Delete on the remote; an offline remote's write shows the RS6 sentence.
- [ ] A `read` member (team instance) sees no writing item and no folder menu.
- [ ] Axe: no violation on the scanned menus and dialogs at 375 / 1440, light and dark. Moved to
      [[tree-move-axe-audit]] (maintainer, 2026-12-13: the dependency needs a maintainer `pnpm add`).
- [ ] `pnpm run test:parity -- --project=app` (and `app-team`) green on the host and in CI
      `parity-ui`; `e2e/parity/status.json` untouched unless an item is ticked.

## Overlaps

`remote.spec.ts` with [[remote-servers-attachment-writes]] (hence the block);
`tree-move.spec.ts` with [[media-6-split-pane-files]] (separate tests: rebase).
