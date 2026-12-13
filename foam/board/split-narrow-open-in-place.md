---
title: "fix(web): under 768px, Open to the right / Alt-click opens in place"
status: review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-media]] § Deferred work · follow-up of [[media-6-split-pane-files]] (review of PR #311,
owner decision 2026-12-13). Size S.

## Goal

Below 768px, Alt-click and the row menu's "Open to the right" (notes and files) open the target in
place, as a plain click does, instead of a split the narrow layout hides.

## Today

Under 768px the split is not shown (`DESIGN.md` § Responsive), yet Alt-click on a note or file row,
Alt-click on an embedded image / file chip, and the row menu's "Open to the right" still fill the
right pane: the click seems to do nothing.

## Decisions (owner, 2026-12-13)

- Below 768px these actions open in place (same as a plain click). The menu item may stay; it opens
  in place there.

## Acceptance

- [x] At a viewport under 768px, Alt-click on a note row, a file row or an embedded image / file
      chip, and "Open to the right" in a note's or a file's row menu, open the target in the left
      pane (note page or media page), as a plain click does; no hidden split is set.
- [x] At 768px and above, behaviour unchanged (right pane).
- [x] Unit test for the width rule (`useShell.test.ts` or `tree-menu.test.ts`: under 768px →
      in place, else split).
- [x] Parity test on the `app` target at 375px (`e2e/parity/media.spec.ts` or `tree-move.spec.ts`):
      Alt-click a file row and "Open to the right" on a note row both navigate in place.

## Done

`useShell().openSplit` asks `tree-menu.ts` `splitOpens(narrow, noteOnLeft)` (the shell's 768px
query, `NARROW_QUERY`, also used by `useMobile`): every way into the split (row Alt-click and menu,
an embed's Alt-click, a wikilink's Alt-click, the palette's "Open a note to the right…") opens in
place under 768px.
