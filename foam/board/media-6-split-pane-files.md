---
title: "feat(web): open a media file in the right pane (split)"
status: review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-media]] § Deferred work · deferred from [[media-5-in-app-viewer]] (shipped, #290;
maintainer decision 5b, 2026-12-13) · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 13 D8.
Size M. Release: 2.0.0-beta.7.

## Goal

A file opens in the right pane like a note: Alt-click on a file row, an "Open to the right" item in
the file row's menu, and Alt-click on an image or file embedded in a note.

## Today

- The viewer is a page, `pages/v/[vault]/f/[...path].vue` (its state inside the page): it must
  become a component both panes use.
- The split (`useShell` `split` / `splitVault`) holds a note id; it renders only on the note page
  (`pages/v/[vault]/n/[...slug].vue`); `openSplit` falls back to the left pane when no note is open.
- `fileMoved` follows only the left pane's file (`currentFile`); `itemMoved` follows `split` as a
  note id.
- A file row (`VaultTreeItem.vue`) is a link `target=_blank` the app does not intercept on
  Alt-click (Chrome downloads the file); its menu (`utils/tree-menu.ts`) has no split item.

## Decisions (owner, 2026-12-13)

- **C1.1 (a)** A file sits in the right pane only next to a note on the left: the split stays a
  note-page feature. From the media page, Alt-click opens the target in place (as with no note).
- **C1.2 (b)** Alt-click on an image or file embedded in a note opens it in the right pane, in
  this card.
- **C1.3 (a)** Priority P2.

## Decisions (owner, review of PR #311, 2026-12-13)

- **1a** A file deleted from another window shows "File not found" in the right pane, as the media
  page does; kept.
- Follow-ups: [[split-narrow-open-in-place]] (under 768px Alt-click / "Open to the right" open in
  place) and [[inline-file-link-alt-click]] (inline file links act like chips).

## Acceptance

- [x] Alt-click a file row, its menu's "Open to the right", or Alt-click an embedded image / file
      chip in a note: the file in the right pane (the shared viewer component), the left pane
      unchanged; closing the pane as for a note; the split survives a reload as a note split does
      (a note split is session state, not kept across a reload: the file split behaves the same).
- [x] A rename, move or delete of that file follows in the right pane (`fileMoved` / `itemMoved`
      know the split's kind).
- [x] `shell.test.ts` / `useShell.test.ts` for the split kind and follow; `tree-menu.test.ts`;
      `e2e/parity/tree-move.spec.ts` (or `media.spec.ts`) on the `app` target: Alt-click, then
      move, rename, delete while open on the right; i18n EN + FR; `cda-design-loop` at 375 / 768 /
      1440 (on mobile the split rules of `DESIGN.md` § Responsive apply).

## Overlaps

`useShell.ts` with [[named-create-unlisted-file]]; `NotePane.vue` click handler with
[[markdown-source-wikilink-click]]; `tree-menu.ts` with [[remote-servers-attachment-writes]]:
run after those or rebase.
