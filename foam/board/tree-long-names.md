---
title: "fix(web): long tree names fade out instead of pushing the row ⋯ out of reach"
status: in-progress
priority: P1
updated: 2026-12-10
github_issue: 244
---

Fast lane (owner request, 2026-12-10): no PRD, this card is the brief. Follows
[[epic-tree-move]] (the row `⋯` of [[tree-move-2-context-menu]]).

## Goal

A long note or folder name never widens the sidebar or hides the row's `⋯` button: the name is cut
with a **fade-out** at its end (no `…` ellipsis, which reads like the `⋯` menu button), and the full
name shows in a tooltip.

## Scope

- `DESIGN.md` first: in `sidebar-row`, add "a name too long for the row is cut by a fade to the
  row's fill over its last `spacing.xl` (CSS `mask-image` linear gradient, so it works on any fill:
  hover, active, `drop-target`); never `text-overflow: ellipsis` (it reads like the `⋯` button);
  the full name in a `title` tooltip; the `⋯` button keeps its place". A token for the fade width
  if `spacing.xl` does not fit.
- `apps/web/app/components/VaultTreeItem.vue`: the name `span.grow` of folder and note rows gets
  `min-width: 0`, `overflow: hidden`, `white-space: nowrap` and the mask (only when the name
  overflows: measure `scrollWidth > clientWidth` on mount and resize, or apply the mask always
  with the gradient starting at `100% - fade`); the row and its `.sb-row` link/button get
  `min-width: 0` so the flex row shrinks; `.row-actions` never shrinks (`flex: none`).
- `title` attribute (or the design system tooltip) = the full name (`node.name` for a folder,
  `node.title` for a note); the accessible name stays the full text (the mask is visual only).
- The same rule on the "Pinned" rows of `VaultSidebar.vue` (they use `.sb-row` too).
- Sidebar width stays `--fm-sidebar-width`; no horizontal scroll in `.sidebar-scroll`.

## Acceptance

- [ ] A note named with 120 characters and a folder with 80 characters (fixture or e2e vault):
      the sidebar keeps its width, the row's `⋯` is visible and clickable at 1440 and 768, and at
      375 (drawer, `⋯` always shown on touch).
- [ ] The name ends in a fade, no `…`; hovering shows the full name; a screen reader reads the
      full name.
- [ ] Works in light and dark, on hover, active (`aria-current`) and `drop-target` rows.
- [ ] `cda-design-loop` at 375 / 768 / 1440; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Playwright (app-only, next to `e2e/parity/tree-move.spec.ts`): a long-named row's `⋯` button is
  inside the sidebar's box (`boundingBox`) and opens the menu; `scrollWidth` of `.sidebar-scroll`
  equals its `clientWidth`.
