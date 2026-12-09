---
title: "feat(web): drag and drop in the file tree; e2e and docs"
status: in-review
priority: P2
updated: 2026-12-09
blocked_by: [tree-move-2-context-menu]
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 (drag and drop), § 10.
PR: #236.

## Goal

On desktop, a note or folder row drags onto a folder row or the vault root and moves there through
M2's move path; the whole feature is covered end to end and documented.

## Scope

- `VaultTreeItem.vue` / `VaultSidebar.vue`: native HTML5 drag and drop on fine pointers only
  (`(pointer: fine)`, not below 768 px); drag source = row; drop targets = folder rows and the root
  zone (the "Notes" header and the empty space under the tree; the first content root in a vault
  with `content_roots`, owner Q4); highlight token from `DESIGN.md`;
  600 ms hover expands a folder; edge autoscroll; invalid targets (itself, its current folder, a
  descendant, read-only, a remote vault not `online` or without `server.relink`) show no highlight and `dropEffect = "none"`; Esc
  cancels. The drop calls M2's move (same flush, toasts, refusals). Order stays alphabetical.
- Keyboard and touch: no new path (M2's menu); the docs say so.
- E2E (`e2e/parity/tree-move.spec.ts`, app target, against the binary): drag a note onto a folder
  and a folder onto the root (Playwright `dragTo`); files on disk moved, a linking note's bytes
  changed only in the link (read from disk), an embedded image still renders; drop on a descendant
  does nothing; one commit on a `git = "commit"` instance; a 375 px run shows no drag and the long
  press menu.
- Docs: `apps/docs/guide/organise-notes.md` (menu, Move to…, drag and drop, links that follow and
  which ones do not: frontmatter, code, HTML, other vaults; refusals; remote vaults; GitHub history),
  sidebar entry in the VitePress config; `CHANGELOG.md` [Unreleased]; PRD-047 § 10 metrics
  measured; PRD `shipped`.

## Acceptance

- [ ] Drag and drop moves notes and folders on desktop (Chromium, and checked by hand in Safari and
      Firefox, written in the PR); links follow (M1b). Chromium: done (e2e). Safari and Firefox by
      hand: owner (the worker that built it had no desktop browser; see the PR).
- [x] No drop on itself, its folder or a descendant; no drag for readers or below 768 px (readers:
      `vaultRights().move`, the same gate as Move to…, pinned by vitest).
- [ ] E2E green on CI (three local runs green); guide and CHANGELOG written; metrics in PRD-047.
      Three local runs green, guide, CHANGELOG and metrics written; CI: see the PR.
- [x] `cda-design-loop` at 1440 (drag states) and 375 (no drag), both themes.

## Notes

- The drop target rule is `utils/palette.ts` `moveTarget`, shared with Move to…'s folder list;
  the drop calls `useShell().moveInto`, Move to…'s own path (flush, ask, toasts, refusals).
- Guard check by hand: with `moveTarget`'s descendant clause removed, the e2e drag test fails on
  "a folder over its own child folder: no highlight" (2026-12-09).

## Guard tests

- The e2e drag cases above; the "descendant" case fails if the drop-target check is removed
  (checked once by hand, noted in the PR).
