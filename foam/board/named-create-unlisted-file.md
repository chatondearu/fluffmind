---
title: "fix: creating a named note onto a file the index cannot read never opens a 404"
status: in-review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]] D16. Size S.
Left over from PR #289 (the template 404), which fixed `newNote` only. Release: 2.0.0-beta.7.

## Problem

`useShell().createNote` (`composables/useShell.ts`) treats a 409 from `POST /api/notes` as "the
note exists, open it". When the file at that id is one the index refuses (a frontmatter it cannot
parse), the note list lacks it and `GET /api/notes/{id}` answers 404. Callers that hit it: a link
click (`NotePane.vue` `onClick`), `NoteRail.vue`, the palette's "Create" (`CommandPalette.vue`), the
empty vault's first note (`pages/v/[vault]/index.vue`), and the missing-note page's own Create
button (`NotePane.vue` `create()`, where a 409 does nothing). `todaysNote` has the same 409 rule.
`newNote` ("New note", "From template…") already steps to the next name.

## Decisions (owner, 2026-12-13)

- **A2.1 (a)** Every named create is fixed in this card: `createNote`, `todaysNote` and the
  missing-note page's Create.
- **A2.2 (a)** An error toast names the file ("`<path>` exists but cannot be read: fix its
  frontmatter"), no navigation; the file is never written.

## Acceptance

- [x] A 409 on a named create whose note the binary does not serve (not in the vault's notes after
      `refreshVaultNotes`) shows the toast naming the file; no navigation, the file untouched.
- [x] Same for today's note and the missing-note page's Create (it calls `createNote`).
- [x] An indexed existing note still opens on a 409 (today's behaviour).
- [x] `useShell.test.ts` cases for each; i18n EN + FR; `pnpm lint`, `typecheck`, `test` green.

## Overlaps

`useShell.ts` with [[media-6-split-pane-files]]; `NotePane.vue` with
[[markdown-source-wikilink-click]] and [[media-6-split-pane-files]] (other functions: rebase).
