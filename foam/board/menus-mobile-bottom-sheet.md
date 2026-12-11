---
title: "feat(design-system): menus open as a bottom sheet on mobile"
status: backlog
priority: P2
updated: 2026-12-11
---

Deferred from [[tree-root-new-menu]] (owner decision, 2026-12-11; [[epic-tree-move]] § Deferred
work).

## Goal

Below 768px, the app's menus open as a bottom sheet, within reach of the thumb.

## Context

`FluffmindMenu` (`packages/design-system/src/components/Menu.vue`) is a dropdown at every width;
only the command palette is a bottom sheet. [[tree-root-new-menu]] ships its "+" menu as that same
dropdown.

## Acceptance

- [ ] `DESIGN.md` first: how a menu looks below 768px.
- [ ] At 375px the tree root "+" menu and the row menus open as a bottom sheet; from 768px they are
      unchanged.
- [ ] Keyboard use and `Esc` returning focus to the trigger are unchanged.
- [ ] `cda-design-loop` 375 / 768 / 1440.
