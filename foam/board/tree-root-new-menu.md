---
title: "feat(web): the tree root \"+\" opens a menu: New note / New folder at the vault root"
status: in-review
priority: P1
updated: 2026-12-12
blocked_by: [tree-long-names]
---

Fast lane (owner request, 2026-12-10): no PRD, this card is the brief. Reuses the row menu of
[[tree-move-2-context-menu]] (PRD-047 D1a). The third item "From template…" is
[[templates-2-new-from-template]]. After [[tree-long-names]] only because both edit
`VaultSidebar.vue`. [[media-2-tree-files]] waits for this card.

## Goal

The "+" next to the tree's "Notes" label opens a small menu, **New note** and **New folder**, both
at the vault root (the first content root when the vault has `content_roots`, PRD-047 Q4), with the
same actions as a folder row's "New note here" / "New folder here". Every other "New note" button
creates at that same root.

## Scope

- `apps/web/app/components/VaultSidebar.vue`: the `FluffmindIconButton` "+" in `.sb-label` becomes
  the trigger of a `FluffmindMenu` (`align="end"`, menu label "New in vault root"), like the folder
  row's `⋯`. Items rendered by `components/shell/RowMenuItems.vue` with `kind="folder"` and the
  root path (`''`, or the vault's first `roots` entry), limited to `newNote` / `newFolder`: add a
  `kind="root"` (or an `only` prop) to `utils/tree-menu.ts` `rowMenu` rather than a second item
  list.
- The "+" button's name and tooltip: **"Add a note to the root"**, FR **"Ajouter une note à la
  racine"** (owner, 2026-12-11).
- New note = today's `newNote(vault, rootFolder)` (opens the note); New folder = the existing
  "New folder here" dialog with the root as parent.
- The other "New note" buttons (sidebar action row, command palette) target the true root too:
  with `content_roots`, the first content root (owner, 2026-12-11). Today they pass no folder.
- Hidden for readers and where `vaultRights(current).write` is false (remote vault offline).
- The menu stays reachable by keyboard (Tab to "+", Enter, arrows, Esc returns focus to "+"). On
  mobile (< 768px) it is the **same dropdown** as the other menus (owner, 2026-12-11); the bottom
  sheet is [[menus-mobile-bottom-sheet]].
- `e2e/parity/shell.spec.ts` lines 54 and 75 match the "+" by the name "New note": adapt them to
  its new name (the suite also runs on the prototype, which keeps "New note").
- `DESIGN.md` `sidebar` row: say the "Notes" header "+" opens New note / New folder (and later
  From template…).
- i18n EN/FR for the button name, the menu label and any new item text (reuse `tree.newNote` /
  `tree.newFolder` keys where they read right at the root).

## Acceptance

- [ ] "+" → New note creates `untitled` at the root (first content root with `content_roots`) and
      opens it; New folder asks a name and creates it at the root; the tree shows it.
- [ ] With `content_roots`, the sidebar "New note" row and the palette command create in the first
      content root too.
- [ ] The "+" is named "Add a note to the root" / "Ajouter une note à la racine".
- [ ] Keyboard only and at 375 px (dropdown) both work; Esc returns focus to "+".
- [ ] A `read` member and a remote vault without write see no "+".
- [ ] `cda-design-loop` at 375 / 768 / 1440 (see § Visual review); `pnpm lint`, `typecheck`,
      `test` green.

## Guard tests

- Vitest: `rowMenu('root', rights)` gives `['newNote', 'newFolder']` for a writer and `[]` for a
  reader.
- Playwright (`e2e/parity/tree-move.spec.ts` or a sibling app-only spec): "+" → New folder at the
  root, then New note at the root.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR.

Known gap on the NixOS dev host: Playwright's downloaded Chromium cannot start
(`libglib-2.0.so.0` and `libgobject-2.0.so.0` not found), no other Chromium is installed and
`flake.nix` provides none, so the design-loop screenshots and `pnpm run test:parity` cannot run
there (`test:parity` itself was not tried). Fix: [[playwright-nixos-host]].
