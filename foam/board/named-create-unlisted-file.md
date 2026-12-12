---
title: "fix: creating a named note onto a file the index cannot read never opens a 404"
status: backlog
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]]. Size S.
Left over from PR #289 (the template 404), which fixed `newNote` only.

## Problem

`useShell().createNote` treats a 409 from `POST /api/notes` as "the note exists, open it". When
the file at that id is one the index refuses (a frontmatter it cannot parse), the note list lacks
it and `GET /api/notes/{id}` answers 404: creating `[[target]]` from a link (`NotePane`,
`NoteRail`), the palette's "Create" and the empty vault's first note open "This note does not
exist" and write nothing. `newNote` ("New note", "From template…") already steps to the next name.

## Goal

A named create onto such a file says why (the file exists but cannot be read: fix its
frontmatter) instead of opening a 404 page; it never overwrites the file.

## Acceptance

- [ ] A 409 on a named create whose note the binary does not serve shows an error naming the file;
      no navigation, the file untouched.
- [ ] An indexed existing note still opens on a 409 (today's behaviour).
- [ ] A `useShell` unit test for both; `pnpm lint`, `typecheck`, `test` green.
