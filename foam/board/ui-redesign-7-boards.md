---
title: "feat(web): restyle boards, autosave and a working Markdown toggle"
status: in-review
priority: P2
updated: 2026-12-08
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

Slice UI-7 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **S**). Epic: [[epic-ui-redesign]].

## Goal

Boards (Obsidian Kanban files) look and save like notes.

## Prototype reference

Match the prototype board `#/v/handbook/n/sprint-board` in Board and Markdown modes, also at 375px (toggle in the bottom bar). Parity items: [[epic-ui-redesign]] § Boards. The `cda-design-loop` pass compares both modes with the app at 375/768/1440.

## Acceptance

- [x] Columns on `surface`, cards on `canvas` with tag chips; every string through i18n in EN and FR (no hard-coded English/French mix, PRD-044 decision 1).
- [x] Autosave like notes (the manual Save button goes).
- [x] Board ⇄ Markdown uses the top-bar toggle; fixes today's loop where the board's Markdown view redirects back to `/boards/` (regression test).
- [x] Mobile (< 768px, owner 2026-12-07 "mobile tout en bas"): the Board ⇄ Markdown toggle stays visible, in UI-3's bottom bar (parity: `board.toggle`). The board caption does not say "top bar" there.
- [x] A11y: drag handles labelled; a keyboard alternative to move a card (card menu "Move to column…"); column title fields labelled.
- [x] `cda-design-loop` at 375/768/1440 on a board and its Markdown view: PASS or PASS_WITH_NITS.
- [x] Starts only after owner checkpoints 1 and 2 ([[epic-ui-redesign]] § Owner checkpoints).
- [x] **Parity tests**: this card's items and the `board` screen in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-7-boards`); each ticked epic checklist line names its passing test id.
- [x] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.

## Outcome (2026-12-08, PR #192)

- `NoteBoard.vue` shows the board or its whole file (Markdown mode), autosaves through
  `useBoardAutosave` (`expectedContentHash` after the first write, a 409 is shown, never
  overwritten). The old `KanbanBoard.vue` and its Save button are gone.
- The board never rendered in the browser before: `@fluffmind/kanban`'s full-file parser uses
  gray-matter, which calls Node's `Buffer`. The board now uses the package's body helpers
  (`parseKanbanBody`, `serializeKanbanBody`, newly exported), guarded by a test without `Buffer`.
- Design loop (375/768/1440, Board and Markdown, app next to the prototype): PASS_WITH_NITS.
  Nits, accepted as the card asks: the mobile caption says "bottom bar" (the prototype's says
  "top bar"); the app adds an "Add column" button after the last column and hover/focus actions
  (drag handle, card `⋯` menu, delete column) the read-only prototype has no need for.
