---
title: "fix: a date property shows as written, not as an ISO timestamp"
status: review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]] D15. Size S.
Seen while diagnosing the template 404 (PR #289, 2026-12-13); kept out of that PR by the
maintainer. Release: 2.0.0-beta.7.

## Problem

A note with `date: 2026-12-12` (unquoted, as Foam and Obsidian templates write it) shows the
property as `2026-12-12T00:00:00.000Z`. The **server** does it: `parser.rs` reads the YAML timestamp
(`yaml_timestamp`) and answers js-yaml 3's ISO string (`iso_string`), recorded as known difference 6
in `scripts/parity/README.md`. The SPA shows that string as is (`utils/note-properties.ts`
`valueText`); there is no JavaScript `Date`. A quoted `"2026-12-12"` shows `2026-12-12`. Editing
another key already keeps the date line as written (`patch_note_file`).

## Decisions (owner, 2026-12-13)

- **A1.1 (a)** Fix on the server: a YAML timestamp is answered as its source text, as `title`
  already is (`title_text`); so the properties, Markdown mode and agents (MCP, CLI) all read
  `2026-12-12`. Parity `--update` reviewed by hand, the change listed in `scripts/parity/README.md`.
- **A1.2 (a)** Date-times (`2026-12-12 10:00`, `2026-12-12T10:00:00Z`) are kept as written too.

## Acceptance

- [x] A note with an unquoted `date: 2026-12-12` shows `2026-12-12` in its properties; a
      `2026-12-12 10:00` shows as written.
- [x] Editing another property leaves the date written as it was (unchanged today; keep a test).
- [x] `parser.rs` unit tests (date, date-time, quoted, a timestamp in a list); `pnpm run parity`
      clean after `--update`, README known difference 6 rewritten; `cargo test`, `pnpm lint`,
      `typecheck`, `test` green.

## Overlaps

`parser.rs` with [[note-frontmatter-patch-style]] and [[ui-redesign-inline-tags]] (other
functions: rebase); `scripts/parity/expected.json` and README with [[wikilink-heading-targets]]:
run after it, not alongside.
