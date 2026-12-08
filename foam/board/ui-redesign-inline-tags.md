---
title: "feat(web): inline #tags from the note body in tag lists, the tag view and the graph"
status: backlog
priority: P2
updated: 2026-12-08
---

Deferred from [[ui-redesign-6-graph|UI-6]] (epic [[epic-ui-redesign]] § Deferred work).

## Why deferred

The prototype's tags (`app.js` `tagsOf`) are the frontmatter `tags` plus every `#tag` written in the body (outside code). The app reads frontmatter tags only (`utils/shell.ts` `noteTags`): the notes list (`GET /api/notes`) has no body. So the graph's Tag filter lists 9 tags of the Handbook test vault where the prototype lists 12 (`#home`, `#ui`, `#team`, `#security` come from bodies), and the same holds for the sidebar Tags, the palette's tag mode and the tag view (UI-3, UI-4). UI-6 kept the app's one rule rather than reading every body on the graph page.

## Acceptance

- [ ] The core reports each note's body tags (index, with the gray-matter/`content_roots` rules; `pnpm run parity` clean or the difference listed), in the notes list.
- [ ] `noteTags` merges them (frontmatter first, as the prototype), so the sidebar, palette, tag view and graph (Tag filter, colour by tag) show the prototype's tags.
