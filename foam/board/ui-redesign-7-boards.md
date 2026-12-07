---
title: "feat(web): restyle boards, autosave and a working Markdown toggle"
status: backlog
priority: P2
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-3-app-shell]
---

Slice UI-7 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **S**). Epic: [[epic-ui-redesign]].

## Goal

Boards (Obsidian Kanban files) look and save like notes.

## Prototype reference

Match the prototype board `#/v/handbook/n/sprint-board` in Board and Markdown modes. Parity items: [[epic-ui-redesign]] § Boards. The `cda-design-loop` pass compares both modes with the app at 375/768/1440.

## Acceptance

- [ ] Columns on `surface`, cards on `canvas` with tag chips; every string through i18n in EN and FR (no hard-coded English/French mix, PRD-044 decision 1).
- [ ] Autosave like notes (the manual Save button goes).
- [ ] Board ⇄ Markdown uses the top-bar toggle; fixes today's loop where the board's Markdown view redirects back to `/boards/` (regression test).
- [ ] A11y: drag handles labelled; a keyboard alternative to move a card (card menu "Move to column…"); column title fields labelled.
- [ ] `cda-design-loop` at 375/768/1440 on a board and its Markdown view: PASS or PASS_WITH_NITS.
