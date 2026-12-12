---
title: "feat(web): open a media file in the right pane (split)"
status: backlog
priority: P3
updated: 2026-12-13
blocked_by: [media-5-in-app-viewer]
---

Epic: [[epic-media]] · deferred from [[media-5-in-app-viewer]] (maintainer decision 5b,
2026-12-13).

## Goal

A file opens in the right pane like a note: Alt-click on a file row, an "Open to the right" item
in the file row's menu, and the split state (`useShell` `split` / `splitVault`) holding a file.

## Open questions

- The split holds a note id today (`state.split`): a file needs a kind, and `itemMoved` /
  `fileMoved` must follow it there too.
- Whether a note's embedded image opens on the right with Alt-click as well.

## Acceptance

- [ ] Alt-click a file row: the file in the right pane (the `media-view` content), the left pane
      unchanged; closing the pane as for a note.
- [ ] A rename, move or delete of that file follows in the right pane.
