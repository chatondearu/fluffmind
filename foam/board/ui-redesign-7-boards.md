---
title: "feat(web): restyle boards, autosave and a working Markdown toggle"
status: in-progress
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

- [ ] Columns on `surface`, cards on `canvas` with tag chips; every string through i18n in EN and FR (no hard-coded English/French mix, PRD-044 decision 1).
- [ ] Autosave like notes (the manual Save button goes).
- [ ] Board ⇄ Markdown uses the top-bar toggle; fixes today's loop where the board's Markdown view redirects back to `/boards/` (regression test).
- [ ] Mobile (< 768px, owner 2026-12-07 "mobile tout en bas"): the Board ⇄ Markdown toggle stays visible, in UI-3's bottom bar (parity: `board.toggle`). The board caption does not say "top bar" there.
- [ ] A11y: drag handles labelled; a keyboard alternative to move a card (card menu "Move to column…"); column title fields labelled.
- [ ] `cda-design-loop` at 375/768/1440 on a board and its Markdown view: PASS or PASS_WITH_NITS.
- [ ] Starts only after owner checkpoints 1 and 2 ([[epic-ui-redesign]] § Owner checkpoints).
- [ ] **Parity tests**: this card's items and the `board` screen in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-7-boards`); each ticked epic checklist line names its passing test id.
- [ ] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.
