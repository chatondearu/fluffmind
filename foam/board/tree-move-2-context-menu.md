---
title: "feat(web): tree row menu (right-click, ⋯, long press) with Move to…, Rename, New here, Delete"
status: done
priority: P1
updated: 2026-12-13
blocked_by: [tree-move-1b-relink, tree-move-1c-frontmatter-links]
---

Shipped: PR #234 (merged 2026-12-09). Board status reconciled on 2026-12-13.

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 (SPA) ·
ADR [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] § 7. PR: #234.

## Goal

Every note and folder row of the tree has the D1a actions by right-click, its `⋯` button and a
long press, and a move or rename keeps the app (tabs, panes, URL, editors) on the moved items.

## Scope

- Design system: a context-menu wrapper on Reka `ContextMenu` reusing `MenuItem` /
  `MenuSeparator` styles (`DESIGN.md` § components first if a token or state is missing); bottom
  sheet below 768 px like the other menus.
- `VaultTreeItem.vue`: one items list for both menus (`NoteMenu` items for notes; folder items:
  New note here, New folder here, Move to…, Rename…, Delete…); folder rows get a `⋯`; long press
  (500 ms, touch, no text selection) opens the same menu; readers see no writing item and a folder
  row without menu.
- Command palette `folder` mode (`usePalette().open('folder', { onPick })`, `utils/palette.ts`
  with tests): "Vault root", then folders by path; the item's folder, itself and descendants left
  out.
- `NoteDialogs.vue`: Rename… by name only for notes and folders (owner Q3), Delete… for folders with
  "N notes and M files" (`useVaultNotes`, `useAttachments`) and the `unknown-files` refusal.
- `useShell`: `folderMoved(vault, from, to)` next to `noteMoved` (tabs, split, URL, recent and last
  note, expanded folders in `useVaultTree`); both applied on the `moved` event in every window; a
  clean editor reloads on its note's `changed` event (ADR-028 § 7); before a move, flush the
  pending saves of open editors under the item (`useLeaveGuard` / autosave flush) and stop on a
  failed flush.
- Toasts and live region: "Moved to <folder>", "N links updated in M notes" counting collateral
  rewrites (owner Q5), skipped notes counted and named from the answer's `links.skipped`
  (`[{ id, reason }]`, ids after the move: "N notes were not updated: a, b…"; each `reason` a
  kebab-case code to name in EN and FR, list in root `AGENTS.md` § link rewrite), refusals by
  `reason` (EN, FR); a remote vault's
  `refusedMessage`.
- Remote vaults: Move to…, Rename and (M3) drag shown for `write`/`owner`, status `online` and
  `server.relink` (owner Q1: hidden without it; New here and Delete stay).
- A vault with `content_roots`: "Vault root" in Move to… means the first content root (owner Q4).
- `utils/shell.ts` `resolveWikilink` is **not** changed (ADR-028 § 2): its cases are pinned by
  `utils/fixtures/wikilink-resolution.json` (M1b), run by vitest here too.

## Acceptance

- [x] Right-click, `⋯` and long press open the same menu on note and folder rows; Esc returns the
      focus to the row; keyboard only: every action reachable.
- [ ] Move to… moves a note and a folder (local vault and the `e2e` remote instance), links
      rewritten (M1b), tabs/split/URL follow, toast and live region say it. Local vault: done
      (`tree-move.spec.ts`); the remote instance in a browser: [[tree-move-2b-remote-e2e]].
- [x] Rename… (name only), New note here (opens it, folder expanded), New folder here, Delete…
      (counts; `unknown-files` message) work; collision shows the `exists` sentence.
- [x] Window B: a clean editor on a moved/rewritten note reloads; a dirty one keeps its text and
      shows the conflict on save (no overwrite, no note recreated at the old path).
- [ ] A `read` member (team instance) sees no writing item; a remote vault offline shows the RS6
      message; a remote without `server.relink` shows no Move to… or Rename. Built and pinned by
      vitest (`vaultRights`, `rowMenu`); in a browser: [[tree-move-2b-remote-e2e]].
- [ ] `cda-design-loop` at 375 / 768 / 1440, both themes; axe clean; EN + FR strings; `pnpm lint`,
      `typecheck`, `test` green. All but axe (no axe runner in the repo yet:
      [[tree-move-2b-remote-e2e]]); the loop found the menus under the mobile drawer (fixed: layer 66).

## Guard tests

- Vitest: `utils/palette.ts` folder mode (exclusions), `utils/shell.ts` folder tab renaming,
  `useShell` `moved` handling, the menu's item list per role/kind.
- Playwright (app-only spec, `e2e/parity/tree-move.spec.ts`, not a prototype checklist item):
  menu by right-click and keyboard, Move to…, Rename…, folder Delete… counts, window-B conflict.

## Notes

- `apps/web/AGENTS.md` § App shell: the row menu, `folderMoved`, the `moved` event.
- Shipped as `itemMoved(vault, from, to | null, folder)` (one function for notes, folders and
  deletes). `/api/vaults` gives `roots` (the content roots): Move to… lists the folders of every
  root, the first being Q4's "Vault root". A move saves every open editor of the vault first and
  asks when one elsewhere still holds edits; a note deleted in another window closes a clean
  pane there (review of #234).
  Two parity tests (`found.dialog`, `shell.row-menu`) read the app's name-only Rename field (Q3)
  next to the prototype's "File path".
