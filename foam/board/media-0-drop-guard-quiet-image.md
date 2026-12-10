---
title: "fix(web, editor): a dropped file never leaves the app, and the image block shows no form at rest"
status: in-progress
priority: P1
updated: 2026-12-10
github_issue: 245
---

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (editor; R5, R6) ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 7 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR0). SPA and editor only: needs no server change.

## Goal

A file dropped outside the editor does nothing, and an image in a note shows as an image: its fields
appear only when the writer focuses the block or asks for "Edit". Both work with the keyboard.

## Scope

- `DESIGN.md` first: the image block at rest (image only) and focused (ring, URL, alt,
  decorative).
- Global drop guard: a window-level `dragover` + `drop` listener (layout or Nuxt plugin), acting
  only when `dataTransfer.types` includes `Files` and no handler took the event
  (`!event.defaultPrevented`): `preventDefault()` (never `stopPropagation`), and on `dragover`
  `dataTransfer.dropEffect = 'none'` so the cursor does not promise a drop (as
  `useTreeDrag.ts`). `BlockEditor.vue`'s file drop (`onFilesDragOver` / `onFilesDrop`), the tree's
  row drag and the board's card drag keep working.
- Image block at rest: `ImageBlock.vue` renders only the image (or `PdfEmbed` / `broken-embed`; an
  empty block keeps its "no image" line).
- The block root gets `tabindex="0"` and an accessible name (the alt text, else the file name; a
  `role="group"` so the name is read). Today the block's keyboard surface is its first input
  (`registerSurface.focus` does `root.querySelector('input')?.focus()`, and ⌘/ and Enter reach the
  root's `keydown` only from an input): `surface.focus()` now focuses the root, and a click on the
  image focuses it too.
- The URL, alt and decorative fields show while focus is within the block (root included:
  `focusin` / `focusout`) and hide when it leaves.
- ⌘/ opens the block menu and Enter adds a line below, from the focused root. "Edit" is a new item
  of that existing block menu (`openBlockMenu`: ⌘/ and the block handle) for an image block: it
  shows the fields and focuses alt (URL for a PDF, which has no alt field). Enter inside a field
  keeps today's behaviour.
- A missing alt text is a hint in the focused form, never a form at rest. Read-only: no form, no
  "Edit", as today.
- i18n EN/FR; `apps/web/AGENTS.md` § Note page.

## Decisions

- Enter in the alt field splits at `alt.length` (was 0): kept provisionally 2026-12-10, revertible on
  maintainer request (issue #245 comment).
- The Vitest SFC tests below moved to [[editor-blocks-sfc-tests]] (issue #245, decision 3a).

## Acceptance

- [ ] Dropping a file on the sidebar, the top bar or the empty page leaves the URL and the page as
      they were, with a "no drop" cursor; dropping on the editor still uploads; dragging a tree row
      and a board card still work.
- [ ] A note with an image shows no field. Click the image: URL, alt and decorative show; click
      elsewhere: they go.
- [ ] Keyboard only: arrow into an image block (its root has focus, with a visible ring), ⌘/ opens
      the block menu, "Edit" focuses the alt field; Tab reaches the other fields; Enter on the
      focused block adds a line below.
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Vitest (editor-blocks): no field at rest, fields while focused; `surface.focus()` focuses the
  block root; ⌘/ and Enter from the root; "Edit" focuses alt.
- Playwright (`e2e/parity/attachments.spec.ts`): a synthetic file drop on the sidebar keeps
  `page.url()`; the keyboard path above.
