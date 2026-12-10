---
title: "feat(web): the tree root \"+\" opens a menu: New note / New folder at the vault root"
status: ready
priority: P1
updated: 2026-12-10
blocked_by: [tree-long-names]
---

Fast lane (owner request, 2026-12-10): no PRD, this card is the brief. Reuses the row menu of
[[tree-move-2-context-menu]] (PRD-047 D1a). The third item "From template…" is
[[templates-2-new-from-template]]. After [[tree-long-names]] only because both edit
`VaultSidebar.vue`.

## Goal

The "+" next to the tree's "Notes" label opens a small menu, **New note** and **New folder**, both
at the vault root (the first content root when the vault has `content_roots`, PRD-047 Q4), with the
same actions as a folder row's "New note here" / "New folder here".

## Scope

- `apps/web/app/components/VaultSidebar.vue`: the `FluffmindIconButton` "+" in `.sb-label` becomes
  the trigger of a `FluffmindMenu` (`align="end"`, label "New in vault root"), like the folder row's
  `⋯`. Items rendered by `components/shell/RowMenuItems.vue` with `kind="folder"` and the root path
  (`''`, or the vault's first `roots` entry), limited to `newNote` / `newFolder`: add a `kind="root"`
  (or an `only` prop) to `utils/tree-menu.ts` `rowMenu` rather than a second item list.
- New note = today's `newNote(vault, rootFolder)` (opens the note); New folder = the existing
  "New folder here" dialog with the root as parent.
- Hidden for readers and where `vaultRights(current).write` is false (remote vault offline), as the
  "+" is today.
- The menu stays reachable by keyboard (Tab to "+", Enter, arrows, Esc returns focus to "+"); on
  mobile (< 768px) it is the bottom sheet like the other menus.
- `DESIGN.md` `sidebar` row: say the "Notes" header "+" opens New note / New folder (and later
  From template…).
- i18n EN/FR for the menu label and any new item text (reuse `tree.newNote` / `tree.newFolder` keys
  where they read right at the root).

## Acceptance

- [ ] "+" → New note creates `untitled` at the root (first content root with `content_roots`) and
      opens it; New folder asks a name and creates it at the root; the tree shows it.
- [ ] Keyboard only and at 375 px (bottom sheet) both work; Esc returns focus to "+".
- [ ] A `read` member and a remote vault without write see no "+".
- [ ] `cda-design-loop` at 375 / 768 / 1440; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Vitest: `rowMenu('root', rights)` gives `['newNote', 'newFolder']` for a writer and `[]` for a
  reader.
- Playwright (`e2e/parity/tree-move.spec.ts` or a sibling app-only spec): "+" → New folder at the
  root, then New note at the root.
