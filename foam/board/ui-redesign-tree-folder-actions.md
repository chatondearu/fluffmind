---
title: "feat(web): folder actions in the file tree (new note here, new folder, rename, delete)"
status: backlog
priority: P2
updated: 2026-12-08
---

Deferred from [[ui-redesign-3-app-shell|UI-3]] (epic [[epic-ui-redesign]] § Deferred work).

## Why deferred

The sidebar before UI-3 had a `⋯` menu on folder rows (new note, new subfolder, rename folder, delete folder). The prototype's file tree has none (folder rows only open and close), and UI-3 follows the prototype: folders are no longer created, renamed or deleted from the UI. The server routes stay (`POST /api/folders`, `PATCH|DELETE /api/folders/<path>`).

## Acceptance

- [ ] Owner decision: where folder actions live (a folder row `⋯` like the note row, or the palette of UI-4), recorded in PRD-044.
- [ ] Folder rows get those actions (keyboard reachable, dialogs from the design system, EN/FR), a delete confirms and says how many notes go with the folder.
