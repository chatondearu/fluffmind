---
title: "fix: a date property shows as written, not as an ISO timestamp"
status: backlog
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]]. Size S.
Seen while diagnosing the template 404 (PR #289, 2026-12-13); kept out of that PR by the
maintainer.

## Problem

A note created from a template with `date: 2026-12-12` (unquoted, as Foam and Obsidian templates
write it) shows the property as `2026-12-12T00:00:00.000Z` in `NoteProperties`: the value is read
as a YAML timestamp and rendered as a JavaScript `Date`. A note the editor saved with
`date: "2026-12-12"` (quoted) shows `2026-12-12`.

## Goal

A date property reads as the file writes it (`2026-12-12`), whatever its quoting.

## Acceptance

- [ ] A note with an unquoted `date: 2026-12-12` shows `2026-12-12` in its properties.
- [ ] Editing another property leaves the date written as it was.
- [ ] A unit test on the properties rows; `pnpm lint`, `typecheck`, `test` green.
