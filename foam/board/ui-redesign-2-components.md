---
title: "feat(design-system): restyle primitives and add menu, toast, segmented control"
status: in-progress
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-1-tokens]
---

Slice UI-2 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

One set of components (in `components.ts`, never `index.ts` — ADR-005) that every screen and `packages/editor-blocks` use: no more one-off buttons, inputs, dialogs or feedback text.

## Prototype reference

Match the prototype's buttons, fields, segmented control, tabs, menus (vault and `⋯` menus), dialogs (Rename, Delete, Invite people, Create agent token) and toasts. Parity items: [[epic-ui-redesign]] § Foundations (UI-2 lines). The `cda-design-loop` pass compares the components demo route with those prototype dialogs and menus.

## Acceptance

- [ ] Button variants primary / secondary / ghost / danger (+ danger-fill inside confirm dialogs); `IconButton` requires a label and shows a tooltip.
- [ ] Field, Select, Checkbox, Radio group with label, help and error text (`aria-describedby`, `aria-invalid`).
- [ ] New: `Menu` (Reka `DropdownMenu`, keyboard), `Toast` (`role="status"` / `alert`), `SegmentedControl` (`aria-pressed`), `Tabs` (underline, ARIA tabs).
- [ ] One `Dialog` + one `ConfirmDialog` (optional type-to-confirm) replace `ConfirmDialog`, `ConfirmActionDialog`, `PromptDialog`, `FolderCreateDialog`.
- [ ] `packages/editor-blocks` buttons/inputs (`BlockToolbar`, `TableBlock`, `CalloutBlock`, `ImageBlock`) use the components.
- [ ] A11y: no link wrapping a button anywhere (11 today); every focusable element has a visible `:focus-visible` ring (4 `outline-none` cases today); Escape closes menus/dialogs and returns focus to the trigger.
- [ ] `cda-design-loop` at 375/768/1440 on a components demo route (dev only) and one settings page: PASS or PASS_WITH_NITS.
- [ ] **Parity tests**: this card's items in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-2-components`); each ticked epic checklist line names its passing test id.
- [ ] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.
