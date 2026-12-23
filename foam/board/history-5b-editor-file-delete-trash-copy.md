---
title: "feat(web): the editor's Delete file confirm says it goes to Recently deleted"
status: in-review
priority: P3
updated: 2026-12-23
blocked_by:
  - history-5-trash-ui
---

Epic: [[epic-note-history]] · Deferred from [[history-5-trash-ui]].

## Goal

The image block's and the file chip's "Delete file" confirm (`editor.file.deleteBody`, in the
editor package host, not the tree's `NoteDialogs`) names Recently deleted, and a
`413 too-large-for-trash` offers "Delete permanently" there too, as the tree's delete confirm does.

## Acceptance

- [x] The confirm says where the file goes (EN + FR; the old wording on a remote server without
      `server.history`).
- [x] A too-large file offers a second "Delete permanently" confirm.
