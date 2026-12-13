---
title: "test(e2e): axe scan of the tree row menu and its dialogs"
status: ready
priority: P2
updated: 2026-12-13
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6, § 9 Q7 · split out of
[[tree-move-2b-remote-e2e]] (its third acceptance item). Size S.

## Goal

An accessibility scan in the browser of the tree row menu and the dialogs it opens.

## Why split

Adding the dependency needs a `pnpm add`, which the worker allowlist refuses (network): the
maintainer runs it, then a worker writes the test (maintainer, 2026-12-13: option 2).

## Decisions (owner, 2026-12-13)

- **C3.2 (a)** `@axe-core/playwright`, exact pin, dev dependency of the parity suite (root
  `package.json` + `pnpm-lock.yaml`).

## Blocked on

The maintainer running `pnpm add -D -w --save-exact @axe-core/playwright@<version>` (or allowing
it for a worker).

## Acceptance

- [ ] `@axe-core/playwright` pinned exactly in the root `package.json`, lockfile updated.
- [ ] An app-only test of `e2e/parity/tree-move.spec.ts` scans the row menu, Move to…, Rename…
      and Delete… at 375 and 1440 px, light and dark: no violation.
- [ ] A violation that needs UI work gets a card of its own (no silent deferral).
- [ ] `pnpm run test:parity -- --project=app` green on the host and in CI `parity-ui`.
