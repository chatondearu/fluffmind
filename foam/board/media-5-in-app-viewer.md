---
title: "feat(web): open media files in the content view (media-5)"
status: done
priority: P1
updated: 2026-12-13
blocked_by: [media-2-tree-files]
---

Shipped: PR #290 (merged 2026-12-13). Board status reconciled on 2026-12-13.

Epic: [[epic-media]] · after [[media-2-tree-files]] (MR2), uses MR4's PDF embed
([[media-4-embed-link-modes]]). Maintainer request 2026-12-13, ships in 2.0.0-beta.6. Size M.

## Goal

A click on a file row of the tree (image, PDF, any indexed attachment) shows the file inside
FluffMind's content view, not as a raw link in a new tab.

## Decisions (maintainer, 2026-12-13)

1. **1a** A real route `/v/<vault>/f/<path>`: shareable URL, browser Back works, rendered in the
   content area like a note page.
2. **2a** Images centred at max fit size, a click toggles actual size / fit; a PDF in the same
   embedded viewer as MR4 embeds (`PdfEmbed`); an SVG stays an `<img>` (sandboxed, never inline).
   The attachment URL is the existing `/api/attachments/{path}?vault=`.
3. **3a** Header: file name, size, folder, and the row's actions per rights (Open in new tab, Copy
   link, Rename, Move, Delete; a `read` member or a remote vault: Open and Copy link only). After a
   delete: the vault home with the file's folder open; after a rename or move: the URL follows.
4. **4a** ⌘/Ctrl-click and middle-click on the row keep opening the raw file in a new tab.
5. **5b** No right pane (split) for files now: [[media-6-split-pane-files]].

Also: the row is current (`aria-current`) on the media page like a note's; a missing or deleted
file is a clear "File not found" state; a remote vault (`server~vault`) works read-only.

## Scope

- `DESIGN.md` `media-view` (new) and `sidebar-row` (file row click).
- `pages/v/[vault]/f/[...path].vue`, `components/shell/MediaActions.vue`, `filePath` in
  `useVaultRoute`, `useShell` `currentFile` / `fileMoved`, `VaultTreeItem` / `VaultSidebar`
  (click, `activeFile`), `NoteDialogs` (delete follows), `PdfEmbed.vue` carries its own styles.
- i18n `media.*` EN / FR; user guide `apps/docs/guide/attachments.md`; `apps/web/AGENTS.md`.

## Acceptance

- [x] Click an image row: URL `/v/<vault>/f/<path>`, the image in the content view, its row
      current; a click toggles actual size; Back returns to the note.
- [x] Click a PDF row: the PDF viewer (the card in headless Chromium).
- [x] ⌘/Ctrl-click a row: the raw file in a new tab, the app stays where it was.
- [x] Rename from the page: the URL follows; Delete: the vault home; a missing file: "File not
      found" with "Go to the vault home".
- [x] A remote vault whose server cannot be reached shows the remote-unavailable state (Retry),
      never "File not found" (`e2e/parity/remote.spec.ts`); a path with a dot segment renders no
      `src` (`safeVaultPath`).
- [x] Unit tests (`useVaultRoute`, `useShell` follow, `safeVaultPath`, `rightsIn`); Playwright:
      the media-5 test of `e2e/parity/tree-move.spec.ts` (app target).
- [x] `cda-design-loop` 375 / 768 / 1440, both themes (image fit and actual size, PDF card,
      "File not found"; on this host's Chromium, CI `parity-ui` stays the reference).
